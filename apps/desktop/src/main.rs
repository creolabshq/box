#![forbid(unsafe_code)]

macro_rules! resource {
    ($path:literal) => {
        include_bytes!(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../resources/",
            $path
        ))
    };
}

mod activity;
mod appearance;
#[cfg(test)]
mod tests;
mod updates;
mod view;

use appearance::Appearance;
use box_core::base64::{self, Direction, Error};
use rune::{
    App, AppHandle, AppSpec, Chord, ChordKey, ChordMod, ClipboardContent, InputCause, KeyEvent,
    Latest, LiveRegion, TextEdit, Titlebar, Tx, WakeKey,
};
use rune_objc::{NSString, app_kit::NSPasteboard};

const APP: (&str, &str) = if cfg!(feature = "distribution") {
    ("Box", "com.joancaron.box")
} else {
    ("Box Dev", "com.joancaron.box.dev")
};

#[derive(Default, PartialEq)]
enum Page {
    #[default]
    Home,
    Base64,
    Activity,
}

const COPY_TIMER: WakeKey = WakeKey::new(1);
const ERROR_TIMER: WakeKey = WakeKey::new(2);
/// Seconds without typing before a failed conversion shows its error.
const ERROR_DELAY: f64 = 0.6;
const COPY_RESULT: Chord = Chord::new(ChordKey::Enter).with(ChordMod::Primary);
const TOGGLE_DRAWER: Chord = Chord::new(ChordKey::Char('b')).with(ChordMod::Primary);
const ENCODE: Chord = Chord::new(ChordKey::Char('e')).with(ChordMod::Primary);
const DECODE: Chord = Chord::new(ChordKey::Char('d')).with(ChordMod::Primary);

#[derive(Default)]
enum Feedback {
    #[default]
    None,
    Copied {
        until: f64,
    },
    CopyFailed,
    WorkerUnavailable,
    /// The conversion failed while the user may still be typing.
    Pending(Error),
    Failed {
        error: Error,
        announced: bool,
    },
}

#[derive(Default)]
struct BoxApp {
    handle: Option<AppHandle<Self>>,
    appearance: Appearance,
    updates: Option<updates::Updates>,
    activity: activity::Activity,
    page: Page,
    drawer_collapsed: bool,
    overlay_return: Option<String>,
    direction: Direction,
    input: TextEdit,
    clipboard_revision: Option<u64>,
    result: TextEdit,
    work: Latest<Result<String, Error>>,
    revision: u64,
    /// When the current conversion may first show an error.
    errors_from: f64,
    feedback: Feedback,
}

impl BoxApp {
    fn select(&mut self, page: Page, tx: &mut Tx) {
        if self.page != page {
            self.page = page;
            self.refresh_menu();
            self.announce_error(tx);
        }
        self.dismiss_overlay(tx);
    }

    fn dismiss_overlay(&mut self, tx: &mut Tx) {
        self.overlay_return = None;
        tx.instant();
    }

    fn open_base64(&mut self, tx: &mut Tx) {
        self.select(Page::Base64, tx);
        tx.focus("input", false);
    }

    fn open_activity(&mut self, tx: &mut Tx) {
        self.select(Page::Activity, tx);
        tx.focus(self.activity.focus(), tx.focus_visible());
    }

    fn toggle_drawer(&mut self, tx: &mut Tx, keyboard: bool) {
        if self.page != Page::Base64 {
            return;
        }
        let trigger = tx.focused().unwrap_or("toggle-drawer").to_owned();
        tx.read_layout("window", move |app: &mut Self, rect, tx| {
            if rect.is_some_and(|[_, _, width, _]| width < view::DOCK_AT) {
                app.overlay_return = app.overlay_return.is_none().then_some(trigger);
                if app.overlay_return.is_some() {
                    tx.focus("drawer-base64", keyboard);
                }
            } else {
                app.drawer_collapsed = !app.drawer_collapsed;
            }
            tx.instant();
        });
    }

    fn reset_session(&mut self, tx: &mut Tx) {
        // A fresh editor drops the selection and undo history along with the text.
        self.input = TextEdit::default();
        self.convert(false, tx);
    }

    /// Closing the window forgets the session, so it reopens on Home, empty, in Encode.
    fn close(&mut self, tx: &mut Tx) {
        self.cancel_approval(tx);
        self.direction = Direction::default();
        self.reset_session(tx);
        self.select(Page::Home, tx);
    }

    fn set_direction(&mut self, direction: Direction, tx: &mut Tx) {
        if self.direction != direction {
            self.direction = direction;
            self.convert(false, tx);
        }
    }

    fn paste(&mut self, content: &ClipboardContent, _: &mut Tx) -> bool {
        let text = content.text();
        // AppKit strips one leading U+FEFF from strings. Only recover it from the
        // raw pasteboard if the remaining bytes still match this paste.
        if !content.offered_types().is_empty()
            && let Some(data) = NSPasteboard::general_pasteboard()
                .data_for_type(&NSString::from_str("public.utf8-plain-text"))
            && data.len() == text.len() + '\u{feff}'.len_utf8()
            && let Ok(raw) = String::from_utf8(data.to_vec())
            && raw.strip_prefix('\u{feff}') == Some(text)
        {
            self.input.insert(&raw);
        } else if !content.has_plain() {
            return false;
        } else if text.contains("\r\n") {
            // Rune's default paste changes CRLF to LF. Insert as one undoable edit.
            self.input.insert(text);
        } else {
            self.input.paste(text);
        }
        self.clipboard_revision = Some(self.input.content_revision());
        true
    }

    fn edited(&mut self, tx: &mut Tx) {
        // Rune reports macOS yank as Paste, but skips the clipboard hook.
        // Remove that edit from history so it can't restore text from before Clear.
        let clipboard = self.clipboard_revision.take();
        let cause = tx.input_cause();
        if cause == Some(InputCause::Paste) && clipboard != Some(self.input.content_revision()) {
            let mut before = self.input.clone();
            before.undo();
            self.input.amend_text(std::mem::take(&mut before.text));
            self.input.set_selection(before.anchor, before.focus);
            return;
        }
        let typing = !matches!(cause, Some(InputCause::Paste | InputCause::Drop));
        self.convert(typing, tx);
    }

    /// Starts converting the input again and drops the previous result, error and timers
    /// at once. While `typing`, an error waits for a pause before it shows.
    fn convert(&mut self, typing: bool, tx: &mut Tx) {
        self.work.cancel();
        self.result = TextEdit::default();
        self.revision += 1;
        self.feedback = Feedback::None;
        tx.cancel_wake(COPY_TIMER);
        tx.cancel_wake(ERROR_TIMER);
        let now = tx.clock();
        self.errors_from = if typing { now + ERROR_DELAY } else { now };
        if self.input.text.is_empty() {
            return;
        }
        let Ok(input) = snapshot(&self.input.text) else {
            self.fail(Error::OutOfMemory, now, tx);
            return;
        };
        let direction = self.direction;
        self.work
            .request(input, move |input| base64::convert(direction, &input));
        // Latest drops the request if its worker pool cannot start a thread.
        if !self.work.is_busy() {
            self.feedback = Feedback::WorkerUnavailable;
        }
    }

    /// Shows a conversion error once typing pauses.
    fn fail(&mut self, error: Error, now: f64, tx: &mut Tx) {
        if now < self.errors_from {
            self.feedback = Feedback::Pending(error);
            tx.wake_at_key(ERROR_TIMER, self.errors_from);
            return;
        }
        self.feedback = Feedback::Failed {
            error,
            announced: false,
        };
        self.announce_error(tx);
    }

    /// VoiceOver hears each error once, on the tool: an error that appears while Home
    /// shows waits for the return.
    fn announce_error(&mut self, tx: &mut Tx) {
        if self.page == Page::Base64
            && let Feedback::Failed { error, announced } = &mut self.feedback
            && !*announced
        {
            *announced = true;
            tx.announce(view::explain(*error), LiveRegion::Assertive);
        }
    }

    fn poll(&mut self, now: f64, tx: &mut Tx) -> bool {
        let mut changed = self.poll_updates(now, tx);
        changed |= self.poll_activity(now, tx);
        if matches!(self.feedback, Feedback::Copied { until } if now >= until) {
            self.feedback = Feedback::None;
            changed = true;
        }
        if let Feedback::Pending(error) = self.feedback
            && now >= self.errors_from
        {
            self.fail(error, now, tx);
            changed = true;
        }
        if let Some(answer) = self.work.take() {
            match answer {
                Ok(text) => self.result = TextEdit::new(text),
                Err(error) => self.fail(error, now, tx),
            }
            tx.instant();
            changed = true;
        }
        changed
    }

    fn shortcut(&mut self, event: &KeyEvent, tx: &mut Tx) -> bool {
        if self.page == Page::Activity {
            return self.activity.shortcut(event, tx);
        }
        if self.page != Page::Base64 {
            return false;
        }
        if TOGGLE_DRAWER.matches_tx(event, tx) {
            self.toggle_drawer(tx, true);
        } else if COPY_RESULT.matches(event) {
            self.copy(tx);
        } else if ENCODE.matches_tx(event, tx) {
            tx.instant();
            self.set_direction(Direction::Encode, tx);
        } else if DECODE.matches_tx(event, tx) {
            tx.instant();
            self.set_direction(Direction::Decode, tx);
        } else {
            return false;
        }
        true
    }

    fn copy(&mut self, tx: &mut Tx) {
        if self.result.text.is_empty() {
            return;
        }
        let Ok(text) = snapshot(&self.result.text) else {
            self.feedback = Feedback::CopyFailed;
            tx.cancel_wake(COPY_TIMER);
            return;
        };
        // A clipboard completion can arrive after Clear or an edit, even for identical text.
        let revision = self.revision;
        tx.copy_then(text, move |app: &mut Self, result, tx| {
            if app.revision != revision {
                return;
            }
            if result.is_ok() {
                let until = tx.clock() + 1.5;
                app.feedback = Feedback::Copied { until };
                tx.wake_at_key(COPY_TIMER, until);
                tx.announce("Result copied", LiveRegion::Polite);
            } else {
                app.feedback = Feedback::CopyFailed;
                tx.cancel_wake(COPY_TIMER);
            }
        });
    }
}

fn snapshot(text: &str) -> Result<String, Error> {
    let mut owned = String::new();
    owned
        .try_reserve_exact(text.len())
        .map_err(|_| Error::OutOfMemory)?;
    owned.push_str(text);
    Ok(owned)
}

/// The Box window and its hooks, as `main` runs it and the tests drive it.
fn app() -> App<BoxApp> {
    let spec = AppSpec {
        min_size: Some((460., 400.)),
        fonts: view::theme::FONTS,
        families: view::theme::FAMILIES,
        setup: Some(|app: &mut BoxApp, waker| app.work.set_waker(waker)),
        poll: Some(BoxApp::poll),
        on_key: Some(BoxApp::shortcut),
        ..AppSpec::new(APP.0, (1160., 740.), BoxApp::default, view::window)
    };
    // Closing the window only discards the session. Quitting is what installs a staged update.
    App::new(spec)
        .keep_running()
        .titlebar(Titlebar::new(view::HEADER))
        .on_focus(|app, focused, tx| {
            if let Some(updates) = &mut app.updates {
                updates.focus(focused, tx.clock());
                tx.request_poll();
            }
        })
        .on_close(BoxApp::close)
}

fn main() {
    // The helper starts while the old Box still runs, so it must not reach `single_instance`.
    updates::apply_if_asked();
    let id = APP.1;
    rune::set_app_id(id);
    if !rune::single_instance(id) {
        return;
    }
    // Acceptance only: the version named here exits after Rune reported `main` to an update
    // helper and before its first frame, so a restart into it must roll back.
    #[cfg(feature = "acceptance")]
    if std::env::var_os("BOX_EXIT_BEFORE_FRAME").is_some_and(|v| v == env!("CARGO_PKG_VERSION")) {
        std::process::exit(1);
    }
    let mut app = app();
    let handle = app.handle();
    handle.update(BoxApp::restore_connection);
    let appearance = Appearance::load(rune::prefs::Prefs::open(id));
    handle.set_color_scheme(appearance.choice);
    // Finder uses the bundle icon. The running app follows the chosen appearance.
    if let Err(error) = rune::set_app_icon_choice(rune::AppIcon::Pair {
        light: resource!("brand/box.icns").to_vec(),
        dark: resource!("brand/box-dark.icns").to_vec(),
    }) {
        eprintln!("Couldn’t set the Dock icon: {error}");
    }
    let state = BoxApp {
        activity: activity::Activity::local(handle.clone()),
        handle: Some(handle),
        appearance,
        updates: updates::Updates::enabled(),
        ..BoxApp::default()
    };
    if state.updates.is_some() {
        rune::fast_exit(updates::install_on_quit);
    }
    for item in state.menu() {
        app = app.menu_item(item);
    }
    app.with_state(state).run();
}
