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

fn key(app: &mut Runtime<BoxApp>, key: Key) {
    app.key(KeyEvent {
        key,
        mods: Mods::NONE,
    });
    app.frame(0.);
}

#[test]
fn arrows_select_in_place_and_activation_returns_to_the_input() {
    let mut app = open_tool();
    app.paste("hello");
    settle(&mut app);
    app.focus_by_role("option", "Tools");
    app.frame(0.);
    for (arrow, name) in [(Key::Up, "Home"), (Key::Down, "Tools")] {
        key(&mut app, arrow);
        let option = app.find_by_role("option", name).unwrap();
        assert!(option.focused && option.item_selected);
        assert_eq!(
            app.find_by_role("listbox", "Tools").is_ok(),
            name == "Tools"
        );
    }
    let tool = app.find_by_role("option", "Base64").unwrap();
    assert!(tool.item_selected);
    assert_eq!(tool.description.as_deref(), Some("Contains input"));
    app.focus_by_role("option", "Base64");
    app.frame(0.);
    key(&mut app, Key::Down);
    assert!(app.find_by_role("option", "Base64").unwrap().focused);
    key(&mut app, Key::Enter);
    assert!(app.state.input.focused);
    assert_eq!(app.state.input.text, "hello");
}

#[test]
fn both_tool_rows_report_the_visible_conversion_error() {
    let mut app = open_tool();
    app.paste("hello");
    settle(&mut app);
    app.update(|app, tx| {
        app.feedback = Feedback::OutOfMemory;
        app.result = TextEdit::default();
        tx.instant();
    });
    app.frame(0.);
    let input = app.find_by_role("textbox", "Text").unwrap();
    assert!(input.focused);
    let message = Some("Not enough memory to encode this text.");
    assert_eq!(input.description.as_deref(), message);
    let row = app.find_by_role("option", "Base64").unwrap();
    assert_eq!(row.description.as_deref(), message);
    click(&mut app, "home");
    let row = app.find_by_role("button", "Base64").unwrap();
    assert_eq!(row.description.as_deref(), message);
}

#[test]
fn overlay_activation_focuses_input_and_dismissal_restores_the_prior_field() {
    let mut app = open_tool();
    app.set_viewport((460., 400.), 1.);
    app.frame(0.);
    click(&mut app, "result");
    command(&mut app, Key::Command('b'));
    command(&mut app, Key::Command('b'));
    assert!(app.state.result.focused);
    click(&mut app, "toggle-drawer");
    click(&mut app, "drawer-base64");
    assert!(app.find("drawer").is_none());
    assert!(app.state.input.focused);
    command(&mut app, Key::Command('b'));
    app.set_viewport((640., 400.), 1.);
    app.frame(0.);
    assert!(app.find("scrim").is_none());
    app.set_viewport((639., 400.), 1.);
    app.frame(0.);
    assert!(app.find("drawer").is_none());
}

#[test]
fn appearance_follows_the_current_system_only_without_an_override() {
    use rune::{ColorScheme, prefs::Prefs};
    let mut app = open_tool();
    let dir = std::env::temp_dir().join(format!("box-appearance-{}", std::process::id()));
    std::fs::create_dir(&dir).unwrap();
    let path = dir.join("prefs.json");
    let mut prefs = Prefs::at(&path);
    prefs.set("appearance", "Old theme").unwrap();
    app.state.appearance = Appearance::load(prefs);
    assert_eq!(app.state.appearance.choice, ColorScheme::System);
    for (name, override_dark) in [
        ("Dark", Some(true)),
        ("Light", Some(false)),
        ("System", None),
    ] {
        let [_, menu] = app.state.view_menu();
        let item = menu
            .children()
            .unwrap()
            .iter()
            .find(|i| i.title() == name)
            .unwrap();
        app.update(|app, tx| assert!(item.invoke(app, tx)));
        assert_eq!(
            Appearance::load(Prefs::at(&path)).choice,
            app.state.appearance.choice
        );
        let [_, menu] = app.state.view_menu();
        let checked: Vec<_> = menu
            .children()
            .unwrap()
            .iter()
            .filter(|item| item.is_checked())
            .map(|item| item.title())
            .collect();
        assert_eq!(checked, [name]);
        for system_dark in [false, true] {
            app.set_system_dark(system_dark);
            app.frame(0.);
            app.settle_all();
            app.frame(0.);
            let copy = app.find_by_role("button", "Copy result").unwrap();
            let dark = override_dark.unwrap_or(system_dark);
            assert_eq!(copy.fill, view::theme::neutral(dark).c.bg_accent);
        }
    }
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn embedded_figtree_covers_both_subsets_at_every_weight() {
    use rune::text::{FontConfig, TextSystem, decode_woff2};
    use view::theme::{FAMILIES, FONTS};
    let mut system = TextSystem::with_config(
        FontConfig::new()
            .fonts(FONTS)
            .families(FAMILIES.0, FAMILIES.1)
            .system_fonts(false),
    );
    for (i, weight) in [400., 500., 600., 700.].into_iter().enumerate() {
        let fonts = &FONTS[2 * i..2 * i + 2];
        let style = rune::TextStyle::new(14., weight);
        for (sample, bytes) in ["é", "Ł"].into_iter().zip(fonts) {
            let layout = system.layout_rich(sample, &[], style, 1., None);
            let mut runs = layout.lines().flat_map(|line| line.glyph_runs());
            let run = runs.next().unwrap();
            assert_ne!(run.glyphs().next().unwrap().id, 0);
            let decoded = decode_woff2(bytes).unwrap();
            assert!(run.run().font().blob.data() == decoded, "{weight} {sample}");
        }
    }
}

#[test]
fn disabled_copy_dims_the_entire_button_in_both_appearances() {
    let mut app = open_tool();
    for (dark, accent) in [(false, 0x1b1b1b), (true, 0xf1f1f1)] {
        app.set_system_dark(dark);
        app.frame(0.);
        app.settle_all();
        app.frame(0.);
        let copy = app.find_by_role("button", "Copy result").unwrap();
        assert_eq!(copy.layer_opacity, 0.5);
        assert_eq!(copy.fill, rune::Color::srgb(accent));
    }
}

#[test]
fn drawer_docks_at_640_and_overlays_only_the_page_at_639() {
    let mut app = open_tool();
    app.set_titlebar_inset(100.);
    app.set_viewport((640., 440.), 1.);
    app.frame(0.);
    assert_eq!(app.presented("drawer").unwrap().0, [76., 0., 200., 440.]);
    assert!(app.find_by_role("text", "Tools").unwrap().rect[0] >= 100.);
    let docked = app.presented("input").unwrap().0[2];
    command(&mut app, Key::Command('b'));
    assert!(app.find("drawer").is_none());
    assert!(app.presented("toggle-drawer").unwrap().0[0] >= 100.);
    assert_eq!(app.presented("input").unwrap().0[2], docked + 200.);
    assert!(app.state.input.focused);
    click(&mut app, "toggle-drawer");
    assert_eq!(app.presented("input").unwrap().0[2], docked);

    app.set_titlebar_inset(0.);
    app.set_full_screen_top_inset(52.);
    app.frame(0.);
    assert!(app.presented("toggle-drawer").unwrap().0[1] >= 52.);
    assert!(app.presented("drawer").unwrap().0[1] >= 52.);
    app.set_full_screen_top_inset(0.);
    app.set_viewport((639., 440.), 1.);
    app.frame(0.);
    assert!(app.find("drawer").is_none());
    for name in ["Clear", "Copy result"] {
        assert_eq!(app.find_by_role("button", name).unwrap().rect[2], 32.);
    }
    click(&mut app, "input");
    command(&mut app, Key::Command('b'));
    assert_eq!(app.presented("drawer").unwrap().0, [76., 0., 200., 440.]);
    assert_eq!(app.presented("scrim").unwrap().0, [76., 0., 563., 440.]);
    assert!(app.find_by_role("option", "Base64").unwrap().focused);
    key(&mut app, Key::Escape);
    assert!(app.state.input.focused);
    click(&mut app, "toggle-drawer");
    click(&mut app, "scrim");
    assert!(app.find("drawer").is_none());
    assert!(
        app.find_by_role("button", "Toggle Tools drawer")
            .unwrap()
            .focused
    );
    click(&mut app, "toggle-drawer");
    click(&mut app, "home");
    assert!(app.find("base64").is_some());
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
