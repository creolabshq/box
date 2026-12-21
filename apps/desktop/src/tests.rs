use super::*;
use rune::{CopyError, Env, Key, Mods, Runtime};
use std::time::{Duration, Instant};

mod activity;

fn open_tool() -> Runtime<BoxApp> {
    let mut app = super::app().headless_runtime((960., 640.), Env::default());
    app.frame(0.);
    click(&mut app, "tools");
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

#[test]
fn the_picker_accepts_only_pasted_mcp_addresses_and_shows_the_server_before_approval() {
    let mut app = super::app().headless_runtime((960., 640.), Env::default());
    app.frame(0.);
    click(&mut app, "activity");
    click(&mut app, "t3");
    press(&mut app, Key::Text("https://cedar.example/mcp".into()));
    assert!(app.find_by_role("button", "Continue in T3 Code").is_err());
    for (url, accepted) in [
        ("https://cedar.example/mcp", true),
        ("http://cedar.example/mcp", false),
        ("http://localhost.example:4422/mcp", false),
        ("http://127.0.0.1:4422/mcp", true),
        ("http://[::1]:4422/mcp", true),
        ("http://localhost:4422/mcp", true),
        ("http://192.0.2.1:4422/mcp", false),
        ("https://reader:secret@cedar.example/mcp", false),
        ("https://cedar.example/mcp?token=secret", false),
        ("https://cedar.example/mcp#secret", false),
        ("https://cedar.example/other/mcp", false),
        ("https://cedar.example/../mcp", false),
        ("https://cedar.example:0/mcp", false),
        ("file:///mcp", false),
        ("https://cedar.t3.example/mcp", true),
    ] {
        click(&mut app, "paste-mcp");
        let request = app.take_clipboard_read_requests().pop().unwrap();
        app.complete_clipboard_read(request.id, ClipboardContent::new(url));
        app.frame(0.);
        assert_eq!(
            app.find_by_role("button", "Continue in T3 Code").is_ok(),
            accepted,
            "{url}"
        );
        assert_eq!(app.find_by_role("text", url).is_ok(), accepted);
        assert!(app.take_url_requests().is_empty());
    }
}

#[test]
fn agent_activity_opens_from_the_rail_without_the_tools_drawer() {
    let mut app = super::app().headless_runtime((960., 640.), Env::default());
    app.frame(0.);
    assert!(app.find_by_role("option", "Home").unwrap().item_selected);
    click(&mut app, "activity");
    assert!(app.find_by_role("button", "T3 Code").unwrap().focused);
    click(&mut app, "tools");
    app.paste("Field Guide");
    app.focus_by_role("option", "Tools");
    press(&mut app, Key::Down);
    let selected = app.find_by_role("option", "Agent activity").unwrap();
    assert!(selected.item_selected && selected.focused);
    command(&mut app, Key::Command('b'));
    assert!(app.find("drawer").is_none());
    assert!(app.find("toggle-drawer").is_none());
    press(&mut app, Key::Enter);
    assert!(app.find_by_role("button", "T3 Code").unwrap().focused);
    click(&mut app, "home");
    click(&mut app, "tools");
    assert_eq!(app.state.input.text, "Field Guide");
}

#[test]
fn navigation_keeps_its_names_selection_and_focus_when_the_sidebar_collapses() {
    let mut app = super::app().headless_runtime((1240., 720.), Env::default());
    app.frame(0.);
    app.focus_by_role("option", "Home");
    press(&mut app, Key::Down);
    for (width, labels) in [(1240., true), (460., false), (1240., true)] {
        app.set_viewport((width, 500.), 1.);
        app.frame(0.);
        let tools = app.find_by_role("option", "Tools").unwrap();
        assert!(tools.focused && tools.item_selected);
        let nav = app.find_by_role("option", "Agent activity").unwrap();
        assert_eq!(nav.rect[2] > 100., labels);
        assert_eq!(
            app.elements()
                .iter()
                .any(|e| e.text.as_deref() == Some("Agent activity")),
            labels
        );
        let [x, _, w, _] = app.presented("copy").unwrap().0;
        assert!(x + w <= width);
    }
    app.focus_by_role("option", "Base64");
    for width in [960., 1160.] {
        app.set_viewport((width, 500.), 1.);
        app.frame(0.);
        assert!(app.find_by_role("option", "Base64").unwrap().focused);
    }
}

#[test]
fn arrows_select_in_place_and_activation_returns_to_the_input() {
    let mut app = open_tool();
    app.paste("hello");
    settle(&mut app);
    app.focus_by_role("option", "Tools");
    app.frame(0.);
    for (arrow, name) in [(Key::Up, "Home"), (Key::Down, "Tools")] {
        press(&mut app, arrow);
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
    press(&mut app, Key::Down);
    assert!(app.find_by_role("option", "Base64").unwrap().focused);
    press(&mut app, Key::Enter);
    assert!(app.state.input.focused);
    assert_eq!(app.state.input.text, "hello");
}

#[test]
fn the_drawer_reports_an_error_that_appears_while_on_home() {
    let mut app = open_tool();
    command(&mut app, Key::Command('d'));
    press(&mut app, Key::Text("Zg".into()));
    settle(&mut app);
    app.focus_by_role("option", "Tools");
    app.frame(0.);
    press(&mut app, Key::Up);
    app.frame(1.);
    assert!(app.take_announcements().is_empty());
    press(&mut app, Key::Down);
    assert_eq!(
        spoken(&app, "drawer-base64").1.as_deref(),
        Some("Contains input with an error")
    );
    let error = view::explain(Error::InvalidPadding);
    assert_eq!(
        app.take_announcements(),
        [(error.into(), LiveRegion::Assertive)]
    );
    press(&mut app, Key::Enter);
    assert!(app.state.input.focused);
    assert!(app.take_announcements().is_empty());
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
            assert_eq!(copy.fill, view::theme::kit(dark, false).c.bg_accent);
        }
    }
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn embedded_geist_covers_interface_and_encoded_text_offline() {
    use rune::text::{FontConfig, TextSystem, decode_woff2};
    use view::theme::{FAMILIES, FONTS};
    let mut system = TextSystem::with_config(
        FontConfig::new()
            .fonts(FONTS)
            .families(FAMILIES.0, FAMILIES.1)
            .system_fonts(false),
    );
    let k = view::theme::kit(false, false);
    for (style, bytes) in [
        (k.ty.body, FONTS[0]),
        (k.ty.body_medium, FONTS[0]),
        (k.ty.mono, FONTS[1]),
    ] {
        let decoded = decode_woff2(bytes).unwrap();
        for sample in ["é", "Ł", "0"] {
            let layout = system.layout_rich(sample, &[], style, 1., None);
            let mut runs = layout.lines().flat_map(|line| line.glyph_runs());
            let run = runs.next().unwrap();
            assert_ne!(run.glyphs().next().unwrap().id, 0);
            assert!(run.run().font().blob.data() == decoded, "{sample}");
        }
    }
}

#[test]
fn accent_controls_keep_their_contrast_in_both_appearances() {
    use rune::Color;
    use rune_kit::over;

    let contrast = |fg: Color, bg: Color| {
        let (a, b) = (fg.luminance(), bg.luminance());
        (a.max(b) + 0.05) / (a.min(b) + 0.05)
    };
    for (dark, contrast_mode) in [(false, false), (true, false), (false, true), (true, true)] {
        let c = &view::theme::kit(dark, contrast_mode).c;
        let selected = over(c.surface_weak, c.page);
        for overlay in [Color::TRANSPARENT, c.contrast_hover, c.contrast_pressed] {
            assert!(contrast(c.submit_fg, over(overlay, c.bg_accent)) >= 4.5);
        }
        for overlay in [Color::TRANSPARENT, c.hover, c.pressed] {
            assert!(contrast(c.text_accent, over(overlay, selected)) >= 4.5);
        }
        let surfaces = [
            c.page,
            c.bg_base,
            c.surface_base,
            c.surface_raised,
            c.surface_weak,
        ];
        for surface in surfaces.into_iter().flat_map(|under| {
            [Color::TRANSPARENT, c.hover, c.pressed].map(|overlay| over(overlay, under))
        }) {
            assert!(contrast(c.border_focus, surface) >= 3.);
            for ink in [
                c.text_muted,
                c.text_faint,
                c.danger.fg,
                c.success.fg,
                c.info.fg,
                c.warning.fg,
            ] {
                assert!(contrast(ink, surface) >= 4.5, "{ink:?} on {surface:?}");
            }
        }
    }
}

#[test]
fn disabled_copy_dims_the_entire_button_in_both_appearances() {
    let mut app = open_tool();
    for (dark, accent) in [(false, 0x0a0a0a), (true, 0xf9fbff)] {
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
    let [x, _, width, _] = app.presented("copy").unwrap().0;
    assert!(x + width <= 640.);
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
    press(&mut app, Key::Escape);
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
    assert!(app.find_by_role("option", "Home").unwrap().item_selected);
    assert!(app.find("drawer").is_none());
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
fn segment_selection_glides_on_click_and_lands_at_once_with_keys_or_reduced_motion() {
    let mut app = open_tool();
    let rect = |app: &Runtime<BoxApp>, key: &str| app.presented(key).unwrap().0;
    let selection = |app: &Runtime<BoxApp>| rect(app, "Direction-pill");
    let start = rect(&app, "encode");
    let end = rect(&app, "decode");
    assert_eq!(selection(&app), start);
    command(&mut app, Key::Command('d'));
    assert_eq!(selection(&app), end);
    command(&mut app, Key::Command('e'));
    assert_eq!(selection(&app), start);
    click(&mut app, "decode");
    app.frame(0.06);
    let mid = selection(&app);
    assert!(start[0] < mid[0] && mid[0] < end[0], "{mid:?}");
    assert!(mid[2] > start[2]);
    app.frame(1.);
    assert_eq!(selection(&app), end);
    app.focus_by_role("radio", "Decode");
    press(&mut app, Key::Left);
    assert_eq!(selection(&app), start);
    app.set_system_reduced_motion(true);
    app.frame(0.);
    click(&mut app, "decode");
    assert_eq!(selection(&app), end);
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
fn home_keeps_the_base64_session() {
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
    click(&mut app, "tools");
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
    click(&mut app, "tools");
    assert!(app.take_announcements().is_empty());

    press(&mut app, Key::End);
    press(&mut app, Key::Text("==".into()));
    settle(&mut app);
    click(&mut app, "home");
    click(&mut app, "tools");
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
