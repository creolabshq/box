use super::*;
use rune::a11y::Action;

const OPEN: &str = "Open in T3 Code";
const UNAVAILABLE: &str = "Direct link unavailable";
const OTHER_APP: &str = "com.example.other";

fn entry(title: &str, status: &str, project: &str, updated: i64, action: &str) -> String {
    format!(
        "{title}. {status}. {project}, This Mac. Last activity {}. {action}",
        when(updated)
    )
}

fn route(id: &str) -> String {
    format!("t3code://threads/{MAC}/{id}")
}

fn trail() -> Value {
    thread(
        "trail",
        "field-guide",
        "Index trail maps",
        "running",
        NOW - 5 * MINUTE,
    )
}

fn proof() -> Value {
    with(
        thread(
            "proof",
            "almanac",
            "Review the print proof",
            "completed",
            NOW - 2 * MINUTE,
        ),
        json!({"waitingForInput": true}),
    )
}

fn labels(action: &str) -> [String; 2] {
    [
        entry(
            "Review the print proof",
            "Awaiting response",
            "Almanac",
            NOW - 2 * MINUTE,
            action,
        ),
        entry(
            "Index trail maps",
            "In progress",
            "Field Guide",
            NOW - 5 * MINUTE,
            action,
        ),
    ]
}

fn show(app: &mut App, expected: &[String]) {
    wait(app, |app| (cards(app) == expected).then_some(()));
}

fn click_entry(app: &mut App, label: &str) {
    let [x, y, w, h] = app.find_by_role("button", label).unwrap().rect;
    app.pointer_down(x + w / 2., y + h / 2.);
    app.pointer_up(x + w / 2., y + h / 2.);
    app.frame(0.);
}

fn return_on(app: &mut App, label: &str) {
    app.focus_by_role("button", label);
    app.frame(0.);
    press(app, Key::Enter);
}

fn voice_over(app: &mut App, label: &str) {
    assert!(
        app.accessibility_action_by_role("button", label, Action::Click, None)
            .unwrap()
    );
    app.frame(0.);
}

pub(super) fn launches(app: &mut App, mac: &Mac, count: usize) -> Vec<String> {
    wait(app, |_| {
        let launched = mac.launched();
        (launched.len() == count).then_some(launched)
    })
}

fn verified(app: &mut App, mac: &Mac, checks: usize) {
    wait(app, |_| (mac.checks() > checks).then_some(()));
    app.frame(0.);
}

fn shown_text(app: &App, text: &str) -> usize {
    app.elements()
        .into_iter()
        .filter(|e| e.text.as_deref() == Some(text))
        .count()
}

#[test]
fn click_return_and_voice_over_open_the_route_named_by_the_machine_and_thread_ids_alone() {
    let t3 = T3::new();
    let mac = Arc::new(Mac::default());
    let mut app = connect_on(&t3, &mac, Prefs::memory());
    let mut unlinked = proof();
    unlinked.remove("link");
    let reserved = "dial/../trail?prompt=marker#top";
    t3.check(
        &mut app,
        "dev-grant",
        projects(),
        json!([
            unlinked,
            with(
                trail(),
                json!({"link": "https://app.t3.codes/threads/cedar/other?prompt=marker"})
            ),
            with(
                thread(
                    "legend",
                    "field-guide",
                    "Draw the legend",
                    "completed",
                    NOW - HOUR
                ),
                json!({"link": "[Draw the legend](t3-thread://v2/cedar/other) marker"})
            ),
            with(
                thread(
                    "dial",
                    "pocket-radio",
                    "Tune the dial",
                    "idle",
                    NOW - 2 * HOUR
                ),
                json!({"threadId": reserved, "link": null})
            ),
        ]),
    );
    let [request, running] = labels(OPEN);
    let legend = entry(
        "Draw the legend",
        "Completed",
        "Field Guide",
        NOW - HOUR,
        OPEN,
    );
    let dial = entry(
        "Tune the dial",
        "Idle",
        "Pocket Radio",
        NOW - 2 * HOUR,
        OPEN,
    );
    let board = [&request, &running, &legend, &dial].map(String::clone);
    show(&mut app, &board);

    click_entry(&mut app, &running);
    launches(&mut app, &mac, 1);
    return_on(&mut app, &request);
    launches(&mut app, &mac, 2);
    assert_eq!(focused(&app), request);
    voice_over(&mut app, &legend);
    launches(&mut app, &mac, 3);
    voice_over(&mut app, &dial);
    assert_eq!(
        launches(&mut app, &mac, 4),
        [
            route("trail"),
            route("proof"),
            route("legend"),
            route("dial%2F..%2Ftrail%3Fprompt%3Dmarker%23top"),
        ]
    );
    assert_eq!(cards(&app), board);
    assert!(app.take_announcements().is_empty());
    assert!(app.take_url_requests().is_empty());

    app.frame(30.);
    t3.call(&mut app, "dev-grant", "t3_environment_links")
        .request
        .respond(503, "", json!({}));
    let last_known = format!("Last known {}. {running}", when(NOW));
    wait(&mut app, |app| {
        cards(app).contains(&last_known).then_some(())
    });
    return_on(&mut app, &last_known);
    assert_eq!(launches(&mut app, &mac, 5)[4], route("trail"));
    assert_eq!(focused(&app), last_known);
    assert!(app.take_announcements().is_empty());
    assert!(t3.listener.accept().is_err());
}

#[test]
fn without_t3_code_as_the_handler_an_entry_launches_nothing_until_a_check_or_selection_finds_it() {
    let t3 = T3::new();
    let mac = Arc::new(Mac::default());
    mac.handle_with(None);
    let mut app = connect_on(&t3, &mac, Prefs::memory());
    t3.check(&mut app, "dev-grant", projects(), json!([proof(), trail()]));
    let [request, running] = labels(UNAVAILABLE);
    show(&mut app, &[request.clone(), running.clone()]);
    assert_eq!(shown_text(&app, UNAVAILABLE), 2);
    app.focus_by_role("button", &running);
    app.frame(0.);
    assert_eq!(focused(&app), running);

    for (handler, activate) in [
        (None, click_entry as fn(&mut App, &str)),
        (None, return_on),
        (Some(OTHER_APP), voice_over),
        (Some(OTHER_APP), return_on),
    ] {
        mac.handle_with(handler);
        let checks = mac.checks();
        activate(&mut app, &running);
        verified(&mut app, &mac, checks);
        assert_eq!(cards(&app), [request.clone(), running.clone()]);
    }
    assert!(mac.launched().is_empty());

    mac.handle_with(Some(T3_CODE));
    app.frame(1.);
    assert_eq!(cards(&app), [request.clone(), running.clone()]);
    click(&mut app, "refresh");
    t3.check(&mut app, "dev-grant", projects(), json!([proof(), trail()]));
    let available = labels(OPEN);
    show(&mut app, &available);
    assert_eq!(shown_text(&app, UNAVAILABLE), 0);

    for (handler, expected) in [
        (None, [request.clone(), running.clone()]),
        (Some(T3_CODE), available.clone()),
        (Some(OTHER_APP), [request.clone(), running.clone()]),
        (Some(T3_CODE), available.clone()),
    ] {
        mac.handle_with(handler);
        click(&mut app, "refresh");
        t3.check(&mut app, "dev-grant", projects(), json!([proof(), trail()]));
        show(&mut app, &expected);
    }
    assert!(mac.launched().is_empty());

    mac.handle_with(None);
    return_on(&mut app, &available[1]);
    show(&mut app, &[request.clone(), running.clone()]);
    assert_eq!(focused(&app), running);

    mac.handle_with(Some(T3_CODE));
    voice_over(&mut app, &running);
    assert_eq!(launches(&mut app, &mac, 1), [route("trail")]);
    show(&mut app, &available);

    mac.handle_with(Some(OTHER_APP));
    click_entry(&mut app, &available[0]);
    show(&mut app, &[request, running]);
    assert_eq!(mac.launched(), [route("trail")]);
    assert!(app.take_announcements().is_empty());
    assert!(app.take_url_requests().is_empty());
}

#[test]
fn a_rejected_launch_names_the_main_thread_once_and_the_next_selection_retries() {
    let t3 = T3::new();
    let mac = Arc::new(Mac::default());
    mac.accepts.store(false, Ordering::SeqCst);
    let mut app = connect_on(&t3, &mac, Prefs::memory());
    t3.check(&mut app, "dev-grant", projects(), json!([proof(), trail()]));
    let board = labels(OPEN);
    show(&mut app, &board);
    let error = "macOS couldn’t open this main thread. Select it again to retry, or find it in T3 Code under This Mac → Field Guide → Index trail maps.";
    let announced = |app: &mut App| {
        wait(app, |app| {
            let spoken = app.take_announcements();
            (!spoken.is_empty()).then_some(spoken)
        })
    };

    return_on(&mut app, &board[1]);
    assert_eq!(announced(&mut app), [(error.into(), LiveRegion::Assertive)]);
    assert!(app.find_by_role("text", error).is_ok());
    assert_eq!(focused(&app), board[1]);
    app.frame(1.);
    assert!(app.take_announcements().is_empty());
    assert_eq!(cards(&app), board);

    press(&mut app, Key::Escape);
    assert!(app.find_by_role("text", error).is_err());
    assert_eq!(focused(&app), board[1]);

    click_entry(&mut app, &board[1]);
    assert_eq!(announced(&mut app), [(error.into(), LiveRegion::Assertive)]);
    assert_eq!(shown_text(&app, error), 1);

    mac.handle_with(None);
    click(&mut app, "refresh");
    t3.check(&mut app, "dev-grant", projects(), json!([proof(), trail()]));
    let unavailable = labels(UNAVAILABLE);
    show(&mut app, &unavailable);
    assert_eq!(shown_text(&app, error), 0);

    mac.handle_with(Some(T3_CODE));
    mac.accepts.store(true, Ordering::SeqCst);
    voice_over(&mut app, &unavailable[1]);
    assert_eq!(launches(&mut app, &mac, 3), vec![route("trail"); 3]);
    app.frame(0.);
    assert!(app.find_by_role("text", error).is_err());
    assert!(app.take_announcements().is_empty());
    assert_eq!(cards(&app), board);
    assert!(app.take_url_requests().is_empty());
}
