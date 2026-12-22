use super::*;

mod offline;
use offline::Installation;

const CEDAR: &str = "cedar";
const TOKEN: &str = "dev-grant";

fn cedar(status: &str, expires: i64) -> Value {
    json!({
        "environmentId": CEDAR, "label": "Cedar", "status": status,
        "expiresAt": iso(expires), "access": "read-only", "lastError": null
    })
}

fn discover(t3: &T3, app: &mut App, link: Value) {
    let call = t3.call(app, TOKEN, "t3_environment_links");
    assert_eq!(call.arguments, json!({}));
    call.reply(json!({"environmentId": MAC, "links": [link]}));
}

pub(super) fn both(t3: &T3, app: &mut App) -> (Call, Call) {
    discover(t3, app, cedar("reachable", NOW + DAY));
    project_lists(t3, app)
}

fn project_lists(t3: &T3, app: &mut App) -> (Call, Call) {
    let a = t3.call(app, TOKEN, "t3_project_list");
    let b = t3.call(app, TOKEN, "t3_project_list");
    let (mac, remote) = if a.arguments.get("environmentId").is_none() {
        (a, b)
    } else {
        (b, a)
    };
    assert_eq!(mac.arguments, json!({"cursor":0, "limit":50}));
    assert_eq!(
        remote.arguments,
        json!({"cursor":0, "limit":50, "environmentId":CEDAR})
    );
    (mac, remote)
}

fn threads(t3: &T3, app: &mut App, list: Call) -> Call {
    let remote = list.arguments.get("environmentId").is_some();
    let title = if remote { "Almanac" } else { "Field Guide" };
    list.reply(json!({"projects": [project("shared", title)], "nextCursor":null}));
    let call = t3.call(app, TOKEN, "t3_thread_list");
    let mut expected =
        json!({"allProjects":true, "includeSubagents":false, "cursor":0, "limit":50});
    if remote {
        expected["environmentId"] = CEDAR.into();
    }
    assert_eq!(call.arguments, expected);
    call
}

pub(super) fn complete(t3: &T3, app: &mut App, list: Call, rows: Value) {
    threads(t3, app, list).reply(json!({"threads":rows, "nextCursor":null}));
}

fn finish_interrupted_read(app: &mut App, call: Call, rows: Value) {
    call.reply(json!({"threads":rows, "nextCursor":null}));
    wait(app, |app| {
        (!app.state.activity.workers.contains(CEDAR)).then_some(())
    });
}

fn trail(status: &str) -> Value {
    thread("trail", "shared", "Index trail maps", status, NOW - HOUR)
}

fn proof(pending: bool) -> Value {
    with(
        thread(
            "proof",
            "shared",
            "Review the print proof",
            "completed",
            NOW - MINUTE,
        ),
        json!({"waitingForInput": pending}),
    )
}

#[test]
fn both_machines_publish_independently_and_focus_follows_the_right_copy() {
    let t3 = T3::new();
    let mut app = connect(&t3, Prefs::memory());
    app.set_viewport((1200., 640.), 1.);
    let (mac, remote) = both(&t3, &mut app);
    complete(&t3, &mut app, mac, json!([trail("running")]));
    let local = card(
        "Index trail maps",
        "In progress",
        "Field Guide",
        Some(NOW - HOUR),
    );
    wait(&mut app, |app| {
        (cards(app) == [local.as_str()]).then_some(())
    });
    assert!(app.find_by_role("text", "Cedar").is_ok());
    assert!(app.find_by_role("text", "Loading").is_ok());

    let helper = with(
        trail("failed"),
        json!({
            "threadId":"helper", "title":"marker", "waitingForInput":true,
            "delegatedFrom":{"environmentId":MAC, "threadId":"trail", "title":"marker"}
        }),
    );
    complete(&t3, &mut app, remote, json!([trail("completed"), helper]));
    let copy = format!(
        "Index trail maps. Completed. Almanac, Cedar. Last activity {}. Open in T3 Code",
        when(NOW - HOUR)
    );
    wait(&mut app, |app| {
        (cards(app) == [local.as_str(), copy.as_str()]).then_some(())
    });
    app.focus_by_role("button", "Manage connection");
    app.frame(0.);
    press(&mut app, Key::Tab);
    assert_eq!(focused(&app), local);
    let columns = lanes(&app);
    assert_eq!(columns[0].1[1], columns[3].1[1]);
    assert_eq!(columns[1].0, "Snoozed, 0 current");
    assert_eq!(columns[2].0, "Settled, 0 current");
    press(&mut app, Key::Right);
    assert_eq!(focused(&app), copy);

    app.frame(30.);
    let (mac, remote) = both(&t3, &mut app);
    complete(&t3, &mut app, remote, json!([trail("running")]));
    let moved = copy.replace("Completed", "In progress");
    wait(&mut app, |app| {
        (cards(app) == [moved.as_str(), local.as_str()]).then_some(())
    });
    assert_eq!(focused(&app), moved);
    complete(&t3, &mut app, mac, json!([trail("running"), proof(false)]));
    wait(&mut app, |app| (cards(app).len() == 3).then_some(()));
    app.frame(30.);
    discover(&t3, &mut app, cedar("unreachable", NOW + DAY));
    let last = format!("Last known {}. {moved}", when(NOW + 30_000));
    wait(&mut app, |app| {
        (cards(app).get(1) == Some(&last)).then_some(())
    });
    assert_eq!(focused(&app), last);
    assert_eq!(lanes(&app)[0].0, "Working, 1 current");
    let mac = t3.call(&mut app, TOKEN, "t3_project_list");
    complete(&t3, &mut app, mac, json!([trail("running"), proof(false)]));
    wait(&mut app, |app| {
        app.find_by_role("text", &format!("Checked {}", when(NOW + MINUTE)))
            .ok()
    });
    app.frame(30.);
    t3.links(&mut app, TOKEN);
    let mac = t3.call(&mut app, TOKEN, "t3_project_list");
    assert_eq!(cards(&app).len(), 2);
    assert_eq!(focused(&app), cards(&app)[1]);
    complete(&t3, &mut app, mac, json!([trail("running")]));
    wait(&mut app, |app| (cards(app).len() == 1).then_some(()));
    assert_eq!(focused(&app), local);
    assert!(app.take_announcements().is_empty());
}

#[test]
fn an_interrupted_page_keeps_the_check_time_and_only_complete_replies_restore_counts() {
    let t3 = T3::new();
    let install = Installation::new("interrupted");
    let mut app = install.connect(&t3);
    let (mac, remote) = both(&t3, &mut app);
    let local = with(trail("running"), json!({"waitingForInput":true}));
    complete(&t3, &mut app, mac, json!([&local]));
    complete(&t3, &mut app, remote, json!([proof(true)]));
    let current = format!(
        "Review the print proof. Awaiting response. Almanac, Cedar. Last activity {}. Open in T3 Code",
        when(NOW - MINUTE)
    );
    wait(&mut app, |app| (cards(app).len() == 2).then_some(()));
    assert_eq!(cards(&app)[0], current);
    assert_eq!(lanes(&app)[0].0, "Awaiting response, 2 current");

    app.frame(30.);
    let (mac, remote) = both(&t3, &mut app);
    complete(&t3, &mut app, mac, json!([&local]));
    threads(&t3, &mut app, remote).reply(json!({"threads":[proof(false)], "nextCursor":7}));
    let later = t3.call(&mut app, TOKEN, "t3_thread_list");
    assert_eq!(
        later.arguments,
        json!({"allProjects":true,"includeSubagents":false,"cursor":7,"limit":50,"environmentId":CEDAR})
    );
    assert_eq!(cards(&app)[0], current);
    later.request.respond(500, "", json!({}));
    let last = format!("Last known {}. {current}", when(NOW));
    wait(&mut app, |app| {
        (cards(app).last() == Some(&last)).then_some(())
    });
    assert_eq!(lanes(&app)[0].0, "Awaiting response, 1 current");
    assert!(app.find_by_role("text", "Last known").is_ok());
    assert!(
        app.find_by_role("text", &format!("Last known {}", when(NOW)))
            .is_ok()
    );

    let mut previous = current.clone();
    let mut checked_at = NOW;
    for (result, expected, count) in [
        (json!([proof(true)]), Some(current.clone()), 2),
        (
            json!([proof(false)]),
            Some(current.replace("Awaiting response", "Completed")),
            1,
        ),
        (json!([]), None, 1),
    ] {
        drop(app);
        app = install.launch(DEV, checked_at + MINUTE);
        let last = format!("Last known {}. {previous}", when(checked_at));
        assert!(cards(&app).contains(&last));
        assert_eq!(lanes(&app)[0].0, "Awaiting response, 0 current");
        let (mac, remote) = both(&t3, &mut app);
        complete(&t3, &mut app, mac, json!([&local]));
        complete(&t3, &mut app, remote, result);
        wait(&mut app, |app| {
            let current = cards(app);
            (!current.iter().any(|s| s.starts_with("Last known"))).then_some(())
        });
        let actual = cards(&app).into_iter().find(|c| c.contains("Cedar"));
        assert_eq!(actual, expected);
        assert_eq!(
            lanes(&app)[0].0,
            format!("Awaiting response, {count} current")
        );
        assert!(app.find_by_role("text", "Last known").is_err());
        if let Some(current) = expected {
            previous = current;
        }
        checked_at += MINUTE;
    }
    assert!(app.find_by_role("text", "Cedar").is_ok());
    assert!(!install.disk(DEV).contains("Review the print proof"));
    drop(app);
    let mut app = install.launch(DEV, checked_at + MINUTE);
    for view in ["kanban", "list"] {
        click(&mut app, view);
        assert_eq!(cards(&app).len(), 1);
        assert!(app.find_by_role("text", "Cedar").is_ok());
        let last = format!("Last known {}", when(checked_at));
        assert_eq!(
            app.elements()
                .iter()
                .filter(|e| e.accessible_name.as_deref() == Some(&last))
                .count(),
            2
        );
    }
}

fn initial_check(t3: &T3) -> App {
    checked(t3, connect(t3, Prefs::memory()))
}

fn checked(t3: &T3, mut app: App) -> App {
    let (mac, remote) = both(t3, &mut app);
    complete(t3, &mut app, mac, json!([trail("running")]));
    complete(t3, &mut app, remote, json!([proof(true)]));
    wait(&mut app, |app| (cards(app).len() == 2).then_some(()));
    app
}

#[test]
fn a_slow_machine_ages_during_its_read_without_delaying_manual_or_background_checks() {
    let t3 = T3::new();
    let mut app = initial_check(&t3);
    let request = cards(&app)[0].clone();
    app.frame(30.);
    let (mac, remote) = both(&t3, &mut app);
    complete(&t3, &mut app, mac, json!([trail("waiting")]));
    let slow = threads(&t3, &mut app, remote);
    wait(&mut app, |app| {
        app.find_by_role("group", "Waiting, 1 current").ok()
    });
    app.frame(5.);
    click(&mut app, "refresh");
    discover(&t3, &mut app, cedar("reachable", NOW + DAY));
    let mac = t3.call(&mut app, TOKEN, "t3_project_list");
    assert!(mac.arguments.get("environmentId").is_none());
    complete(&t3, &mut app, mac, json!([trail("running")]));
    wait(&mut app, |app| {
        app.find_by_role("group", "Working, 1 current").ok()
    });
    click(&mut app, "home");
    click(&mut app, "activity");
    press(&mut app, Key::Tab);
    assert_eq!(focused(&app), "Refresh");
    app.frame(24.5);
    assert_eq!(cards(&app)[0], request);
    assert_eq!(app.next_wake(), Some(Duration::from_millis(500)));
    app.frame(0.5);
    assert_eq!(lanes(&app)[0].0, "Awaiting response, 0 current");
    assert_eq!(lanes(&app)[1].0, "Working, 1 current");
    let last = format!("Last known {}. {request}", when(NOW));
    assert_eq!(cards(&app)[0], last);
    assert_eq!(focused(&app), "Refresh");

    discover(&t3, &mut app, cedar("reachable", NOW + DAY));
    let mac = t3.call(&mut app, TOKEN, "t3_project_list");
    assert!(mac.arguments.get("environmentId").is_none());
    complete(&t3, &mut app, mac, json!([]));
    wait(&mut app, |app| (cards(app).len() == 1).then_some(()));
    app.frame(29.);
    app.window_focus(false);
    assert!(matches!(app.request_close(), rune::CloseResponse::Close));
    app.poll_hidden();
    assert_eq!(app.next_wake(), Some(Duration::from_secs(1)));
    finish_interrupted_read(&mut app, slow, json!([proof(false)]));
    app.frame_after_gap(1.);
    let (mac, remote) = both(&t3, &mut app);
    assert!(app.state.page == Page::Home);
    complete(&t3, &mut app, mac, json!([trail("completed")]));
    click(&mut app, "activity");
    wait(&mut app, |app| {
        app.find_by_role("group", "Completed, 1 current").ok()
    });
    assert_eq!(cards(&app)[0], last);
    complete(&t3, &mut app, remote, json!([]));
    wait(&mut app, |app| (cards(app).len() == 1).then_some(()));
    assert!(cards(&app)[0].contains("This Mac"));
    assert!(t3.listener.accept().is_err());
}

#[test]
fn lost_discovery_keeps_both_results_but_link_expiry_or_removal_forgets_cedar() {
    for removed in [false, true] {
        let t3 = T3::new();
        let install = Installation::new("link-loss");
        let mut app = checked(&t3, install.connect(&t3));
        let grant = install.credential();
        click(&mut app, "kanban");
        press(&mut app, Key::Down);
        assert!(focused(&app).contains("Cedar"));
        click(&mut app, "refresh");
        t3.call(&mut app, TOKEN, "t3_environment_links")
            .reply(json!({"links":[]}));
        wait(&mut app, |app| {
            cards(app)
                .iter()
                .all(|s| s.starts_with("Last known"))
                .then_some(())
        });
        assert_eq!(cards(&app).len(), 2);
        assert!(install.disk(DEV).contains("Review the print proof"));
        click(&mut app, "refresh");
        discover(&t3, &mut app, cedar("reachable", NOW + 5000));
        let (mac, remote) = project_lists(&t3, &mut app);
        complete(&t3, &mut app, mac, json!([trail("running")]));
        let late = threads(&t3, &mut app, remote);
        wait(&mut app, |app| {
            app.find_by_role("group", "Working, 1 current").ok()
        });
        if removed {
            click(&mut app, "refresh");
            t3.links(&mut app, TOKEN);
        } else {
            app.frame(4.999);
            assert_eq!(cards(&app).len(), 2);
            app.frame(0.001);
            assert!(app.find_by_role("text", "Link expired").is_ok());
            click(&mut app, "refresh");
            discover(&t3, &mut app, cedar("expired", NOW + DAY));
        }
        let mac = t3.call(&mut app, TOKEN, "t3_project_list");
        assert!(mac.arguments.get("environmentId").is_none());
        let Screen::Connected(connection) = &app.state.activity.screen else {
            panic!()
        };
        assert!(connection.remembered.is_none());
        assert!(!install.disk(DEV).contains("Cedar"));
        finish_interrupted_read(&mut app, late, json!([proof(true)]));
        complete(&t3, &mut app, mac, json!([trail("waiting")]));
        wait(&mut app, |app| {
            app.find_by_role("group", "Waiting, 1 current").ok()
        });
        assert_eq!(app.find_by_role("text", "Cedar").is_ok(), !removed);
        assert_eq!(app.find_by_role("text", "Link expired").is_ok(), !removed);
        assert_eq!(cards(&app).len(), 1);
        assert!(cards(&app)[0].contains("This Mac"));
        assert!(t3.listener.accept().is_err());
        assert_eq!(install.credential(), grant);
        assert!(!install.disk(DEV).contains("Review the print proof"));
        drop(app);
        let app = install.launch(DEV, NOW + MINUTE);
        assert_eq!(cards(&app).len(), 1);
        assert!(cards(&app)[0].contains("This Mac"));
    }
}

#[test]
fn incomplete_link_lists_keep_this_mac_checking_and_retain_cedar_until_expiry() {
    let t3 = T3::new();
    let mut app = connect(&t3, Prefs::memory());
    t3.call(&mut app, TOKEN, "t3_environment_links")
        .reply(json!({"environmentId":MAC}));
    let mac = t3.call(&mut app, TOKEN, "t3_project_list");
    assert!(mac.arguments.get("environmentId").is_none());
    complete(&t3, &mut app, mac, json!([]));
    wait(&mut app, |app| {
        app.find_by_role("text", &format!("Checked {}", when(NOW)))
            .ok()
    });
    assert!(
        app.find_by_role("text", "Linked machines unavailable")
            .is_ok()
    );
    assert!(app.find_by_role("text", "No matching activity").is_err());

    click(&mut app, "refresh");
    let (mac, remote) = both(&t3, &mut app);
    complete(&t3, &mut app, mac, json!([trail("running")]));
    complete(&t3, &mut app, remote, json!([proof(true)]));
    wait(&mut app, |app| (cards(app).len() == 2).then_some(()));
    assert!(
        app.find_by_role("text", "Linked machines unavailable")
            .is_err()
    );
    let last = format!("Last known {}. {}", when(NOW), cards(&app)[0]);
    app.frame(30.);
    t3.call(&mut app, TOKEN, "t3_environment_links")
        .reply(json!({
            "environmentId": MAC,
            "links": [cedar("expired", NOW + DAY), cedar("reachable", NOW + DAY)]
        }));
    let mac = t3.call(&mut app, TOKEN, "t3_project_list");
    assert!(mac.arguments.get("environmentId").is_none());
    complete(&t3, &mut app, mac, json!([trail("completed")]));
    wait(&mut app, |app| {
        app.find_by_role("group", "Completed, 1 current").ok()
    });
    assert_eq!(cards(&app)[0], last);
    assert_eq!(lanes(&app)[0].0, "Awaiting response, 0 current");

    click(&mut app, "refresh");
    t3.call(&mut app, TOKEN, "t3_environment_links")
        .reply(json!({
            "environmentId": MAC,
            "links": [
                {"environmentId": "fern"},
                cedar("expired", NOW + DAY),
                cedar("expired", NOW + DAY)
            ]
        }));
    let mac = t3.call(&mut app, TOKEN, "t3_project_list");
    assert!(mac.arguments.get("environmentId").is_none());
    assert!(
        app.find_by_role("text", "Linked machines unavailable")
            .is_ok()
    );
    assert!(app.find_by_role("text", "Link expired").is_ok());
    assert_eq!(cards(&app).len(), 1);
    assert!(cards(&app)[0].contains("This Mac"));
    complete(&t3, &mut app, mac, json!([]));
}

#[test]
fn a_reconnected_machine_waits_for_its_interrupted_request_to_finish() {
    let t3 = T3::new();
    let mut app = initial_check(&t3);
    click(&mut app, "refresh");
    let (mac, remote) = both(&t3, &mut app);
    complete(&t3, &mut app, mac, json!([]));
    let held = threads(&t3, &mut app, remote);
    wait(&mut app, |app| (cards(app).len() == 1).then_some(()));

    for (status, result) in [("unreachable", "waiting"), ("reachable", "running")] {
        click(&mut app, "refresh");
        discover(&t3, &mut app, cedar(status, NOW + DAY));
        let mac = t3.call(&mut app, TOKEN, "t3_project_list");
        assert!(mac.arguments.get("environmentId").is_none());
        complete(&t3, &mut app, mac, json!([trail(result)]));
        wait(&mut app, |app| {
            (cards(app).len() == 2 && cards(app)[0].starts_with("Last known")).then_some(())
        });
    }
    wait(&mut app, |app| {
        app.find_by_role("group", "Working, 1 current").ok()
    });
    assert!(t3.listener.accept().is_err());
    held.reply(json!({"threads":[], "nextCursor":null}));
    let remote = t3.call(&mut app, TOKEN, "t3_project_list");
    assert_eq!(
        remote.arguments,
        json!({"cursor":0, "limit":50, "environmentId":CEDAR})
    );
    assert!(cards(&app)[0].starts_with("Last known"));
    complete(&t3, &mut app, remote, json!([proof(true)]));
    wait(&mut app, |app| {
        app.find_by_role("group", "Awaiting response, 1 current")
            .ok()
    });
}

#[test]
fn replacing_the_grant_does_not_start_a_second_read_on_the_same_machine() {
    let t3 = T3::new();
    let mut app = connect(&t3, Prefs::memory());
    let (mac, remote) = both(&t3, &mut app);
    complete(&t3, &mut app, mac, json!([trail("running")]));
    let held = threads(&t3, &mut app, remote);
    wait(&mut app, |app| (cards(app).len() == 1).then_some(()));
    click(&mut app, "manage");
    click(&mut app, "disconnect");
    t3.request(&mut app, "post /revoke")
        .respond(200, "", json!({}));
    wait(&mut app, |app| app.find("t3"));

    issue(t3.exchange(&mut app, DEV.0), TOKEN);
    discover(&t3, &mut app, cedar("reachable", NOW + DAY));
    let mac = t3.call(&mut app, TOKEN, "t3_project_list");
    assert!(mac.arguments.get("environmentId").is_none());
    complete(&t3, &mut app, mac, json!([]));
    wait(&mut app, |app| {
        app.find_by_role("text", &format!("Checked {}", when(NOW)))
            .ok()
    });
    assert!(t3.listener.accept().is_err());
    held.reply(json!({"threads":[proof(true)], "nextCursor":null}));
    let remote = t3.call(&mut app, TOKEN, "t3_project_list");
    assert_eq!(remote.arguments["environmentId"].as_str(), Some(CEDAR));
    assert!(cards(&app).is_empty());
    complete(&t3, &mut app, remote, json!([proof(false)]));
    wait(&mut app, |app| {
        app.find_by_role("group", "Completed, 1 current").ok()
    });
}

#[test]
fn a_first_timeout_stays_incomplete_until_the_next_read_starts() {
    let t3 = T3::new();
    let mut app = connect(&t3, Prefs::memory());
    let (mac, remote) = both(&t3, &mut app);
    complete(&t3, &mut app, mac, json!([trail("running")]));
    let held = threads(&t3, &mut app, remote);
    wait(&mut app, |app| (cards(app).len() == 1).then_some(()));
    app.frame(45.);
    assert!(app.find_by_role("text", "Incomplete").is_ok());
    discover(&t3, &mut app, cedar("reachable", NOW + DAY));
    let mac = t3.call(&mut app, TOKEN, "t3_project_list");
    assert!(mac.arguments.get("environmentId").is_none());
    complete(&t3, &mut app, mac, json!([]));
    wait(&mut app, |app| cards(app).is_empty().then_some(()));
    assert!(app.find_by_role("text", "Incomplete").is_ok());
    assert!(app.find_by_role("text", "Loading").is_err());
    held.reply(json!({"threads":[proof(true)], "nextCursor":null}));
    let retry = t3.call(&mut app, TOKEN, "t3_project_list");
    assert_eq!(retry.arguments["environmentId"].as_str(), Some(CEDAR));
    assert!(app.find_by_role("text", "Loading").is_ok());
    complete(&t3, &mut app, retry, json!([]));
    wait(&mut app, |app| {
        app.find_by_role("text", "No matching activity").ok()
    });
}

#[test]
fn losing_the_server_during_a_linked_read_also_affects_this_mac() {
    for partial in [
        None,
        Some("HTTP/1.1 200 OK\r\nContent-Len"),
        Some("HTTP/1.1 200 OK\r\nContent-Length: 32\r\n\r\n{"),
    ] {
        let t3 = T3::new();
        let mut app = initial_check(&t3);
        app.frame(30.);
        let (mac, remote) = both(&t3, &mut app);
        complete(&t3, &mut app, mac, json!([trail("waiting")]));
        let mut held = threads(&t3, &mut app, remote);
        wait(&mut app, |app| {
            app.find_by_role("group", "Waiting, 1 current").ok()
        });
        drop(t3);
        if let Some(partial) = partial {
            held.request.stream.write_all(partial.as_bytes()).unwrap();
            drop(held);
        } else {
            held.reply(json!({"threads":[], "nextCursor":1}));
        }
        wait(&mut app, |app| {
            app.find_by_role("group", "Awaiting response, 0 current")
                .ok()
        });
        assert!(app.find_by_role("group", "Waiting, 0 current").is_ok());
        assert!(
            cards(&app)
                .iter()
                .all(|name| name.starts_with("Last known"))
        );
    }
}

#[test]
fn local_server_loss_affects_both_machines_and_a_rejected_grant_ends_all_checks() {
    let t3 = T3::new();
    let install = Installation::new("grant-rejected");
    let mut app = checked(&t3, install.connect(&t3));
    app.frame(30.);
    let (mac, remote) = both(&t3, &mut app);
    let late = threads(&t3, &mut app, remote);
    mac.request.respond(503, "", json!({}));
    wait(&mut app, |app| {
        cards(app)
            .iter()
            .all(|s| s.starts_with("Last known"))
            .then_some(())
    });
    finish_interrupted_read(&mut app, late, json!([]));
    click(&mut app, "refresh");
    let (mac, remote) = both(&t3, &mut app);
    assert_eq!(cards(&app).len(), 2);
    let late = threads(&t3, &mut app, mac);
    remote.request.respond(
        403,
        "WWW-Authenticate: Bearer error=\"invalid_token\"\r\n",
        json!({}),
    );
    wait(&mut app, |app| app.find("paste-mcp"));
    assert!(!install.credential().unwrap().contains(TOKEN));
    assert!(!install.disk(DEV).contains("Index trail maps"));
    late.reply(json!({"threads":[trail("running")], "nextCursor":null}));
    wait(&mut app, |app| {
        app.state.activity.workers.is_empty().then_some(())
    });
    app.frame(90.);
    assert!(cards(&app).is_empty());
    assert!(app.find_by_role("text", "Reconnect").is_ok());
    assert!(!install.disk(DEV).contains("Cedar"));
    drop(app);
    let mut app = install.launch(DEV, NOW + DAY);
    assert!(app.find_by_role("text", &t3.address()).is_ok());
    assert!(cards(&app).is_empty());
    click(&mut app, "paste-mcp");
    let paste = app.take_clipboard_read_requests().pop().unwrap();
    let other = "https://cedar.example/mcp";
    app.complete_clipboard_read(paste.id, ClipboardContent::new(other));
    app.frame(0.);
    assert!(app.find_by_role("text", other).is_ok());
    assert!(t3.listener.accept().is_err());
}

#[test]
fn a_first_unavailable_or_partial_check_cannot_confirm_an_empty_board() {
    let t3 = T3::new();
    let mut app = connect(&t3, Prefs::memory());
    t3.links(&mut app, TOKEN);
    t3.call(&mut app, TOKEN, "t3_project_list")
        .request
        .respond(500, "", json!({}));
    wait(&mut app, |app| app.find_by_role("text", "Unavailable").ok());
    click(&mut app, "refresh");
    discover(&t3, &mut app, cedar("unreachable", NOW + DAY));
    let mac = t3.call(&mut app, TOKEN, "t3_project_list");
    complete(&t3, &mut app, mac, json!([]));
    wait(&mut app, |app| {
        app.find_by_role("text", &format!("Checked {}", when(NOW)))
            .ok()
    });
    assert!(app.find_by_role("text", "Unavailable").is_ok());
    assert!(app.find_by_role("text", "No matching activity").is_err());

    app.frame(30.);
    let (mac, remote) = both(&t3, &mut app);
    assert!(app.find_by_role("text", "Loading").is_ok());
    complete(&t3, &mut app, mac, json!([]));
    remote.reply(json!({"projects":[project("shared", "Almanac")], "nextCursor":4}));
    let later = t3.call(&mut app, TOKEN, "t3_project_list");
    assert_eq!(
        later.arguments,
        json!({"cursor":4, "limit":50, "environmentId":CEDAR})
    );
    later.request.respond(503, "", json!({}));
    wait(&mut app, |app| app.find_by_role("text", "Incomplete").ok());
    assert!(app.find_by_role("text", "No matching activity").is_err());

    app.frame(30.);
    discover(
        &t3,
        &mut app,
        with(
            cedar("reachable", NOW + DAY),
            json!({"label":"Cedar studio"}),
        ),
    );
    let (mac, remote) = project_lists(&t3, &mut app);
    complete(&t3, &mut app, mac, json!([]));
    complete(&t3, &mut app, remote, json!([]));
    wait(&mut app, |app| {
        app.find_by_role("text", "No matching activity").ok()
    });
    assert!(app.find_by_role("text", "Cedar studio").is_ok());
    assert!(app.find_by_role("text", "Cedar").is_err());
    let checked = format!("Checked {}", when(NOW + MINUTE));
    assert_eq!(
        app.elements()
            .iter()
            .filter(|e| e.accessible_name.as_deref() == Some(&checked))
            .count(),
        2
    );
}
