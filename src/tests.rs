use super::*;
use rune::{CopyError, Env, Key, Mods, Runtime};
use std::time::{Duration, Instant};

fn open_tool() -> Runtime<BoxApp> {
    let mut app = super::app().headless_runtime((960., 640.), Env::default());
    app.frame(0.);
    click(&mut app, "base64");
    assert!(app.state.input.focused);
    app
}

fn click(app: &mut Runtime<BoxApp>, key: &str) {
    let (x, y) = app.find(key).unwrap();
    app.pointer_down(x, y);
    app.pointer_up(x, y);
    app.frame(0.);
}

fn command(app: &mut Runtime<BoxApp>, key: Key) {
    app.key(KeyEvent {
        key,
        mods: Mods::CMD,
    });
    app.frame(0.);
}

fn press(app: &mut Runtime<BoxApp>, key: Key) {
    app.key(KeyEvent {
        key,
        mods: Mods::NONE,
    });
    app.frame(0.);
}

fn settle(app: &mut Runtime<BoxApp>) {
    app.frame(0.);
    let start = Instant::now();
    while app.state.work.is_busy() {
        assert!(start.elapsed() < Duration::from_secs(5));
        std::thread::yield_now();
        app.frame(0.);
    }
}

/// The element keyed `key` as VoiceOver reads it: name, description and invalid state.
fn spoken(app: &Runtime<BoxApp>, key: &str) -> (Option<String>, Option<String>, bool) {
    let tree = app.accessibility_tree();
    let (_, node) = tree
        .nodes
        .iter()
        .find(|(_, node)| node.author_id() == Some(key))
        .unwrap();
    (
        node.label().map(Into::into),
        node.description().map(Into::into),
        node.invalid().is_some(),
    )
}

#[test]
fn paste_over_selection_preserves_bytes_and_undo() {
    let mut app = open_tool();
    app.paste("A\0B");
    app.frame(0.);
    command(&mut app, Key::Command('a'));
    app.paste("e\u{301}\r\n🙂\r\n");
    settle(&mut app);
    assert_eq!(app.state.result.text, "ZcyBDQrwn5mCDQo=");
    command(&mut app, Key::Command('z'));
    settle(&mut app);
    assert_eq!(app.state.result.text, "QQBC");
}

#[test]
fn direction_change_keeps_the_input_and_converts_it_again() {
    let mut app = open_tool();
    app.paste("Zg==");
    settle(&mut app);
    assert_eq!(app.state.result.text, "Wmc9PQ==");
    assert_eq!(spoken(&app, "input").0.as_deref(), Some("Text"));

    // The encoded result goes at once. A fast worker may already show the decoded one.
    command(&mut app, Key::Command('d'));
    assert!(matches!(app.state.result.text.as_str(), "" | "f"));
    settle(&mut app);
    assert_eq!(app.state.input.text, "Zg==");
    assert_eq!(app.state.result.text, "f");
    assert_eq!(spoken(&app, "input").0.as_deref(), Some("Base64"));
    assert_eq!(spoken(&app, "result").0.as_deref(), Some("Text"));
    assert!(app.state.input.focused);

    // Arrows inside the segments change the direction too.
    app.focus_by_role("radio", "Decode");
    press(&mut app, Key::Left);
    settle(&mut app);
    assert_eq!(app.state.direction, Direction::Encode);
    assert_eq!(app.state.result.text, "Wmc9PQ==");
    press(&mut app, Key::Right);
    assert_eq!(app.state.direction, Direction::Decode);
}

#[test]
fn direction_change_shows_an_error_at_once() {
    let mut app = open_tool();
    press(&mut app, Key::Text("Zh==".into()));
    settle(&mut app);
    assert_eq!(app.state.result.text, "Wmg9PQ==");

    command(&mut app, Key::Command('d'));
    settle(&mut app);
    assert!(app.find("error").is_some());
    assert_eq!(
        app.take_announcements(),
        [(
            view::explain(Error::UnusedBits).into(),
            LiveRegion::Assertive
        )]
    );
    command(&mut app, Key::Command('e'));
    assert!(app.find("error").is_none());
    settle(&mut app);
    assert_eq!(app.state.result.text, "Wmg9PQ==");
}

#[test]
fn errors_wait_for_a_typing_pause_but_not_for_a_paste() {
    let mut app = open_tool();
    command(&mut app, Key::Command('d'));
    let padding = view::explain(Error::InvalidPadding);

    press(&mut app, Key::Text("Z".into()));
    settle(&mut app);
    app.frame(0.5);
    press(&mut app, Key::Text("g".into()));
    settle(&mut app);
    app.frame(0.5);
    assert!(app.find("error").is_none());
    assert!(app.take_announcements().is_empty());
    app.frame(0.15);
    assert!(app.find("error").is_some());
    assert_eq!(
        spoken(&app, "input"),
        (Some("Base64".into()), Some(padding.into()), true)
    );
    app.frame(1.);
    assert_eq!(
        app.take_announcements(),
        [(padding.into(), LiveRegion::Assertive)]
    );

    // An edit removes the error at once. Clear also drops the pending one.
    press(&mut app, Key::Text("=".into()));
    assert!(app.find("error").is_none());
    assert!(!spoken(&app, "input").2);
    click(&mut app, "clear");
    settle(&mut app);
    app.frame(1.);
    assert!(app.find("error").is_none());
    assert!(app.take_announcements().is_empty());
    assert_eq!(app.state.direction, Direction::Decode);
    assert!(app.state.input.focused);

    app.paste("Zh==");
    settle(&mut app);
    assert!(app.find("error").is_some());
    assert_eq!(
        app.take_announcements(),
        [(
            view::explain(Error::UnusedBits).into(),
            LiveRegion::Assertive
        )]
    );
}

#[test]
fn home_keeps_the_session_and_shows_its_status() {
    let mut app = open_tool();
    command(&mut app, Key::Command('d'));
    press(&mut app, Key::Text("Zg".into()));
    settle(&mut app);
    press(&mut app, Key::Left);
    let caret = (app.state.input.anchor, app.state.input.focus);

    // The error appears during the visit, and VoiceOver hears it on return.
    click(&mut app, "home");
    app.frame(1.);
    assert!(app.take_announcements().is_empty());
    assert_eq!(
        spoken(&app, "base64").1.as_deref(),
        Some("Contains input with an error")
    );
    click(&mut app, "base64");
    assert_eq!(app.state.input.text, "Zg");
    assert_eq!((app.state.input.anchor, app.state.input.focus), caret);
    assert_eq!(app.state.direction, Direction::Decode);
    assert!(app.state.input.focused);
    assert!(app.find("error").is_some());
    let padding = view::explain(Error::InvalidPadding);
    assert_eq!(
        app.take_announcements(),
        [(padding.into(), LiveRegion::Assertive)]
    );
    click(&mut app, "home");
    click(&mut app, "base64");
    assert!(app.take_announcements().is_empty());

    press(&mut app, Key::End);
    press(&mut app, Key::Text("==".into()));
    settle(&mut app);
    click(&mut app, "home");
    assert_eq!(spoken(&app, "base64").1.as_deref(), Some("Contains input"));
    click(&mut app, "base64");
    assert_eq!(app.state.result.text, "f");
}

#[test]
fn closing_the_window_discards_the_session_and_a_delayed_error() {
    let mut app = open_tool();
    command(&mut app, Key::Command('d'));
    press(&mut app, Key::Text("Z".into()));
    settle(&mut app);
    assert!(matches!(app.state.feedback, Feedback::Pending(_)));

    assert!(matches!(app.request_close(), rune::CloseResponse::Close));
    assert!(app.state.page == Page::Home);
    assert_eq!(app.state.direction, Direction::Encode);
    assert!(app.state.input.text.is_empty());
    assert_eq!(app.state.input.history_len(), (0, 0));
    assert!(matches!(app.state.feedback, Feedback::None));
    assert!(!app.state.work.is_busy());
    assert!(app.take_announcements().is_empty());
}

#[test]
fn copy_waits_for_the_clipboard_and_restarts_feedback_on_each_success() {
    let mut app = open_tool();
    command(&mut app, Key::Enter);
    assert!(app.take_copy_request().is_none());
    app.paste("Café\n🙂");
    settle(&mut app);
    for button in [true, false] {
        if button {
            click(&mut app, "copy");
        } else {
            command(&mut app, Key::Enter);
        }
        let write = app.take_copy_request().unwrap();
        assert_eq!(&*write, "Q2Fmw6kK8J+Zgg==");
        assert!(app.take_announcements().is_empty());
        app.complete_copy(write.id().unwrap(), Ok(()));
        app.frame(0.);
        assert_eq!(
            app.take_announcements(),
            [("Result copied".into(), rune::LiveRegion::Polite)]
        );
        assert!(app.state.input.focused);
        app.frame(1.);
        assert!(app.find("copied").is_some());
    }
    app.frame(0.51);
    assert!(app.find("copied").is_none());
    command(&mut app, Key::Enter);
    let write = app.take_copy_request().unwrap();
    app.complete_copy(
        write.id().unwrap(),
        Err(CopyError::Failed("unavailable".into())),
    );
    app.frame(0.);
    assert!(app.find("copy-error").is_some());
    assert_eq!(app.state.result.text, &*write);
    assert!(app.take_announcements().is_empty());
}

#[test]
fn clear_prevents_yank_from_restoring_deleted_text() {
    use rune::edit::{EditCmd, KeyCommands};
    let mut app = open_tool();
    // macOS can send yank: from Control-Y or a custom key binding.
    let selector = |app: &mut Runtime<BoxApp>, command| {
        app.core_mut().queue_edit_commands(KeyCommands {
            cmds: vec![command],
            from_selector: true,
        });
        app.frame(0.);
    };
    app.paste("private");
    app.frame(0.);
    selector(&mut app, EditCmd::DeleteWordBackward);
    assert!(app.state.input.text.is_empty());
    click(&mut app, "clear");
    selector(&mut app, EditCmd::Yank);
    assert!(app.state.input.text.is_empty());
    app.paste("new");
    app.frame(0.);
    command(&mut app, Key::Command('a'));
    selector(&mut app, EditCmd::Yank);
    assert_eq!(app.state.input.text, "new");
    assert_eq!(app.state.input.selected(), "new");
    assert_eq!(app.state.input.history_len(), (1, 0));
    command(&mut app, Key::Command('z'));
    assert!(app.state.input.text.is_empty());
}

#[test]
fn clear_discards_undo_pending_work_and_late_copy_feedback() {
    let mut app = open_tool();
    app.paste("first");
    settle(&mut app);
    command(&mut app, Key::Enter);
    let write = app.take_copy_request().unwrap();

    // Keep the new conversion pending until Clear, even on a fast worker.
    app.state.work = Latest::default().debounce(Duration::from_secs(30));
    app.paste("second");
    app.paste("third");
    command(&mut app, Key::Enter);
    assert!(app.state.work.is_pending());
    assert!(app.state.result.text.is_empty());
    assert!(app.take_copy_request().is_none());
    click(&mut app, "clear");
    assert!(!app.state.work.is_busy());
    app.complete_copy(write.id().unwrap(), Ok(()));
    command(&mut app, Key::Command('z'));
    settle(&mut app);
    assert!(app.state.input.focused);
    assert!(app.state.input.text.is_empty());
    assert!(app.state.result.text.is_empty());
    assert!(app.take_announcements().is_empty());
    assert!(app.take_copy_request().is_none());
}
