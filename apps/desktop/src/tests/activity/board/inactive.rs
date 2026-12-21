use super::*;

fn enter_days(app: &mut App, value: &str) {
    command(app, Key::Command('a'));
    if value.is_empty() {
        press(app, Key::Backspace);
    } else {
        press(app, Key::Text(value.into()));
    }
    press(app, Key::Enter);
}

#[test]
fn the_header_filters_all_projects_by_keyboard_without_another_check() {
    let t3 = T3::new();
    let mut app = connect(&t3, Prefs::memory());
    let old = NOW - 9 * DAY;
    let proof = thread(
        "proof",
        "almanac",
        "Review the print proof",
        "completed",
        old,
    );
    t3.check(
        &mut app,
        "dev-grant",
        projects(),
        json!([
            thread("legend", "field-guide", "Draw the legend", "failed", NOW),
            thread("atlas", "almanac", "Print the atlas", "completed", old),
            with(proof, json!({"waitingForInput": true, "settled": true})),
        ]),
    );
    wait(&mut app, |app| (cards(app).len() == 2).then_some(()));
    let ask = card(
        "Review the print proof",
        "Awaiting response",
        "Almanac",
        Some(old),
    );
    let failed = card("Draw the legend", "Failed", "Field Guide", Some(NOW));
    let completed = card("Print the atlas", "Completed", "Almanac", Some(old));
    assert_eq!(cards(&app), [ask.as_str(), &failed]);
    app.set_viewport((460., 400.), 1.);
    app.focus_by_role("button", "Refresh");
    press(&mut app, Key::Tab);
    assert_eq!(focused(&app), "Inactive main threads");
    press(&mut app, Key::Enter);
    assert!(app.find_by_role("radio", "Show for").unwrap().focus_visible);
    for (role, label) in [
        ("radio", "Hide"),
        ("radio", "Show for"),
        ("radio", "Always show"),
        ("textbox", "Days"),
        ("button", "Done"),
    ] {
        let control = app.find_by_role(role, label).unwrap();
        assert!(control.visible[3] >= 24., "{label}");
    }
    press(&mut app, Key::Left);
    assert_eq!(focused(&app), "Hide");
    press(&mut app, Key::Tab);
    assert_eq!(focused(&app), "Done");
    press(&mut app, Key::Enter);
    assert_eq!(focused(&app), "Inactive main threads");
    assert_eq!(cards(&app), [ask.as_str()]);
    assert_eq!(lanes(&app).len(), 4);

    app.set_system_dark(true);
    click(&mut app, "list");
    assert_view(&app, "List");
    assert_eq!(cards(&app), [ask.as_str()]);
    press(&mut app, Key::Tab);
    press(&mut app, Key::Tab);
    press(&mut app, Key::Enter);
    press(&mut app, Key::Right);
    press(&mut app, Key::Right);
    assert_eq!(focused(&app), "Always show");
    press(&mut app, Key::Tab);
    press(&mut app, Key::Enter);
    let all = [ask, failed, completed];
    assert_eq!(cards(&app), all);
    click(&mut app, "kanban");
    assert_eq!(cards(&app), all);
    assert_eq!(lanes(&app)[5].0, "Completed, 1 current");
    assert!(t3.listener.accept().is_err());
}

#[test]
fn last_known_cards_use_the_new_day_limit_and_their_own_clock() {
    let t3 = T3::new();
    let mut app = connect(&t3, Prefs::memory());
    let updated = NOW - DAY + 1000;
    let legend = thread(
        "legend",
        "field-guide",
        "Draw the legend",
        "completed",
        updated,
    );
    let nap = |id, request| {
        with(
            thread(id, "almanac", "Print the atlas", "completed", NOW - 3 * DAY),
            json!({"snoozed":true, "snoozedUntil":iso(NOW + 2000), "waitingForInput":request}),
        )
    };
    t3.check(
        &mut app,
        "dev-grant",
        projects(),
        json!([
            legend,
            nap("old", false),
            nap("ask", true),
            with(
                thread(
                    "helper",
                    "field-guide",
                    "Measure the trails",
                    "running",
                    NOW
                ),
                json!({"parentThreadId":"legend","relationshipToParent":"subagent"})
            ),
        ]),
    );
    wait(&mut app, |app| (cards(app).len() == 3).then_some(()));
    assert!(app.find_by_role("group", "Snoozed, 2 current").is_ok());
    click(&mut app, "refresh");
    t3.call(&mut app, "dev-grant", "t3_environment_links")
        .request
        .respond(503, "", json!({}));
    wait(&mut app, |app| {
        app.find_by_role("group", "Snoozed, 0 current").ok()
    });

    click(&mut app, "inactive");
    press(&mut app, Key::Tab);
    assert!(app.find_by_role("textbox", "Days").unwrap().focused);
    enter_days(&mut app, "1");
    click(&mut app, "list");
    press(&mut app, Key::Down);
    app.frame(0.999);
    let stale = |label| format!("Last known {}. {label}", when(NOW));
    assert_eq!(
        cards(&app),
        [stale(card(
            "Draw the legend",
            "Completed",
            "Field Guide",
            Some(updated)
        ))]
    );
    assert_eq!(focused(&app), cards(&app)[0]);
    app.frame(0.001);
    assert!(cards(&app).is_empty());
    assert_eq!(focused(&app), "List");
    app.frame(1.);
    assert_eq!(
        cards(&app),
        [stale(card(
            "Print the atlas",
            "Awaiting response",
            "Almanac",
            Some(NOW - 3 * DAY)
        ))]
    );
    click(&mut app, "kanban");
    assert_eq!(lanes(&app)[0].0, "Awaiting response, 0 current");
    assert!(t3.listener.accept().is_err());
}

#[test]
fn the_editor_keeps_the_applied_limit_when_another_preference_saves_after_a_failure() {
    let t3 = T3::new();
    let dir = std::env::temp_dir().join(format!("box-limit-{}", std::process::id()));
    std::fs::create_dir(&dir).unwrap();
    let path = dir.join("prefs.json");
    let mut prefs = Prefs::at(&path);
    prefs.set("unconfirmedRevocation", &true).unwrap();
    let mut app = connect(&t3, prefs);
    t3.check(&mut app, "dev-grant", projects(), json!([]));
    wait(&mut app, |app| app.find("inactive"));

    std::fs::rename(&path, dir.join("saved")).unwrap();
    std::fs::create_dir(&path).unwrap();
    click(&mut app, "inactive");
    press(&mut app, Key::Tab);
    enter_days(&mut app, "12");
    std::fs::remove_dir(&path).unwrap();
    std::fs::rename(dir.join("saved"), &path).unwrap();
    click(&mut app, "dismiss-revocation");
    click(&mut app, "inactive");
    let days = app.find_by_role("textbox", "Days").unwrap().text;
    std::fs::remove_dir_all(dir).unwrap();
    assert_eq!(days.as_deref(), Some("12"));
}

#[test]
fn only_valid_choices_survive_relaunch_in_the_same_edition() {
    let t3 = T3::new();
    let vault = Arc::new(Vault::default());
    let dir = std::env::temp_dir().join(format!("box-inactive-{}", std::process::id()));
    std::fs::create_dir(&dir).unwrap();
    let launch = |edition: (&'static str, &'static str), token| {
        let prefs = Prefs::at(dir.join(edition.1).join("prefs.json"));
        let mut app = desktop_with_prefs(edition, &vault, prefs);
        app.set_wall_time(UNIX_EPOCH + Duration::from_millis(NOW as u64));
        if app.find("t3").is_some() {
            issue(t3.exchange(&mut app, edition.0), token);
        }
        let atlas = thread(
            "atlas",
            "almanac",
            "Print the atlas",
            "completed",
            NOW - 8 * DAY,
        );
        t3.check(&mut app, token, projects(), json!([atlas]));
        wait(&mut app, |app| {
            app.find_by_role("text", &format!("Checked {}", when(NOW)))
                .ok()
        });
        app
    };
    let mut dev = launch(DEV, "dev-grant");
    assert!(cards(&dev).is_empty());
    click(&mut dev, "inactive");
    press(&mut dev, Key::Tab);
    enter_days(&mut dev, "12");
    assert_eq!(cards(&dev).len(), 1);
    click(&mut dev, "inactive");
    press(&mut dev, Key::Tab);
    for invalid in ["", "0", "-1", "1.5", "1e3", "hide"] {
        enter_days(&mut dev, invalid);
        assert!(
            dev.find_by_role("text", "Enter a whole number of days starting at 1.")
                .is_ok(),
            "{invalid}"
        );
        assert_eq!(cards(&dev).len(), 1);
    }
    press(&mut dev, Key::Escape);
    assert_eq!(focused(&dev), "Inactive main threads");
    drop(dev);

    let mut installed = launch(BOX, "box-grant");
    assert!(cards(&installed).is_empty());
    installed.click_by_role("button", "Inactive main threads");
    installed.click_by_role("radio", "Always show");
    installed.click_by_role("button", "Done");
    assert_eq!(cards(&installed).len(), 1);
    drop(installed);

    let mut dev = launch(DEV, "dev-grant");
    assert_eq!(cards(&dev).len(), 1);
    click(&mut dev, "inactive");
    assert_eq!(
        dev.find_by_role("textbox", "Days").unwrap().text.as_deref(),
        Some("12")
    );
    drop(dev);
    let path = dir.join(DEV.1).join("prefs.json");
    let saved = std::fs::read_to_string(&path).unwrap();
    assert_eq!(
        rune_json::parse_owned(&saved).unwrap(),
        json!({"inactiveMainThreads":"12"})
    );
    Prefs::at(&path).set("inactiveMainThreads", "0").unwrap();
    let mut dev = launch(DEV, "dev-grant");
    assert!(cards(&dev).is_empty());
    click(&mut dev, "inactive");
    assert_eq!(
        dev.find_by_role("textbox", "Days").unwrap().text.as_deref(),
        Some("7")
    );
    let many = "18446744073709551616";
    press(&mut dev, Key::Tab);
    enter_days(&mut dev, many);
    assert_eq!(cards(&dev).len(), 1);
    click(&mut dev, "inactive");
    assert_eq!(
        dev.find_by_role("textbox", "Days").unwrap().text.as_deref(),
        Some(many)
    );
    assert_eq!(cards(&launch(BOX, "box-grant")).len(), 1);
    std::fs::remove_dir_all(dir).unwrap();
}
