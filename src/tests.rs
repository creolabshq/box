use super::*;
use rune::{CopyError, Env, Key, Mods, Runtime};
use std::time::{Duration, Instant};

fn open_tool() -> Runtime<BoxApp> {
    let mut app = Runtime::new(
        BoxApp::default(),
        view::window,
        (960., 640.),
        Env::default(),
    );
    app.poll = Some(BoxApp::poll);
    app.on_key = Some(BoxApp::shortcut);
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

fn settle(app: &mut Runtime<BoxApp>) {
    app.frame(0.);
    let start = Instant::now();
    while app.state.work.is_busy() {
        assert!(start.elapsed() < Duration::from_secs(5));
        std::thread::yield_now();
        app.frame(0.);
    }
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
