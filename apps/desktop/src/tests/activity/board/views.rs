use super::*;
use rune::rune_a11y::Action;

#[test]
fn switching_views_keeps_the_results_and_the_next_check() {
    let t3 = T3::new();
    let mut app = connect(&t3, Prefs::memory());
    t3.check(
        &mut app,
        "dev-grant",
        projects(),
        json!([thread(
            "trail",
            "field-guide",
            "Index trail maps",
            "running",
            NOW
        )]),
    );
    wait(&mut app, |app| (cards(app).len() == 1).then_some(()));
    let entries = cards(&app);
    app.find_by_role("button", &entries[0]).unwrap();
    click(&mut app, "home");
    click(&mut app, "activity");
    assert_view(&app, "Kanban");
    assert_eq!(focused(&app), "Kanban");
    app.frame(15.);
    press(&mut app, Key::Right);
    assert_view(&app, "List");
    assert_eq!(focused(&app), "List");
    assert_eq!(
        app.presented("View-pill").unwrap().0,
        app.presented("list").unwrap().0
    );
    assert!(lanes(&app).is_empty());
    assert_eq!(cards(&app), entries);
    assert!(
        app.accessibility_action_by_role("button", &entries[0], Action::Click, None)
            .unwrap()
    );
    app.frame(0.);
    assert_eq!(focused(&app), entries[0]);
    press(&mut app, Key::Escape);
    assert_eq!(focused(&app), "List");
    press(&mut app, Key::Left);
    assert_view(&app, "Kanban");
    assert_eq!(lanes(&app)[0].0, "Working, 1 current");
    press(&mut app, Key::Tab);
    assert_eq!(focused(&app), "Refresh");
    click(&mut app, "list");
    app.frame(0.06);
    let pill = app.presented("View-pill").unwrap().0;
    assert!(
        pill[0] > app.presented("kanban").unwrap().0[0]
            && pill[0] < app.presented("list").unwrap().0[0]
    );
    app.frame(14.);
    assert!(t3.listener.accept().is_err());
    app.frame(1.);
    t3.check(&mut app, "dev-grant", projects(), json!([]));
    wait(&mut app, |app| {
        app.find_by_role("text", "No matching activity").ok()
    });
    assert_view(&app, "List");
    assert!(app.find_by_role("text", "This Mac").is_ok());
    press(&mut app, Key::Down);
    assert_eq!(focused(&app), "List");
    assert!(app.take_announcements().is_empty());
}

#[test]
fn each_edition_remembers_only_its_view_across_launches() {
    let t3 = T3::new();
    let vault = Arc::new(Vault::default());
    let dir = std::env::temp_dir().join(format!("box-views-{}", std::process::id()));
    std::fs::create_dir(&dir).unwrap();
    let launch = |edition: (&'static str, &'static str), token| {
        let mut app = desktop_with_prefs(edition, &vault, Prefs::at(dir.join(edition.1)));
        if app.find("t3").is_some() {
            issue(t3.exchange(&mut app, edition.0), token);
        }
        t3.check(
            &mut app,
            token,
            projects(),
            json!([
                thread("trail", "field-guide", "Index trail maps", "running", NOW),
                thread("dial", "pocket-radio", "Tune the dial", "waiting", NOW),
            ]),
        );
        wait(&mut app, |app| (cards(app).len() == 2).then_some(()));
        app
    };
    let mut app = launch(DEV, "dev-grant");
    assert_view(&app, "Kanban");
    click(&mut app, "list");
    press(&mut app, Key::Down);
    press(&mut app, Key::Down);
    assert_eq!(focused(&app), cards(&app)[1]);
    drop(app);

    assert_view(&launch(BOX, "box-grant"), "Kanban");
    let mut app = launch(DEV, "dev-grant");
    assert_view(&app, "List");
    click(&mut app, "activity");
    press(&mut app, Key::Enter);
    assert_eq!(focused(&app), cards(&app)[0]);
    drop(app);
    let path = dir.join(DEV.1);
    let saved = std::fs::read_to_string(&path).unwrap();
    assert!(!saved.contains("marker") && !saved.contains("dev-grant") && !saved.contains("dial"));
    Prefs::at(path).set("activityView", &3).unwrap();
    assert_view(&launch(DEV, "dev-grant"), "Kanban");
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn cedar_keeps_its_own_focus_and_last_known_entries_in_both_views() {
    let t3 = T3::new();
    let mac = Arc::new(Mac::default());
    let mut app = connect_on(&t3, &mac, Prefs::memory());
    let rows = |maps, dial| {
        json!([
            thread("trail", "shared", "Index trail maps", maps, NOW),
            thread("dial", "shared", "Tune the dial", dial, NOW),
        ])
    };
    let (local, remote) = machines::both(&t3, &mut app);
    machines::complete(&t3, &mut app, local, rows("running", "waiting"));
    machines::complete(&t3, &mut app, remote, rows("completed", "running"));
    wait(&mut app, |app| (cards(app).len() == 4).then_some(()));
    app.frame(30.);
    let (local, remote) = machines::both(&t3, &mut app);
    machines::complete(&t3, &mut app, local, rows("running", "waiting"));
    remote.request.respond(503, "", json!({}));
    let checked = format!("Last known {}", when(NOW));
    wait(&mut app, |app| app.find_by_role("text", &checked).ok());
    let maps = format!(
        "{checked}. Index trail maps. Completed. Almanac, Cedar. Last activity {}. Open in T3 Code",
        when(NOW)
    );
    let local = card("Index trail maps", "In progress", "Field Guide", Some(NOW));
    let board = cards(&app);
    assert_eq!(board.len(), 4);
    assert_eq!(board[0], local);
    assert_eq!(board[3], maps);
    assert_eq!(lanes(&app)[0].0, "Working, 1 current");
    assert_eq!(lanes(&app)[4].0, "Completed, 0 current");
    let dividers = |app: &App| {
        app.elements()
            .iter()
            .filter(|e| e.text.as_deref() == Some("Last known"))
            .count()
    };
    assert_eq!(dividers(&app), 2);
    let local_key = app.find_by_role("button", &local).unwrap().key.unwrap();
    click(&mut app, &local_key);
    assert_eq!(
        open::launches(&mut app, &mac, 1),
        [format!("t3code://threads/{MAC}/trail")]
    );
    let cedar_key = app.find_by_role("button", &maps).unwrap().key.unwrap();
    app.wheel_xy(420., 320., -1200., 0.);
    app.frame(0.);
    app.settle_all();
    click(&mut app, &cedar_key);
    assert_eq!(focused(&app), maps);
    let route = "t3code://threads/cedar/trail";
    assert_eq!(open::launches(&mut app, &mac, 2)[1], route);
    click(&mut app, "list");
    assert_eq!(focused(&app), maps);
    let row = app.find_by_role("button", &maps).unwrap();
    assert!(row.visible[2] >= row.rect[2] - 1.);
    assert_eq!(cards(&app), [0, 2, 1, 3].map(|i| board[i].as_str()));
    assert_eq!(dividers(&app), 1);
    assert!(app.find_by_role("text", &checked).is_ok());
    assert!(app.find_by_role("text", "Cedar").is_ok());
    assert_eq!(spoken(&app, &cedar_key).0.as_deref(), Some(maps.as_str()));
    mac.accepts.store(false, Ordering::SeqCst);
    press(&mut app, Key::Enter);
    assert_eq!(open::launches(&mut app, &mac, 3)[2], route);
    let error = "macOS couldn’t open this main thread. Select it again to retry, or find it in T3 Code under Cedar → Almanac → Index trail maps.";
    assert!(app.find_by_role("text", error).is_ok());
    assert_eq!(
        app.take_announcements(),
        [(error.into(), LiveRegion::Assertive)]
    );
    press(&mut app, Key::Escape);
    assert!(app.find_by_role("text", error).is_err());
    assert_eq!(focused(&app), maps);
    mac.accepts.store(true, Ordering::SeqCst);
    press(&mut app, Key::Up);
    assert_eq!(focused(&app), board[1]);
    assert!(app.accessibility_action(&cedar_key, Action::Click, None));
    app.frame(0.);
    assert_eq!(open::launches(&mut app, &mac, 4)[3], route);
    assert_eq!(focused(&app), maps);
    click(&mut app, "home");
    click(&mut app, "activity");
    assert_eq!(focused(&app), "List");
    press(&mut app, Key::Left);
    press(&mut app, Key::Enter);
    assert_eq!(focused(&app), maps);
    assert!(app.take_url_requests().is_empty());
    assert!(app.take_announcements().is_empty());
}

#[test]
fn snoozed_threads_wake_in_place_and_settled_threads_open_from_kanban() {
    let t3 = T3::new();
    let mac = Arc::new(Mac::default());
    let mut app = connect_on(&t3, &mac, Prefs::memory());
    let nap = with(
        thread("dial", "pocket-radio", "Tune the dial", "running", NOW),
        json!({"snoozed":true, "snoozedUntil":iso(NOW + 2000)}),
    );
    let settled = with(
        thread("trail", "field-guide", "Index trail maps", "completed", NOW),
        json!({"settled":true}),
    );
    t3.check(&mut app, "dev-grant", projects(), json!([nap, settled]));
    wait(&mut app, |app| (cards(app).len() == 2).then_some(()));
    let counts = |app: &App| {
        lanes(app)
            .into_iter()
            .map(|(label, _)| label)
            .collect::<Vec<_>>()
    };
    assert_eq!(
        counts(&app),
        [
            "Working, 0 current",
            "Snoozed, 1 current",
            "Settled, 1 current"
        ]
    );
    app.focus_by_role("button", &cards(&app)[1]);
    press(&mut app, Key::Enter);
    assert_eq!(
        open::launches(&mut app, &mac, 1),
        [format!("t3code://threads/{MAC}/trail")]
    );
    click(&mut app, "list");
    assert_eq!(focused(&app), "List");
    assert!(cards(&app).is_empty());
    click(&mut app, "kanban");
    app.focus_by_role("button", &cards(&app)[0]);
    app.frame(2.);
    assert_eq!(
        counts(&app),
        [
            "Working, 1 current",
            "Snoozed, 0 current",
            "Settled, 1 current"
        ]
    );
    assert!(focused(&app).starts_with("Tune the dial. In progress."));
    assert!(t3.listener.accept().is_err());
}

#[test]
fn scrollbars_follow_overflow_and_drag_the_board_without_moving_focus() {
    let t3 = T3::new();
    let mut app = connect(&t3, Prefs::memory());
    app.set_system_scroll_bars(rune::ScrollBars::WhenScrolling);
    app.set_viewport((460., 400.), 1.);
    let rows = ["a", "b", "c", "d", "e"].map(|id| thread(id, "field-guide", id, "running", NOW));
    t3.check(&mut app, "dev-grant", projects(), rows.into());
    wait(&mut app, |app| (cards(app).len() == 5).then_some(()));
    click(&mut app, "activity");
    press(&mut app, Key::Down);
    let first = focused(&app);
    let thumbs = |app: &mut App| {
        app.frame(1.);
        app.settle_all();
        app.elements()
            .into_iter()
            .filter(|e| e.key.as_deref() == Some("thumb") && e.opacity > 0.)
            .map(|e| e.visible)
            .filter(|[_, _, w, h]| *w > 0. && *h > 0.)
            .collect::<Vec<_>>()
    };
    let bars = thumbs(&mut app);
    assert_eq!(bars.len(), 2);
    let [left, top, width, height] = app.presented("activity-threads").unwrap().0;
    assert!(
        bars.iter()
            .all(|[x, y, _, _]| *x >= left + width || *y >= top + height)
    );
    let [x, y, w, h] = bars.into_iter().find(|r| r[2] > r[3]).unwrap();
    let (x, y) = (x + w / 2., y + h / 2.);
    app.pointer_move(x, y);
    app.pointer_down(x, y);
    app.pointer_move(440., y);
    app.frame(1. / 60.);
    app.pointer_up(440., y);
    app.frame(0.);
    assert!(lanes(&app)[0].1[0] < 0.);
    assert_eq!(focused(&app), first);
    click(&mut app, "list");
    let bars = thumbs(&mut app);
    assert_eq!(bars.len(), 1);
    assert!(bars[0][3] > bars[0][2]);
    app.set_viewport((1160., 820.), 1.);
    assert!(thumbs(&mut app).is_empty());
}

#[test]
fn an_unchanged_check_leaves_the_scroll_position_alone() {
    let t3 = T3::new();
    let mut app = connect(&t3, Prefs::memory());
    app.set_viewport((460., 400.), 1.);
    app.set_wall_time(UNIX_EPOCH + Duration::from_millis(NOW as u64 + 45_000));
    let threads = json!([
        thread("trail", "field-guide", "Index trail maps", "running", NOW),
        thread("peak", "field-guide", "Check elevations", "running", NOW),
        thread("pass", "field-guide", "Check passes", "running", NOW),
        thread("lake", "field-guide", "Check water levels", "running", NOW),
        thread("hut", "field-guide", "Check cabins", "running", NOW),
        thread("dial", "pocket-radio", "Tune the dial", "waiting", NOW),
        thread("proof", "almanac", "Print the proof", "failed", NOW),
        thread("atlas", "almanac", "Print the atlas", "completed", NOW),
    ]);
    t3.check(&mut app, "dev-grant", projects(), threads.clone());
    wait(&mut app, |app| (cards(app).len() == 8).then_some(()));
    click(&mut app, "activity");
    press(&mut app, Key::Down);
    let first = focused(&app);
    app.wheel(240., 240., -800.);
    app.frame(0.);
    app.settle_all();
    app.wheel_xy(240., 240., -1600., 0.);
    app.frame(0.);
    app.settle_all();
    let position = |app: &App| app.find_by_role("button", &first).unwrap().rect;
    let before = position(&app);
    assert!(before[0] < 0. && before[1] < 0., "{before:?}");
    let [x, _, w, _] = lanes(&app).last().unwrap().1;
    assert!(x > 0. && x + w <= 460.);
    app.frame(30.);
    t3.check(&mut app, "dev-grant", projects(), threads);
    wait(&mut app, |app| {
        app.find_by_role("text", &format!("Checked {}", when(NOW + MINUTE)))
            .ok()
    });
    app.settle_all();
    assert_eq!(focused(&app), first);
    assert_eq!(position(&app), before);
}

#[test]
fn regrouping_a_thread_keeps_its_keyboard_focus() {
    let t3 = T3::new();
    let mut app = connect(&t3, Prefs::memory());
    let trail = thread("trail", "field-guide", "Index trail maps", "running", NOW);
    let dial = thread(
        "dial",
        "pocket-radio",
        "Tune the dial",
        "running",
        NOW - MINUTE,
    );
    let grouped = with(
        trail.clone(),
        json!({"group":{"id":"review", "name":"Map review"}}),
    );
    t3.check(
        &mut app,
        "dev-grant",
        projects(),
        json!([trail.clone(), dial.clone()]),
    );
    wait(&mut app, |app| (cards(app).len() == 2).then_some(()));
    app.focus_by_role("button", &cards(&app)[0]);
    app.frame(0.);
    assert!(focused(&app).starts_with("Index trail maps"));
    for (thread, in_group) in [(grouped, true), (trail, false)] {
        app.frame(30.);
        t3.check(
            &mut app,
            "dev-grant",
            projects(),
            json!([thread, dial.clone()]),
        );
        wait(&mut app, |app| {
            (cards(app)[0].contains("Map review") == in_group).then_some(())
        });
        assert_eq!(focused(&app), cards(&app)[0]);
    }
}

#[test]
fn checks_keep_focus_on_the_thread_then_its_neighbors_then_the_switch() {
    for view in ["kanban", "list"] {
        let t3 = T3::new();
        let mut app = connect(&t3, Prefs::memory());
        let trail = |status| thread("trail", "field-guide", "Index trail maps", status, NOW);
        let dial = thread("dial", "pocket-radio", "Tune the dial", "waiting", NOW);
        let proof = thread("proof", "almanac", "Print the proof", "failed", NOW);
        let atlas = thread(
            "atlas",
            "almanac",
            "Print the atlas",
            "completed",
            NOW - DAY,
        );
        let check = |app: &mut App, threads: Value| {
            let count = threads.len();
            t3.check(app, "dev-grant", projects(), threads);
            wait(app, |app| (cards(app).len() == count).then_some(()));
        };
        check(
            &mut app,
            json!([trail("running"), dial.clone(), atlas.clone()]),
        );
        click(&mut app, view);
        press(&mut app, Key::Down);
        assert!(focused(&app).starts_with("Index trail maps"));
        app.frame(30.);
        check(
            &mut app,
            json!([trail("failed"), dial.clone(), proof.clone(), atlas.clone()]),
        );
        assert!(focused(&app).starts_with("Index trail maps. Failed"));

        app.frame(30.);
        t3.call(&mut app, "dev-grant", "t3_environment_links")
            .request
            .respond(503, "", json!({}));
        wait(&mut app, |app| {
            (cards(app)[0].starts_with("Last known")).then_some(())
        });
        assert!(focused(&app).starts_with(&format!(
            "Last known {}. Index trail maps",
            when(NOW + 30_000)
        )));

        app.frame(30.);
        check(&mut app, json!([dial.clone(), proof.clone(), atlas]));
        assert!(
            focused(&app).starts_with("Print the atlas"),
            "{}",
            focused(&app)
        );
        app.frame(30.);
        check(&mut app, json!([dial, proof]));
        assert!(focused(&app).starts_with("Print the proof"));
        app.frame(30.);
        check(&mut app, json!([]));
        assert_eq!(focused(&app).to_lowercase(), view);

        app.frame(30.);
        check(&mut app, json!([trail("running")]));
        press(&mut app, Key::Tab);
        assert_eq!(focused(&app), "Refresh");
        app.frame(30.);
        check(&mut app, json!([]));
        assert_eq!(focused(&app), "Refresh");
        assert!(app.take_announcements().is_empty());
        assert!(app.take_url_requests().is_empty());
    }
}
