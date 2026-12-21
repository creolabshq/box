use super::*;
use std::{
    fs,
    os::unix::fs::PermissionsExt,
    path::{Path, PathBuf},
};

pub(super) struct Installation {
    root: PathBuf,
    vault: Arc<Vault>,
    mac: Arc<Mac>,
}

impl Installation {
    pub(super) fn new(name: &str) -> Self {
        let root = std::env::temp_dir().join(format!("box-{name}-{}", std::process::id()));
        fs::create_dir(&root).unwrap();
        Self {
            root,
            vault: Arc::default(),
            mac: Arc::default(),
        }
    }

    pub(super) fn launch(&self, edition: (&'static str, &'static str), at: i64) -> App {
        let prefs = Prefs::at(self.root.join(edition.1).join("prefs.json"));
        desktop_on(&self.mac, edition, &self.vault, prefs, at)
    }

    pub(super) fn connect(&self, t3: &T3) -> App {
        let mut app = self.launch(DEV, NOW);
        issue(t3.exchange(&mut app, DEV.0), TOKEN);
        app
    }

    pub(super) fn disk(&self, edition: (&str, &str)) -> String {
        fn contents(dir: &std::path::Path) -> String {
            fs::read_dir(dir)
                .unwrap()
                .map(|entry| {
                    let path = entry.unwrap().path();
                    if path.is_dir() {
                        contents(&path)
                    } else {
                        fs::read_to_string(path).unwrap()
                    }
                })
                .collect()
        }
        let data = contents(&self.root.join(edition.1));
        assert_private(&data);
        data
    }

    pub(super) fn credential(&self) -> Option<String> {
        self.vault
            .read(DEV.1)
            .unwrap()
            .map(|data| String::from_utf8(data).unwrap())
    }

    fn results_directory(&self) -> PathBuf {
        fs::read_dir(self.root.join(DEV.1))
            .unwrap()
            .map(|e| e.unwrap().path())
            .find(|path| path.is_dir())
            .unwrap()
    }
}

struct Restricted(fs::File, fs::Permissions);

fn restrict(path: impl AsRef<Path>, mode: u32) -> Restricted {
    let file = fs::File::open(path).unwrap();
    let original = file.metadata().unwrap().permissions();
    file.set_permissions(fs::Permissions::from_mode(mode))
        .unwrap();
    Restricted(file, original)
}

impl Drop for Restricted {
    fn drop(&mut self) {
        let _ = self.0.set_permissions(self.1.clone());
    }
}

fn assert_private(data: &str) {
    for discarded in ["marker", TOKEN, "box-grant", "Bearer ", "fictional"] {
        assert!(!data.contains(discarded));
    }
}

impl Drop for Installation {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.root);
    }
}

#[test]
fn groups_and_thread_details_survive_offline_without_saving_links_or_tasks() {
    let install = Installation::new("grouped-threads");
    let t3 = T3::new();
    let mut app = install.connect(&t3);
    let project = with(
        project("book", "Field Guide"),
        json!({"projectIcon":{"kind":"monogram","text":"BK","color":"blue"}}),
    );
    let group = json!({"id":"edits","name":"Copy review"});
    let review = with(
        thread("proof", "book", "Review the print proof", "running", NOW),
        json!({
            "group":group.clone(), "providerInstanceId":"claudeAgent",
            "pullRequests":[
                {"number":37, "state":"open", "url":"https://marker.example/37"},
                {"number":36, "state":"merged", "repository":"marker"}
            ],
            "pendingBackgroundTasks":[{"kind":"subagent","description":"marker"}]
        }),
    );
    let edit = with(
        thread("edit", "book", "Apply corrections", "completed", NOW - DAY),
        json!({"group":group, "providerInstanceId":"codex", "linkedPullRequest":{"number":35,"url":"marker"}}),
    );
    let radio = thread("dial", "book", "Turn the dial", "running", NOW - HOUR);
    t3.check(
        &mut app,
        TOKEN,
        json!([project]),
        json!([review, radio, edit]),
    );
    wait(&mut app, |app| (cards(app).len() == 3).then_some(()));
    assert!(cards(&app)[1].starts_with("Turn the dial"));
    click(&mut app, "list");
    let order = cards(&app);
    assert!(order[0].contains("Subagents: 1. PR 37 open. PR 36 merged. Claude"));
    assert!(order[1].starts_with("Apply corrections"));
    assert!(order[1].contains("PR 35 status unknown. Codex"));
    assert!(order[2].starts_with("Turn the dial"));
    press(&mut app, Key::Down);
    press(&mut app, Key::Down);
    assert_eq!(focused(&app), order[1]);
    assert!(install.disk(DEV).contains("Copy review"));
    drop(app);

    let reopened = install.launch(DEV, NOW + MINUTE);
    let expected: Vec<_> = order
        .iter()
        .map(|label| format!("Last known {}. {label}", when(NOW)))
        .collect();
    assert_eq!(cards(&reopened), expected);
    let elements = reopened.elements();
    let count = |s| {
        elements
            .iter()
            .filter(|e| e.text.as_deref() == Some(s))
            .count()
    };
    assert_eq!(count("Copy review"), 1);
    assert_eq!(count("BK"), 3);
    assert_eq!(count("Field Guide"), 1);
    assert_eq!(count("37"), 1);
    assert_eq!(count("1h"), 1);
}

#[test]
fn relaunch_shows_the_last_complete_check_before_discovery_and_ages_threads_offline() {
    let install = Installation::new("reopen");
    let t3 = T3::new();
    let (log, messages) = std::sync::mpsc::channel();
    let _tap = rune::tap_diagnostics(move |message| {
        let _ = log.send(message.message().to_owned());
    });
    let mut app = install.connect(&t3);
    let (mac, remote) = both(&t3, &mut app);
    let finishing = with(
        trail("completed"),
        json!({"updatedAt": iso(NOW - 7 * DAY + 10_000)}),
    );
    let settled = with(
        trail("failed"),
        json!({"threadId":"settled", "settled":true}),
    );
    let snoozed = with(
        trail("waiting"),
        json!({
            "threadId":"wait", "snoozed":true, "snoozedUntil":iso(NOW + 10_000),
            "blockedOnThreadWait":true
        }),
    );
    complete(&t3, &mut app, mac, json!([finishing, settled, snoozed]));
    complete(&t3, &mut app, remote, json!([proof(true)]));
    wait(&mut app, |app| (cards(app).len() == 4).then_some(()));
    assert_eq!(
        install.disk(DEV).matches("Review the print proof").count(),
        1
    );
    let expected: Vec<_> = cards(&app)
        .iter()
        .map(|card| format!("Last known {}. {card}", when(NOW)))
        .collect();
    drop(app);

    let mut app = install.launch(DEV, NOW + 5_000);
    assert_eq!(cards(&app), expected);
    assert_eq!(lanes(&app)[0].0, "Awaiting response, 0 current");
    let discovery = t3.call(&mut app, TOKEN, "t3_environment_links");
    assert!(app.find_by_role("group", "Snoozed, 0 current").is_ok());
    assert!(app.find_by_role("group", "Settled, 0 current").is_ok());
    click(&mut app, "list");
    let expected = [expected[0].clone(), expected[3].clone()];
    assert_eq!(cards(&app), expected);
    press(&mut app, Key::Down);
    assert_eq!(focused(&app), expected[0]);
    press(&mut app, Key::Enter);
    assert_eq!(
        open::launches(&mut app, &install.mac, 1),
        ["t3code://threads/cedar/proof"]
    );
    discovery.request.respond(503, "", json!({}));
    app.frame(4.999);
    assert_eq!(cards(&app), expected);
    app.frame(0.001);
    assert_eq!(cards(&app).len(), 2);
    assert_eq!(cards(&app)[0], expected[0]);
    assert!(cards(&app)[1].contains("Waiting for another agent"));
    click(&mut app, "kanban");
    assert_eq!(lanes(&app)[2].0, "Waiting, 0 current");
    for message in messages.try_iter() {
        assert_private(&message);
    }
}

#[test]
fn expiry_while_closed_erases_only_the_results_that_lost_access() {
    let install = Installation::new("expiry-closed");
    let t3 = T3::new();
    drop(checked(&t3, install.connect(&t3)));
    let grant = install.credential().unwrap();
    let expires = rune_json::parse_owned(&grant).unwrap()["expires"]
        .as_i64()
        .unwrap();
    let mut app = install.launch(DEV, NOW + DAY);
    assert_eq!(cards(&app).len(), 1);
    assert!(cards(&app)[0].contains("This Mac"));
    assert!(!install.disk(DEV).contains("Cedar"));
    assert!(install.disk(DEV).contains("Index trail maps"));
    assert_eq!(install.credential(), Some(grant));
    discover(&t3, &mut app, cedar("expired", NOW + DAY));
    let _mac = t3.call(&mut app, TOKEN, "t3_project_list");
    assert!(app.find_by_role("text", "Link expired").is_ok());
    drop(app);

    install.vault.read_only.store(true, Ordering::SeqCst);
    let mut app = install.launch(DEV, expires * 1000);
    assert!(app.find("retry").is_some());
    assert!(!install.disk(DEV).contains("Index trail maps"));
    install.vault.read_only.store(false, Ordering::SeqCst);
    click(&mut app, "retry");
    wait(&mut app, |app| app.find("paste-mcp"));
    assert!(app.find_by_role("text", "Reconnect").is_ok());
    assert!(app.find_by_role("text", &t3.address()).is_ok());
    assert!(cards(&app).is_empty());
    assert!(!install.disk(DEV).contains("Index trail maps"));
    assert_private(&install.credential().unwrap());
    assert!(t3.listener.accept().is_err());
}

#[test]
fn disconnect_offline_erases_only_this_edition_even_after_a_late_reply_and_server_change() {
    let install = Installation::new("editions");
    let other = T3::new();
    let mut installed = install.launch(BOX, NOW);
    issue(other.exchange(&mut installed, BOX.0), "box-grant");
    let dial = thread("dial", "pocket-radio", "Tune the dial", "running", NOW);
    other.check(&mut installed, "box-grant", projects(), json!([dial]));
    wait(&mut installed, |app| (cards(app).len() == 1).then_some(()));
    drop(installed);

    let t3 = T3::new();
    let mut app = checked(&t3, install.connect(&t3));
    let installed = install.disk(BOX);
    assert!(installed.contains("Tune the dial") && !installed.contains("Cedar"));
    assert!(!install.disk(DEV).contains("Tune the dial"));
    click(&mut app, "refresh");
    let (mac, remote) = both(&t3, &mut app);
    let late = threads(&t3, &mut app, remote);
    let address = t3.address();
    drop(t3);
    click(&mut app, "manage");
    click(&mut app, "disconnect");
    wait(&mut app, |app| app.find("revocation-warning"));
    wait(&mut app, |app| app.find("t3"));
    assert!(install.credential().is_none());
    assert!(!install.disk(DEV).contains("Index trail maps"));
    finish_interrupted_read(&mut app, late, json!([proof(true)]));
    drop(mac);
    drop(app);

    let mut dev = install.launch(DEV, NOW + MINUTE);
    assert!(dev.find("revocation-warning").is_some());
    assert!(dev.find("t3").is_some());
    assert!(!install.disk(DEV).contains("Cedar"));
    assert!(!install.disk(DEV).contains(&address));
    issue(other.exchange(&mut dev, DEV.0), TOKEN);
    let _discovery = other.call(&mut dev, TOKEN, "t3_environment_links");
    assert!(cards(&dev).is_empty());
    assert_eq!(install.disk(BOX), installed);
    let app = install.launch(BOX, NOW + MINUTE);
    assert_eq!(cards(&app).len(), 1);
    assert!(cards(&app)[0].contains("Tune the dial"));
}

#[test]
fn saved_results_cannot_move_to_another_server_or_grant() {
    for same_server in [false, true] {
        let install = Installation::new("connection");
        let t3 = T3::new();
        drop(checked(&t3, install.connect(&t3)));
        let other = T3::new();
        let mut grant = rune_json::parse_owned(&install.credential().unwrap()).unwrap();
        if same_server {
            grant["token"] = "replacement-grant".into();
        } else {
            grant["server"] = other.address().into();
            grant["revoke"] = format!("{}/revoke", other.origin).into();
        }
        install
            .vault
            .write(DEV.1, Some(&rune_json::to_vec(&grant).unwrap()))
            .unwrap();
        let app = install.launch(DEV, NOW + 1000);
        assert!(app.find("manage").is_some());
        assert!(cards(&app).is_empty());
        let saved = install.disk(DEV);
        assert!(!saved.contains("Cedar") && !saved.contains("Index trail maps"));
    }
}

fn block_removal(install: &Installation, t3: &T3) -> (App, Call) {
    let mut app = checked(t3, install.connect(t3));
    let _files: Vec<_> = fs::read_dir(install.results_directory())
        .unwrap()
        .map(|entry| restrict(entry.unwrap().path(), 0o400))
        .collect();
    let _dir = restrict(install.results_directory(), 0o500);
    click(&mut app, "refresh");
    t3.links(&mut app, TOKEN);
    let mac = t3.call(&mut app, TOKEN, "t3_project_list");
    assert_eq!(cards(&app).len(), 1);
    assert!(app.find("storage-warning").is_some());
    assert!(install.disk(DEV).contains("Cedar"));
    (app, mac)
}

fn retry_storage_offline(t3: &T3, app: &mut App) {
    t3.call(app, TOKEN, "t3_environment_links")
        .request
        .respond(503, "", json!({}));
    wait(app, |app| {
        app.find("storage-warning").is_none().then_some(())
    });
}

#[test]
fn failed_removal_stays_visible_until_box_can_erase_the_result() {
    let install = Installation::new("erase-retry");
    let t3 = T3::new();
    let (mut app, mac) = block_removal(&install, &t3);
    complete(&t3, &mut app, mac, json!([trail("waiting")]));
    wait(&mut app, |app| {
        app.find_by_role("group", "Waiting, 1 current").ok()
    });
    assert!(app.find("storage-warning").is_none());
    assert!(!install.disk(DEV).contains("Cedar"));
}

#[test]
fn reopening_retries_removal_and_keeps_a_new_check_after_relinking() {
    let install = Installation::new("erase-relaunch");
    let t3 = T3::new();
    drop(block_removal(&install, &t3));
    let record = restrict(install.results_directory().with_extension("pending"), 0o400);
    let settings = restrict(install.root.join(DEV.1), 0o500);
    let app = install.launch(DEV, NOW + MINUTE);
    assert_eq!(cards(&app).len(), 1);
    assert!(cards(&app)[0].contains("This Mac"));
    assert!(!install.disk(DEV).contains("Cedar"));
    assert!(app.find("storage-warning").is_some());

    let mut app = checked(&t3, app);
    assert!(app.find("storage-warning").is_some());
    assert!(!install.disk(DEV).contains("Cedar"));
    drop((settings, record));
    click(&mut app, "refresh");
    retry_storage_offline(&t3, &mut app);
    drop(app);

    let app = install.launch(DEV, NOW + 2 * MINUTE);
    let cedar = format!("Last known {}. Review the print proof", when(NOW + MINUTE));
    assert!(cards(&app).iter().any(|card| card.starts_with(&cedar)));
}

#[test]
fn a_read_only_directory_cannot_restore_removed_titles_after_quit() {
    let install = Installation::new("erase-parent");
    let t3 = T3::new();
    let mut app = checked(&t3, install.connect(&t3));
    let parent = restrict(install.root.join(DEV.1), 0o500);
    let dir = restrict(install.results_directory(), 0o500);
    click(&mut app, "refresh");
    t3.links(&mut app, TOKEN);
    let _mac = t3.call(&mut app, TOKEN, "t3_project_list");
    let warning = app.elements().iter().any(|e| {
        e.accessible_name
            .as_ref()
            .is_some_and(|name| name.contains("Removed activity may return"))
    });
    drop(app);
    drop((dir, parent));
    assert!(warning);
    assert!(!install.disk(DEV).contains("Cedar"));
    let app = install.launch(DEV, NOW + MINUTE);
    assert_eq!(cards(&app).len(), 1);
    assert!(cards(&app)[0].contains("This Mac"));
}

#[test]
fn a_blocked_cleanup_on_relaunch_keeps_this_mac_and_its_connection_available() {
    let install = Installation::new("blocked-expiry");
    let t3 = T3::new();
    drop(checked(&t3, install.connect(&t3)));
    let dir = restrict(install.results_directory(), 0o500);
    let mut app = install.launch(DEV, NOW + DAY);
    drop(dir);
    assert_eq!(cards(&app).len(), 1);
    assert!(cards(&app)[0].contains("This Mac"));
    assert!(app.find("storage-warning").is_some());
    click(&mut app, "manage");
    assert!(app.find("disconnect").is_some());
    assert!(app.find("storage-warning").is_some());
    click(&mut app, "done");
    retry_storage_offline(&t3, &mut app);
    assert!(!install.disk(DEV).contains("Cedar"));
}

#[test]
fn an_unreadable_result_survives_an_outage_but_not_a_confirmed_removal() {
    let install = Installation::new("unreadable");
    let t3 = T3::new();
    drop(checked(&t3, install.connect(&t3)));
    let cedar = fs::read_dir(install.results_directory())
        .unwrap()
        .map(|e| e.unwrap().path())
        .find(|p| fs::read_to_string(p).unwrap().contains("Cedar"))
        .unwrap();
    let file = restrict(&cedar, 0);
    let mut app = install.launch(DEV, NOW + MINUTE);
    assert_eq!(cards(&app).len(), 1);
    assert!(cards(&app)[0].contains("This Mac"));
    assert!(app.find("storage-warning").is_some());
    assert!(cedar.exists());
    click(&mut app, "manage");
    assert!(app.find("disconnect").is_some());
    click(&mut app, "done");

    drop(file);
    retry_storage_offline(&t3, &mut app);
    let proof = format!("Last known {}. Review the print proof", when(NOW));
    assert!(cards(&app).iter().any(|card| card.starts_with(&proof)));
    drop(app);

    let _file = restrict(&cedar, 0);
    let mut app = install.launch(DEV, NOW + 2 * MINUTE);
    t3.links(&mut app, TOKEN);
    let _mac = t3.call(&mut app, TOKEN, "t3_project_list");
    assert!(!cedar.exists());
    assert!(app.find("storage-warning").is_none());
}

#[test]
fn a_failed_label_update_keeps_the_last_complete_result_on_relaunch() {
    let install = Installation::new("rename");
    let t3 = T3::new();
    let mut app = checked(&t3, install.connect(&t3));
    let dir = restrict(install.results_directory(), 0o500);
    click(&mut app, "refresh");
    discover(
        &t3,
        &mut app,
        with(
            cedar("unreachable", NOW + DAY),
            json!({"label":"Cedar studio"}),
        ),
    );
    let _mac = t3.call(&mut app, TOKEN, "t3_project_list");
    assert!(app.find("storage-warning").is_some());
    drop((app, dir));
    let app = install.launch(DEV, NOW + MINUTE);
    assert_eq!(cards(&app).len(), 2);
    assert!(
        cards(&app)
            .iter()
            .any(|c| c.starts_with(&format!("Last known {}. Review the print proof", when(NOW))))
    );
}

#[test]
fn storage_recovery_keeps_new_checks_and_restores_other_machines_as_last_known() {
    let install = Installation::new("storage-recovery");
    let t3 = T3::new();
    let app = checked(&t3, install.connect(&t3));
    let cedar_card = format!("Last known {}. {}", when(NOW), cards(&app)[0]);
    drop(app);

    let dir = restrict(install.results_directory(), 0);
    let mut app = install.launch(DEV, NOW + MINUTE);
    assert!(cards(&app).is_empty());
    assert!(app.find("storage-warning").is_some());
    discover(&t3, &mut app, cedar("unreachable", NOW + DAY));
    let mac = t3.call(&mut app, TOKEN, "t3_project_list");
    complete(&t3, &mut app, mac, json!([]));
    wait(&mut app, |app| {
        app.find_by_role("text", &format!("Checked {}", when(NOW + MINUTE)))
            .ok()
    });

    drop(dir);
    click(&mut app, "refresh");
    discover(&t3, &mut app, cedar("unreachable", NOW + DAY));
    let _mac = t3.call(&mut app, TOKEN, "t3_project_list");
    assert_eq!(cards(&app), [cedar_card]);
    assert!(app.find("storage-warning").is_none());
    assert!(!install.disk(DEV).contains("Index trail maps"));
}
