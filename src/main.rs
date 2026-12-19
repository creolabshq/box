#![forbid(unsafe_code)]

mod appearance;
mod conversion;
#[cfg(test)]
mod tests;
mod view;

use appearance::Appearance;
use conversion::OutOfMemory;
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
}

const COPY_TIMER: WakeKey = WakeKey::new(1);
const COPY_RESULT: Chord = Chord::new(ChordKey::Enter).with(ChordMod::Primary);
const TOGGLE_DRAWER: Chord = Chord::new(ChordKey::Char('b')).with(ChordMod::Primary);

#[derive(Default)]
enum Feedback {
    #[default]
    None,
    Copied {
        until: f64,
    },
    CopyFailed,
    WorkerUnavailable,
    OutOfMemory,
}

#[derive(Default)]
struct BoxApp {
    handle: Option<AppHandle<Self>>,
    appearance: Appearance,
    page: Page,
    drawer_collapsed: bool,
    overlay_return: Option<String>,
    input: TextEdit,
    clipboard_revision: Option<u64>,
    result: TextEdit,
    work: Latest<Result<String, OutOfMemory>>,
    revision: u64,
    feedback: Feedback,
}

impl BoxApp {
    fn select(&mut self, page: Page, tx: &mut Tx) {
        if self.page != page {
            self.page = page;
            self.refresh_menu();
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

    fn toggle_drawer(&mut self, tx: &mut Tx, keyboard: bool) {
        if self.page == Page::Home {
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
        self.edited(tx);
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
        if tx.input_cause() == Some(InputCause::Paste)
            && clipboard != Some(self.input.content_revision())
        {
            let mut before = self.input.clone();
            before.undo();
            self.input.amend_text(std::mem::take(&mut before.text));
            self.input.set_selection(before.anchor, before.focus);
            return;
        }
        self.work.cancel();
        self.result = TextEdit::default();
        self.revision += 1;
        self.feedback = Feedback::None;
        tx.cancel_wake(COPY_TIMER);
        if self.input.text.is_empty() {
            return;
        }
        let Ok(input) = snapshot(&self.input.text) else {
            self.feedback = Feedback::OutOfMemory;
            return;
        };
        self.work.request(input, |input| conversion::encode(&input));
        // Latest drops the request if its worker pool cannot start a thread.
        if !self.work.is_busy() {
            self.feedback = Feedback::WorkerUnavailable;
        }
    }

    fn poll(&mut self, now: f64, tx: &mut Tx) -> bool {
        if matches!(self.feedback, Feedback::Copied { until } if now >= until) {
            self.feedback = Feedback::None;
            return true;
        }
        let Some(answer) = self.work.take() else {
            return false;
        };
        match answer {
            Ok(text) => self.result = TextEdit::new(text),
            Err(_) => self.feedback = Feedback::OutOfMemory,
        }
        tx.instant();
        true
    }

    fn shortcut(&mut self, event: &KeyEvent, tx: &mut Tx) -> bool {
        if self.page != Page::Base64 {
            return false;
        }
        if TOGGLE_DRAWER.matches_tx(event, tx) {
            self.toggle_drawer(tx, true);
        } else if COPY_RESULT.matches(event) {
            self.copy(tx);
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

fn snapshot(text: &str) -> Result<String, OutOfMemory> {
    let mut owned = String::new();
    owned
        .try_reserve_exact(text.len())
        .map_err(|_| OutOfMemory)?;
    owned.push_str(text);
    Ok(owned)
}

fn main() {
    let (name, id) = APP;
    rune::set_app_id(id);
    if !rune::single_instance(id) {
        return;
    }
    let spec = AppSpec {
        min_size: Some((460., 400.)),
        fonts: view::theme::FONTS,
        families: view::theme::FAMILIES,
        setup: Some(|app: &mut BoxApp, waker| app.work.set_waker(waker)),
        poll: Some(BoxApp::poll),
        on_key: Some(BoxApp::shortcut),
        ..AppSpec::without_init(name, (1000., 680.), view::window)
    };
    let mut app = App::new(spec);
    let handle = app.handle();
    let appearance = Appearance::load(rune::prefs::Prefs::open(id));
    handle.set_color_scheme(appearance.choice);
    let state = BoxApp {
        handle: Some(handle),
        appearance,
        ..BoxApp::default()
    };
    for item in state.view_menu() {
        app = app.menu_item(item);
    }
    app.with_state(state)
        .titlebar(Titlebar::new(view::HEADER))
        .on_close(|app, tx| {
            app.reset_session(tx);
            app.select(Page::Home, tx);
        })
        .run();
}
