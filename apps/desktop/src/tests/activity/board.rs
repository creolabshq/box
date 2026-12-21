use super::*;
use crate::activity::Screen;
use rune::LocalTime;
use std::time::UNIX_EPOCH;

mod machines;

const NOW: i64 = 1_797_847_320_000;
const MINUTE: i64 = 60_000;
const HOUR: i64 = 60 * MINUTE;
const DAY: i64 = 24 * HOUR;

fn iso(ms: i64) -> String {
    rune_time::CivilDateTime::from_system_time(UNIX_EPOCH + Duration::from_millis(ms as u64))
        .unwrap()
        .format_rfc3339()
        .unwrap()
}

fn when(ms: i64) -> String {
    let t = LocalTime::at(ms);
    format!(
        "{}-{:02}-{:02} {:02}:{:02}",
        t.year, t.month, t.day, t.hour, t.minute
    )
}

fn connect(t3: &T3, prefs: Prefs) -> App {
    connect_on(t3, &Arc::default(), prefs)
}

fn connect_on(t3: &T3, mac: &Arc<Mac>, prefs: Prefs) -> App {
    let mut app = desktop_on(mac, DEV, &Arc::default(), prefs);
    app.set_wall_time(UNIX_EPOCH + Duration::from_millis(NOW as u64));
    issue(t3.exchange(&mut app, DEV.0), "dev-grant");
    app
}

fn project(id: &str, title: &str) -> Value {
    json!({
        "id": id, "title": title, "workspaceRoot": format!("/Users/marker/{id}"),
        "faviconPath": "marker/favicon.png", "defaultModelSelection": null,
        "scripts": [{"id": "marker-script", "name": "marker", "command": "marker --token secret"}],
        "createdAt": iso(NOW - DAY), "updatedAt": iso(NOW - DAY), "deletedAt": null
    })
}

fn projects() -> Value {
    json!([
        project("field-guide", "Field Guide"),
        project("pocket-radio", "Pocket Radio"),
        project("almanac", "Almanac"),
    ])
}

fn thread(id: &str, project: &str, title: &str, status: &str, updated: i64) -> Value {
    json!({
        "threadId": id, "projectId": project, "title": title,
        "link": format!("[{title}](https://marker.example/{id}?prompt=marker)"),
        "createdBy": {"kind": "user"}, "creationSource": "user", "status": status,
        "latestRunId": "marker-run", "providerInstanceId": "marker", "model": "marker-model",
        "runtimeMode": "auto", "interactionMode": "default", "linkedPullRequest": null,
        "settled": false, "settledAt": null, "snoozed": false, "snoozedUntil": null,
        "blockedOnThreadWait": false, "waitingForInput": false,
        "pendingBackgroundTasks": [
            {"taskId": "marker-task", "kind": "command", "description": "marker: deploy with /Users/marker/key"}
        ],
        "parentThreadId": null, "relationshipToParent": null, "itemCount": 4,
        "createdAt": iso(updated - DAY), "updatedAt": iso(updated)
    })
}

fn with(mut row: Value, changes: Value) -> Value {
    for (key, value) in changes.into_object().unwrap() {
        row[key.as_str()] = value;
    }
    row
}

fn cards(app: &App) -> Vec<String> {
    app.elements()
        .into_iter()
        .filter(|e| {
            e.key
                .as_deref()
                .is_some_and(|key| key.starts_with("thread-"))
        })
        .map(|e| e.label.unwrap())
        .collect()
}

fn lanes(app: &App) -> Vec<(String, [f32; 4])> {
    app.elements()
        .into_iter()
        .filter(|e| {
            e.role == "group" && e.label.as_deref().is_some_and(|l| l.ends_with(" current"))
        })
        .map(|e| (e.label.unwrap(), e.rect))
        .collect()
}

fn focused(app: &App) -> String {
    app.elements()
        .into_iter()
        .find(|e| e.focused)
        .and_then(|e| e.label)
        .unwrap()
}

fn card(title: &str, status: &str, project: &str, updated: Option<i64>) -> String {
    let activity = updated.map_or("Unknown".into(), when);
    format!("{title}. {status}. {project}, This Mac. Last activity {activity}. Open in T3 Code")
}

#[test]
fn the_board_shows_each_main_thread_on_this_mac_once_in_status_order() {
    let t3 = T3::new();
    let dir = std::env::temp_dir().join(format!("box-board-{}", std::process::id()));
    std::fs::create_dir(&dir).unwrap();
    let path = dir.join("prefs.json");
    let mut app = connect(&t3, Prefs::at(&path));
    wait(&mut app, |app| app.find_by_role("text", "Loading").ok());
    assert!(cards(&app).is_empty());

    t3.links(&mut app, "dev-grant");
    let list = t3.call(&mut app, "dev-grant", "t3_project_list");
    assert_eq!(list.arguments, json!({"cursor":0, "limit":50}));
    list.reply(json!({"projects": [project("field-guide", "Field Guide")], "nextCursor": 1}));
    let list = t3.call(&mut app, "dev-grant", "t3_project_list");
    assert_eq!(list.arguments, json!({"cursor":1, "limit":50}));
    list.reply(json!({
        "projects": [project("pocket-radio", "Pocket Radio"), project("almanac", "Almanac"), project("field-guide", "Field Guide")],
        "nextCursor": null
    }));

    let legend = thread(
        "legend",
        "field-guide",
        "Draw the legend",
        "completed",
        NOW - HOUR,
    );
    let pages = [
        vec![
            with(
                thread(
                    "proof",
                    "almanac",
                    "Review the print proof",
                    "completed",
                    NOW - 2 * MINUTE,
                ),
                json!({"waitingForInput": true}),
            ),
            thread(
                "trail",
                "field-guide",
                "Index trail maps",
                "running",
                NOW - 5 * MINUTE,
            ),
            legend.clone(),
        ],
        vec![
            legend,
            with(
                thread(
                    "dial",
                    "pocket-radio",
                    "Tune the dial",
                    "running",
                    NOW - 10 * MINUTE,
                ),
                json!({"blockedOnThreadWait": true}),
            ),
            thread(
                "hold",
                "pocket-radio",
                "Hold the frequency",
                "waiting",
                NOW - HOUR,
            ),
            thread(
                "atlas",
                "almanac",
                "Print the atlas",
                "completed",
                NOW - HOUR,
            ),
            with(
                thread("glossary", "almanac", "Sort the glossary", "failed", NOW),
                json!({"updatedAt": "yesterday"}),
            ),
            with(
                thread(
                    "presets",
                    "pocket-radio",
                    "Label the presets",
                    "idle",
                    NOW - 2 * HOUR,
                ),
                json!({"status": null, "waitingForInput": null, "blockedOnThreadWait": null}),
            ),
            thread(
                "spelling",
                "missing",
                "Check the spelling",
                "idle",
                NOW - 3 * HOUR,
            ),
        ],
        vec![
            thread(
                "old",
                "almanac",
                "Bind the old edition",
                "completed",
                NOW - 8 * DAY,
            ),
            with(
                thread(
                    "settled",
                    "almanac",
                    "Archive the proofs",
                    "completed",
                    NOW - HOUR,
                ),
                json!({"settled": true, "settledAt": iso(NOW - HOUR)}),
            ),
            with(
                thread(
                    "nap",
                    "almanac",
                    "Approve the cover",
                    "completed",
                    NOW - HOUR,
                ),
                json!({"waitingForInput": true, "snoozed": true, "snoozedUntil": iso(NOW + HOUR)}),
            ),
            with(
                thread("helper", "field-guide", "marker subagent", "failed", NOW),
                json!({"waitingForInput": true, "parentThreadId": "trail", "relationshipToParent": "subagent"}),
            ),
            with(
                thread(
                    "remote",
                    "field-guide",
                    "marker remote subagent",
                    "running",
                    NOW,
                ),
                json!({"waitingForInput": true, "delegatedFrom": {"environmentId": "marker-env", "threadId": "marker", "title": "marker"}}),
            ),
            with(
                thread(
                    "provider",
                    "field-guide",
                    "marker provider subagent",
                    "running",
                    NOW,
                ),
                json!({"readOnly": true, "relationshipToParent": "subagent"}),
            ),
            with(
                thread("", "field-guide", "marker without id", "running", NOW),
                json!({"threadId": null}),
            ),
        ],
    ];
    for (page, (threads, (cursor, next))) in pages
        .into_iter()
        .zip([(0, json!(2)), (2, json!(9)), (9, json!(null))])
        .enumerate()
    {
        let list = t3.call(&mut app, "dev-grant", "t3_thread_list");
        assert_eq!(
            list.arguments,
            json!({"allProjects":true, "includeSubagents":false, "cursor":cursor, "limit":50}),
            "page {page}"
        );
        list.reply(json!({
            "projectId": null, "currentThreadId": null, "threads": threads, "nextCursor": next, "total": 16
        }));
        if page < 2 {
            app.frame(0.);
            assert!(cards(&app).is_empty(), "page {page}");
        }
    }
    wait(&mut app, |app| {
        app.find_by_role("text", &format!("Checked {}", when(NOW)))
            .ok()
    });
    assert!(app.find_by_role("text", "This Mac").is_ok());
    assert_eq!(
        lanes(&app)
            .into_iter()
            .map(|(label, _)| label)
            .collect::<Vec<_>>(),
        [
            "Awaiting response, 1 current",
            "In progress, 1 current",
            "Waiting, 2 current",
            "Failed, 1 current",
            "Completed, 2 current",
            "Idle, 1 current",
            "Unknown, 1 current",
        ]
    );
    assert_eq!(
        cards(&app),
        [
            card(
                "Review the print proof",
                "Awaiting response",
                "Almanac",
                Some(NOW - 2 * MINUTE)
            ),
            card(
                "Index trail maps",
                "In progress",
                "Field Guide",
                Some(NOW - 5 * MINUTE)
            ),
            format!(
                "Tune the dial. Waiting. Waiting for another agent. Pocket Radio, This Mac. Last activity {}. Open in T3 Code",
                when(NOW - 10 * MINUTE)
            ),
            format!(
                "Hold the frequency. Waiting. Reason unknown. Pocket Radio, This Mac. Last activity {}. Open in T3 Code",
                when(NOW - HOUR)
            ),
            card("Sort the glossary", "Failed", "Almanac", None),
            card("Print the atlas", "Completed", "Almanac", Some(NOW - HOUR)),
            card(
                "Draw the legend",
                "Completed",
                "Field Guide",
                Some(NOW - HOUR)
            ),
            card(
                "Check the spelling",
                "Idle",
                "Unknown project",
                Some(NOW - 3 * HOUR)
            ),
            card(
                "Label the presets",
                "Unknown",
                "Pocket Radio",
                Some(NOW - 2 * HOUR)
            ),
        ]
    );
    for text in [
        "Tune the dial",
        "Waiting for another agent",
        "Reason unknown",
        "Unknown project",
    ] {
        assert!(
            app.find_by_role("text", text).is_err(),
            "{text} is spoken twice"
        );
    }
    let Screen::Connected(connection) = &app.state.activity.screen else {
        panic!("Not connected");
    };
    let kept = format!(
        "{:?}",
        connection
            .machines()
            .flat_map(|m| m.threads(NOW))
            .collect::<Vec<_>>()
    );
    for secret in ["marker", "Users", "dev-grant"] {
        assert!(!kept.contains(secret), "{kept}");
    }
    for element in app.elements() {
        let shown = format!("{:?} {:?}", element.label, element.text);
        assert!(
            !shown.contains("marker") && !shown.contains("dev-grant"),
            "{shown}"
        );
    }
    assert!(app.take_url_requests().is_empty());
    drop(app);
    let prefs = std::fs::read_to_string(&path).unwrap_or_default();
    assert!(!prefs.contains("marker") && !prefs.contains("dev-grant"));
    assert!(t3.listener.accept().is_err());
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn failed_checks_never_show_partial_or_outdated_activity_as_current() {
    let t3 = T3::new();
    let mut app = connect(&t3, Prefs::memory());
    let request = || {
        json!([with(
            thread(
                "proof",
                "almanac",
                "Review the print proof",
                "completed",
                NOW - 2 * MINUTE
            ),
            json!({"waitingForInput": true}),
        )])
    };
    t3.links(&mut app, "dev-grant");
    t3.call(&mut app, "dev-grant", "t3_project_list")
        .reply(json!({"projects": projects(), "nextCursor": null}));
    t3.call(&mut app, "dev-grant", "t3_thread_list").reply(json!({
        "projectId": null, "currentThreadId": null, "threads": request(), "nextCursor": 1, "total": 2
    }));
    t3.call(&mut app, "dev-grant", "t3_thread_list")
        .request
        .respond(500, "", json!({}));
    wait(&mut app, |app| app.find_by_role("text", "Incomplete").ok());
    assert!(cards(&app).is_empty());
    assert!(app.find_by_role("text", "No matching activity").is_err());

    app.frame(30.);
    t3.call(&mut app, "dev-grant", "t3_environment_links")
        .request
        .respond(503, "", json!({}));
    wait(&mut app, |app| app.find_by_role("text", "Unavailable").ok());
    assert!(app.find_by_role("text", "No matching activity").is_err());

    click(&mut app, "refresh");
    t3.check(&mut app, "dev-grant", projects(), json!([]));
    wait(&mut app, |app| {
        app.find_by_role("text", "No matching activity").ok()
    });
    assert!(
        app.find_by_role("text", &format!("Checked {}", when(NOW + 30_000)))
            .is_ok()
    );

    app.frame(30.);
    t3.check(&mut app, "dev-grant", projects(), request());
    let current = card(
        "Review the print proof",
        "Awaiting response",
        "Almanac",
        Some(NOW - 2 * MINUTE),
    );
    wait(&mut app, |app| {
        (cards(app) == [current.as_str()]).then_some(())
    });
    assert_eq!(lanes(&app)[0].0, "Awaiting response, 1 current");
    assert!(app.find_by_role("text", "Last known").is_err());

    app.frame(30.);
    t3.call(&mut app, "dev-grant", "t3_environment_links")
        .request
        .respond(503, "", json!({}));
    let stale = format!("Last known {}. {current}", when(NOW + 60_000));
    wait(&mut app, |app| {
        (cards(app) == [stale.as_str()]).then_some(())
    });
    assert_eq!(lanes(&app)[0].0, "Awaiting response, 0 current");
    assert!(app.find_by_role("text", "Last known").is_ok());
    assert!(
        app.find_by_role("text", &format!("Last known {}", when(NOW + 60_000)))
            .is_ok()
    );

    click(&mut app, "refresh");
    t3.check(&mut app, "dev-grant", projects(), request());
    wait(&mut app, |app| {
        (cards(app) == [current.as_str()]).then_some(())
    });
    app.frame(30.);
    let held = t3.call(&mut app, "dev-grant", "t3_environment_links");
    click(&mut app, "refresh");
    thread::sleep(Duration::from_millis(50));
    assert!(t3.listener.accept().is_err());
    app.frame(29.);
    assert_eq!(cards(&app), [current.as_str()]);
    app.frame(1.);
    assert_eq!(
        cards(&app),
        [format!("Last known {}. {current}", when(NOW + 90_000))]
    );
    held.reply(json!({"environmentId": MAC, "links": [], "notListed": ""}));
    t3.call(&mut app, "dev-grant", "t3_project_list")
        .reply(json!({"projects": projects(), "nextCursor": null}));
    t3.call(&mut app, "dev-grant", "t3_thread_list").reply(json!({
        "projectId": null, "currentThreadId": null, "threads": request(), "nextCursor": null, "total": 1
    }));
    wait(&mut app, |app| {
        (cards(app) == [current.as_str()]).then_some(())
    });
    assert!(t3.listener.accept().is_err());
}

#[test]
fn losing_access_clears_the_board_and_ignores_a_late_reply() {
    let t3 = T3::new();
    let mut app = connect(&t3, Prefs::memory());
    let request = json!([with(
        thread(
            "proof",
            "almanac",
            "Review the print proof",
            "completed",
            NOW - 2 * MINUTE
        ),
        json!({"waitingForInput": true}),
    )]);
    t3.check(&mut app, "dev-grant", projects(), request.clone());
    wait(&mut app, |app| (cards(app).len() == 1).then_some(()));
    click(&mut app, "refresh");
    t3.call(&mut app, "dev-grant", "t3_environment_links")
        .request
        .respond(
            401,
            "WWW-Authenticate: Bearer error=\"invalid_token\"\r\n",
            json!({}),
        );
    wait(&mut app, |app| app.find("paste-mcp"));
    assert!(cards(&app).is_empty());
    assert!(app.find("refresh").is_none());
    assert!(!matches!(app.state.activity.screen, Screen::Connected(_)));

    let mut app = connect(&t3, Prefs::memory());
    t3.check(&mut app, "dev-grant", projects(), request);
    wait(&mut app, |app| (cards(app).len() == 1).then_some(()));
    app.frame(30.);
    let late = t3.call(&mut app, "dev-grant", "t3_environment_links");
    click(&mut app, "manage");
    assert!(app.find("refresh").is_none());
    click(&mut app, "disconnect");
    t3.request(&mut app, "post /revoke")
        .respond(200, "", json!({}));
    wait(&mut app, |app| app.find("t3"));
    late.reply(json!({"environmentId": MAC, "links": [], "notListed": ""}));
    app.frame(0.);
    assert!(cards(&app).is_empty());
    assert!(matches!(app.state.activity.screen, Screen::Picker));
    assert!(t3.listener.accept().is_err());
}

#[test]
fn a_main_thread_follows_its_own_status_and_leaves_at_exactly_seven_days() {
    let t3 = T3::new();
    let mut app = connect(&t3, Prefs::memory());
    let helper = with(
        thread("helper", "field-guide", "Measure the trails", "failed", NOW),
        json!({"waitingForInput": true, "parentThreadId": "trail", "relationshipToParent": "subagent"}),
    );
    let trail = |status: &str, updated: i64, changes: Value| {
        json!([
            with(
                thread("trail", "field-guide", "Index trail maps", status, updated),
                changes
            ),
            helper.clone()
        ])
    };
    for (step, (threads, expected)) in [
        (trail("running", NOW - 4 * MINUTE, json!({})), "In progress"),
        (
            trail(
                "running",
                NOW - 3 * MINUTE,
                json!({"blockedOnThreadWait": true}),
            ),
            "Waiting. Waiting for another agent",
        ),
        (
            trail(
                "completed",
                NOW - 2 * MINUTE,
                json!({"waitingForInput": true}),
            ),
            "Awaiting response",
        ),
        (trail("completed", NOW - MINUTE, json!({})), "Completed"),
        (trail("running", NOW, json!({})), "In progress"),
    ]
    .into_iter()
    .enumerate()
    {
        if step > 0 {
            click(&mut app, "refresh");
        }
        t3.check(&mut app, "dev-grant", projects(), threads);
        let updated = NOW - 4 * MINUTE + step as i64 * MINUTE;
        let label = format!(
            "Index trail maps. {expected}. Field Guide, This Mac. Last activity {}. Open in T3 Code",
            when(updated)
        );
        wait(&mut app, |app| {
            (cards(app) == [label.as_str()]).then_some(())
        });
    }

    click(&mut app, "refresh");
    let legend = thread(
        "legend",
        "field-guide",
        "Draw the legend",
        "completed",
        NOW - 7 * DAY + 1000,
    );
    t3.check(&mut app, "dev-grant", projects(), json!([legend]));
    let legend = card(
        "Draw the legend",
        "Completed",
        "Field Guide",
        Some(NOW - 7 * DAY + 1000),
    );
    wait(&mut app, |app| {
        (cards(app) == [legend.as_str()]).then_some(())
    });
    app.frame(0.999);
    assert_eq!(cards(&app).len(), 1);
    app.frame(0.001);
    assert!(cards(&app).is_empty());
    assert!(app.find_by_role("text", "No matching activity").is_ok());
    assert!(app.take_url_requests().is_empty());
}

#[test]
fn every_card_is_reachable_by_keyboard_in_both_appearances_and_widths() {
    let t3 = T3::new();
    let mac = Arc::new(Mac::default());
    let mut app = connect_on(&t3, &mac, Prefs::memory());
    t3.check(
        &mut app,
        "dev-grant",
        projects(),
        json!([
            with(
                thread(
                    "proof",
                    "almanac",
                    "Review the print proof",
                    "completed",
                    NOW - 2 * MINUTE
                ),
                json!({"waitingForInput": true}),
            ),
            thread(
                "trail",
                "field-guide",
                "Index trail maps",
                "running",
                NOW - 5 * MINUTE
            ),
            with(
                thread(
                    "dial",
                    "pocket-radio",
                    "Tune the dial",
                    "running",
                    NOW - 10 * MINUTE
                ),
                json!({"blockedOnThreadWait": true}),
            ),
            thread(
                "hold",
                "pocket-radio",
                "Hold the frequency",
                "waiting",
                NOW - HOUR
            ),
        ]),
    );
    wait(&mut app, |app| (cards(app).len() == 4).then_some(()));
    let order = cards(&app);
    let side_by_side = lanes(&app);
    assert!(side_by_side.windows(2).all(|pair| {
        let ([x1, y1, ..], [x2, y2, ..]) = (pair[0].1, pair[1].1);
        x2 > x1 && y1 == y2
    }));

    app.focus_by_role("button", "Manage connection");
    app.frame(0.);
    press(&mut app, Key::Tab);
    for dark in [false, true] {
        app.set_system_dark(dark);
        app.frame(0.);
        for (index, label) in order.iter().enumerate() {
            if index > 0 {
                press(&mut app, Key::Down);
            }
            let card = app.elements().into_iter().find(|e| e.focused).unwrap();
            assert_eq!(card.label.as_ref(), Some(label));
            assert!(card.focus_visible);
        }
        press(&mut app, Key::Down);
        assert_eq!(focused(&app), order[3]);
        press(&mut app, Key::Left);
        assert_eq!(focused(&app), order[1]);
        press(&mut app, Key::Right);
        assert_eq!(focused(&app), order[2]);
        press(&mut app, Key::Enter);
        press(&mut app, Key::Left);
        press(&mut app, Key::Left);
        assert_eq!(focused(&app), order[0]);
        press(&mut app, Key::Left);
        assert_eq!(focused(&app), order[0]);
    }

    app.set_viewport((460., 400.), 1.);
    app.frame(0.);
    app.settle_all();
    let stacked = lanes(&app);
    assert!(stacked.windows(2).all(|pair| {
        let ([x1, y1, ..], [x2, y2, ..]) = (pair[0].1, pair[1].1);
        x1 == x2 && y2 > y1
    }));
    let manage = app.find("manage").unwrap();
    for label in &order[1..] {
        press(&mut app, Key::Down);
        assert_eq!(&focused(&app), label);
    }
    app.settle_all();
    assert_eq!(app.find("manage"), Some(manage));
    for label in order[..3].iter().rev() {
        press(&mut app, Key::Up);
        assert_eq!(&focused(&app), label);
    }
    let dial = format!("t3code://threads/{MAC}/dial");
    let launched = wait(&mut app, |_| {
        let launched = mac.launched();
        (launched.len() == 2).then_some(launched)
    });
    assert_eq!(launched, [dial.clone(), dial]);
    assert!(app.take_url_requests().is_empty());
    assert!(t3.listener.accept().is_err());
}

mod open;
