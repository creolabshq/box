mod check;
mod http;
mod inactive;
mod launch;
mod oauth;
mod results;
mod schedule;
mod store;

use crate::{BoxApp, Page};
use box_core::activity::{Lane, MainThread};
use inactive::InactiveThreads;
pub use launch::Launcher;
use results::{Results, Saved};
use rune::{AppHandle, Chord, ChordKey, ChordMod, KeyEvent, LiveRegion, Tx, WakeKey, prefs::Prefs};
use rune_base64::URL_SAFE_NO_PAD;
use rune_http::{Scheme, Url};
pub use schedule::Connection;
use std::{
    collections::HashSet,
    net::IpAddr,
    sync::{Arc, Weak},
    thread,
};
pub use store::Credentials;
use store::{Access, Interaction, LoadError, Removal, Store};

const TIMER: WakeKey = WakeKey::new(4);
const VIEW: &str = "activityView";
const KEEP_SERVER: &str = "keepServerOnPendingRemoval";
const REVOCATION_WARNING: &str = "unconfirmedRevocation";
const UNAVAILABLE: &str = "Couldn’t connect. Check the address and make sure T3 Code is running.";
const BROWSER: &str = "Couldn’t open the approval page. Try again.";

#[derive(Clone)]
pub struct Server(String);

impl Server {
    fn parse(address: &str) -> Option<Self> {
        let address = address.trim();
        if address.len() > 2048 {
            return None;
        }
        let url = Url::parse(address).ok()?;
        if address.contains('#') || url.path_and_query() != "/mcp" {
            return None;
        }
        let host = url.host();
        if url.scheme() == Scheme::Http
            && host != "localhost"
            && !host.parse::<IpAddr>().is_ok_and(|ip| ip.is_loopback())
        {
            return None;
        }
        Some(Self(format!(
            "{}://{}",
            url.scheme().as_str(),
            url.host_header()
        )))
    }

    pub fn address(&self) -> String {
        format!("{}/mcp", self.0)
    }
}

#[derive(Default)]
pub enum Screen {
    #[default]
    Picker,
    Form,
    Waiting(f64),
    Busy,
    Locked,
    CleanupFailed,
    Connected(Box<Connection>),
}

#[derive(Clone, Copy, PartialEq)]
pub enum View {
    Kanban,
    List,
}

impl View {
    fn includes(self, lane: Lane) -> bool {
        self == Self::Kanban || matches!(lane, Lane::Status(_))
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Kanban => "Kanban",
            Self::List => "List",
        }
    }

    pub fn key(self) -> &'static str {
        match self {
            Self::Kanban => "kanban",
            Self::List => "list",
        }
    }
}

fn machine_prefix(machine: &str) -> String {
    format!("thread-{}.", URL_SAFE_NO_PAD.encode(machine.as_bytes()))
}

pub fn entry_key(thread: &MainThread) -> String {
    let id = URL_SAFE_NO_PAD.encode(thread.id.as_bytes());
    format!("{}{id}", machine_prefix(&thread.machine))
}

pub struct Activity {
    pub screen: Screen,
    pub inactive: InactiveThreads,
    pub view: View,
    pub view_unsaved: bool,
    pub workers: HashSet<String>,
    pub server: Option<Server>,
    pub error: Option<&'static str>,
    attempt: Arc<()>,
    store: Store,
    results: Results,
    launcher: Arc<dyn Launcher>,
    pub unconfirmed: bool,
    pub warning_error: Option<&'static str>,
    pending_grant_requests: usize,
    pub reconnect: bool,
    pending_removal: Option<Removal>,
    prefs: Prefs,
}

impl Default for Activity {
    fn default() -> Self {
        Self::new(
            crate::APP,
            Arc::new(store::Keychain),
            Arc::new(()),
            Prefs::memory(),
        )
    }
}

impl Activity {
    pub fn local(handle: AppHandle<BoxApp>) -> Self {
        Self::new(
            crate::APP,
            Arc::new(store::Keychain),
            Arc::new(handle),
            Prefs::open(crate::APP.1),
        )
    }

    pub fn new(
        (name, service): (&'static str, &'static str),
        credentials: Arc<dyn Credentials>,
        launcher: Arc<dyn Launcher>,
        prefs: Prefs,
    ) -> Self {
        Self {
            screen: Screen::Picker,
            inactive: InactiveThreads::load(&prefs),
            view: match prefs.get::<String>(VIEW).as_deref() {
                Some("List") => View::List,
                _ => View::Kanban,
            },
            view_unsaved: false,
            workers: HashSet::new(),
            server: None,
            error: None,
            attempt: Arc::new(()),
            store: Store {
                name,
                service,
                credentials,
            },
            results: Results::new(&prefs, service),
            launcher,
            unconfirmed: prefs.get(REVOCATION_WARNING).unwrap_or(false),
            warning_error: None,
            pending_grant_requests: 0,
            reconnect: false,
            pending_removal: prefs.get::<bool>(KEEP_SERVER).map(|keep| {
                if keep {
                    Removal::Reconnect
                } else {
                    Removal::Disconnect
                }
            }),
            prefs,
        }
    }

    pub fn name(&self) -> &'static str {
        self.store.name
    }

    pub fn removal_pending(&self) -> bool {
        self.pending_removal.is_some()
    }

    pub fn set_view(&mut self, view: View, tx: &mut Tx) {
        if self.view != view || self.view_unsaved {
            self.view = view;
            self.view_unsaved =
                self.prefs.set(VIEW, view.label()).is_err() || !self.prefs.is_persistent();
        }
        let target = tx
            .focused()
            .filter(|_| tx.focus_within("main-threads"))
            .filter(|key| {
                let Screen::Connected(connection) = &self.screen else {
                    return false;
                };
                let now = tx.unix_ms();
                connection
                    .machines()
                    .flat_map(|m| m.threads(now))
                    .any(|thread| {
                        thread
                            .lane(now, self.inactive.filter)
                            .is_some_and(|lane| view.includes(lane))
                            && entry_key(thread) == *key
                    })
            })
            .unwrap_or(view.key())
            .to_owned();
        tx.focus(&target, tx.focus_visible());
        tx.scroll_into_view(target);
    }

    fn update_direct_link(&mut self, handler: Option<String>) {
        let direct_link = handler.as_deref() == Some(launch::T3_CODE);
        if let Screen::Connected(connection) = &mut self.screen {
            connection.direct_link = direct_link;
            if !direct_link {
                connection.rejected = None;
            }
        }
    }

    fn save_revocation_warning(&mut self) {
        self.warning_error = if self.unconfirmed || self.pending_grant_requests > 0 {
            let saved =
                self.prefs.set(REVOCATION_WARNING, &true).is_ok() && self.prefs.is_persistent();
            (!saved).then_some("Box couldn’t save the access reminder. Retry before quitting or the reminder may be lost.")
        } else {
            self.prefs.remove(REVOCATION_WARNING).is_err().then_some(
                "Box couldn’t clear the access reminder. It may return when you reopen Box.",
            )
        };
    }

    fn begin_grant_request(&mut self) {
        self.pending_grant_requests += 1;
        self.save_revocation_warning();
    }

    fn finish_grant_request(&mut self, confirmed: bool) {
        self.pending_grant_requests -= 1;
        self.unconfirmed |= !confirmed;
        self.save_revocation_warning();
    }

    pub fn focus(&self) -> &'static str {
        match &self.screen {
            Screen::Picker => "t3",
            Screen::Form => "paste-mcp",
            Screen::Waiting(_) => "cancel",
            Screen::Busy => "activity",
            Screen::Locked | Screen::CleanupFailed => "retry",
            Screen::Connected(connection) if connection.manage => "disconnect",
            Screen::Connected(_) => self.view.key(),
        }
    }

    pub fn shortcut(&self, event: &KeyEvent, tx: &mut Tx) -> bool {
        const PASTE: Chord = Chord::new(ChordKey::Char('v')).with(ChordMod::Primary);
        if matches!(self.screen, Screen::Form) && PASTE.matches_tx(event, tx) {
            Self::paste(tx);
            return true;
        }
        false
    }

    pub fn paste(tx: &mut Tx) {
        tx.read_clipboard(|app: &mut BoxApp, content, tx| {
            let activity = &mut app.activity;
            if app.page != Page::Activity || !matches!(activity.screen, Screen::Form) {
                return;
            }
            activity.server = Server::parse(content.text());
            activity.error = activity.server.is_none().then_some(
                "Paste an HTTPS /mcp URL or a local loopback HTTP /mcp URL without credentials, a query or a fragment.",
            );
            tx.instant();
        });
    }
}

impl BoxApp {
    pub fn restore_connection(&mut self, tx: &mut Tx) {
        self.load_connection(Interaction::Silent, tx);
    }

    pub fn retry_connection(&mut self, tx: &mut Tx) {
        self.load_connection(Interaction::UserInitiated, tx);
    }

    fn record_removal(&mut self, removal: Removal) -> bool {
        self.activity.pending_removal = Some(removal);
        self.activity
            .prefs
            .set(KEEP_SERVER, &(removal == Removal::Reconnect))
            .is_ok()
            && self.activity.prefs.is_persistent()
    }

    fn load_connection(&mut self, interaction: Interaction, tx: &mut Tx) {
        let store = self.activity.store.clone();
        let results = self.activity.results.clone();
        let launcher = self.activity.launcher.clone();
        let now = tx.unix_ms();
        let pending = self.activity.pending_removal;
        let recorded = pending.is_none_or(|removal| self.record_removal(removal));
        self.show_activity(Screen::Busy, tx);
        let erased = pending.is_none() || results.clear().is_ok();
        if !self.activity_task(
            move |_| {
                let result = store.load(pending, now, interaction);
                let (erased, saved) = match &result {
                    Ok(Access::Active(grant)) => (erased, results.load(grant, now, None).ok()),
                    Ok(Access::None | Access::Reconnect(_)) | Err(LoadError::CleanupPending)
                        if pending.is_none() =>
                    {
                        (results.clear().is_ok(), None)
                    }
                    _ => (erased, None),
                };
                let handler = saved
                    .as_ref()
                    .filter(|s| !s.machines.is_empty())
                    .and_then(|_| launcher.handler());
                (result, erased, saved, handler)
            },
            move |app, (result, erased, saved, handler), tx| {
                let recorded = match result {
                    Err(LoadError::CleanupPending) if pending.is_none() => {
                        app.record_removal(Removal::Reconnect)
                    }
                    _ => recorded,
                };
                if !erased || result.is_err() && !recorded {
                    return app.show_activity(Screen::CleanupFailed, tx);
                }
                if pending.is_some() && result.is_ok() {
                    if app.activity.prefs.remove(KEEP_SERVER).is_err() {
                        return app.show_activity(Screen::CleanupFailed, tx);
                    }
                    app.activity.pending_removal = None;
                }
                app.restored(result, saved, tx);
                app.activity.update_direct_link(handler);
            },
        ) {
            self.show_activity(
                if recorded && erased {
                    Screen::Locked
                } else {
                    Screen::CleanupFailed
                },
                tx,
            );
        }
    }

    fn restored(&mut self, result: Result<Access, LoadError>, saved: Option<Saved>, tx: &mut Tx) {
        self.activity.error = None;
        self.activity.reconnect = matches!(result, Ok(Access::Reconnect(_)));
        match result {
            Err(_) => self.show_activity(Screen::Locked, tx),
            Ok(Access::None) => self.show_activity(Screen::Picker, tx),
            Ok(Access::Reconnect(server)) => {
                self.activity.server = Some(server);
                self.show_activity(Screen::Form, tx);
            }
            Ok(Access::Active(grant)) => {
                self.activity.server = None;
                let mut connection =
                    Connection::new(grant, self.activity.results.clone(), tx.clock());
                connection.publish_with_results(
                    saved,
                    self.activity.view,
                    self.activity.inactive.filter,
                    tx,
                    |_| {},
                );
                self.show_activity(Screen::Connected(Box::new(connection)), tx);
                self.poll_activity(tx.clock(), tx);
            }
        }
    }

    pub fn manage_connection(&mut self, tx: &mut Tx) {
        if let Screen::Connected(connection) = &mut self.activity.screen {
            connection.manage = !connection.manage;
            let focus = if connection.manage {
                "disconnect"
            } else {
                "manage"
            };
            tx.focus(focus, tx.focus_visible());
        }
    }

    fn end_connection(&mut self, removal: Removal, tx: &mut Tx) {
        let Screen::Connected(connection) = &self.activity.screen else {
            return;
        };
        let revoke = (removal == Removal::Disconnect).then(|| connection.grant.clone());
        self.activity.attempt = Arc::new(());
        tx.cancel_wake(TIMER);
        tx.cancel_wake(schedule::CHANGE_TIMER);
        self.activity.pending_removal = Some(removal);
        if revoke.is_some() {
            self.activity.begin_grant_request();
        }
        self.load_connection(
            match removal {
                Removal::Disconnect => Interaction::UserInitiated,
                Removal::Reconnect => Interaction::Silent,
            },
            tx,
        );
        if let Some(grant) = revoke
            && !Self::background(
                self.handle.clone(),
                move || grant.revoke(),
                Self::revocation_finished,
            )
        {
            self.revocation_finished(false, tx);
        }
    }

    fn revocation_finished(&mut self, confirmed: bool, tx: &mut Tx) {
        self.activity.finish_grant_request(confirmed);
        tx.instant();
    }

    pub fn dismiss_revocation(&mut self, tx: &mut Tx) {
        self.activity.unconfirmed = false;
        self.retry_warning(tx);
    }

    pub fn retry_warning(&mut self, tx: &mut Tx) {
        self.activity.save_revocation_warning();
        let focus = if self.activity.warning_error.is_some() {
            "retry-warning"
        } else {
            self.activity.focus()
        };
        tx.focus(focus, tx.focus_visible());
        tx.instant();
    }

    pub fn disconnect(&mut self, tx: &mut Tx) {
        self.end_connection(Removal::Disconnect, tx);
    }

    pub fn open_thread(&mut self, machine: &str, id: &str, tx: &mut Tx) {
        let target = (machine.to_owned(), id.to_owned());
        let launcher = self.activity.launcher.clone();
        if !self.activity_task(
            move |_| launcher.handler(),
            move |app, handler, tx| {
                app.activity.update_direct_link(handler);
                app.launch_thread(&target.0, &target.1, true, tx);
            },
        ) {
            self.launch_thread(machine, id, false, tx);
        }
    }

    fn launch_thread(&mut self, machine: &str, id: &str, verified: bool, tx: &mut Tx) {
        let Screen::Connected(connection) = &mut self.activity.screen else {
            return;
        };
        tx.instant();
        if connection.expired(tx) {
            return self.end_connection(Removal::Reconnect, tx);
        }
        if !connection.direct_link {
            return;
        }
        let Some((label, thread)) = connection.thread(
            machine,
            id,
            tx.unix_ms(),
            self.activity.inactive.filter,
            self.activity.view,
        ) else {
            return;
        };
        connection.rejected = if verified && self.activity.launcher.open(&thread.route()) {
            None
        } else {
            tx.announce(crate::view::rejection(label, thread), LiveRegion::Assertive);
            Some((machine.to_owned(), id.to_owned()))
        };
    }

    pub fn dismiss_rejection(&mut self, tx: &mut Tx) -> bool {
        let Screen::Connected(connection) = &mut self.activity.screen else {
            return false;
        };
        let dismissed = connection.rejected.take().is_some();
        if dismissed {
            tx.instant();
        }
        dismissed
    }

    fn show_activity(&mut self, screen: Screen, tx: &mut Tx) {
        self.activity.screen = screen;
        if self.page == Page::Activity
            && !matches!(tx.focused(), Some("activity" | "home" | "tools"))
        {
            tx.focus(self.activity.focus(), tx.focus_visible());
        }
        tx.instant();
    }

    fn activity_task<T: Send + 'static>(
        &self,
        work: impl FnOnce(Weak<()>) -> T + Send + 'static,
        finish: impl FnOnce(&mut Self, T, &mut Tx) + Send + 'static,
    ) -> bool {
        let attempt = Arc::downgrade(&self.activity.attempt);
        let guard = attempt.clone();
        Self::background(
            self.handle.clone(),
            move || work(attempt),
            move |app, result, tx| {
                if guard.strong_count() > 0 {
                    finish(app, result, tx);
                }
            },
        )
    }

    fn background<T: Send + 'static>(
        handle: Option<AppHandle<Self>>,
        work: impl FnOnce() -> T + Send + 'static,
        finish: impl FnOnce(&mut Self, T, &mut Tx) + Send + 'static,
    ) -> bool {
        let Some(handle) = handle else {
            return false;
        };
        thread::Builder::new()
            .name("box-t3".into())
            .spawn(move || {
                let result = work();
                handle.update(move |app, tx| finish(app, result, tx));
            })
            .is_ok()
    }

    pub fn authorize(&mut self, tx: &mut Tx) {
        let Some(server) = self.activity.server.clone() else {
            return;
        };
        self.activity.error = None;
        let deadline = tx.clock() + 300.;
        tx.wake_at_key(TIMER, deadline);
        self.show_activity(Screen::Waiting(deadline), tx);
        let name = self.activity.name();
        if !self.activity_task(move |_| server.prepare(name), Self::open_approval) {
            self.stop_approval(Some(UNAVAILABLE), tx);
        }
    }

    fn open_approval(&mut self, approval: Option<oauth::Approval>, tx: &mut Tx) {
        if self.poll_activity(tx.clock(), tx) {
            return;
        }
        let Some(approval) = approval else {
            return self.stop_approval(Some(UNAVAILABLE), tx);
        };
        let attempt = Arc::downgrade(&self.activity.attempt);
        if tx
            .open_url_redacted_then(&approval.url, move |app: &mut Self, result, tx| {
                if attempt.strong_count() > 0 && result.is_err() {
                    app.stop_approval(Some(BROWSER), tx);
                }
            })
            .is_err()
        {
            return self.stop_approval(Some(BROWSER), tx);
        }
        if !self.activity_task(move |attempt| approval.wait(attempt), Self::decided) {
            self.stop_approval(Some(UNAVAILABLE), tx);
        }
    }

    fn decided(&mut self, decision: Option<oauth::Decision>, tx: &mut Tx) {
        if self.poll_activity(tx.clock(), tx) {
            return;
        }
        match decision {
            Some(oauth::Decision::Denied) => {
                self.stop_approval(Some("Access was denied in T3 Code."), tx)
            }
            Some(oauth::Decision::Approved(exchange)) => {
                self.activity.attempt = Arc::new(());
                tx.cancel_wake(TIMER);
                self.show_activity(Screen::Busy, tx);
                let store = self.activity.store.clone();
                self.activity.begin_grant_request();
                if !self.activity_task(move |_| exchange.redeem(&store), Self::redeemed) {
                    self.activity.finish_grant_request(true);
                    self.stop_approval(Some(UNAVAILABLE), tx);
                }
            }
            _ => self.stop_approval(Some(UNAVAILABLE), tx),
        }
    }

    fn redeemed(&mut self, result: oauth::Redemption, tx: &mut Tx) {
        use oauth::Redemption;
        let confirmed = !matches!(
            result,
            Redemption::Unconfirmed | Redemption::Unsaved { revoked: false }
        );
        self.activity.finish_grant_request(confirmed);
        match result {
            Redemption::Saved(grant) => {
                self.restored(Ok(Access::Active(grant)), Some(Saved::default()), tx)
            }
            Redemption::Unsaved { .. } => self.show_activity(Screen::Locked, tx),
            Redemption::Unconfirmed | Redemption::Rejected => {
                self.stop_approval(Some(UNAVAILABLE), tx)
            }
        }
    }

    fn stop_approval(&mut self, error: Option<&'static str>, tx: &mut Tx) {
        self.activity.attempt = Arc::new(());
        self.activity.error = error;
        tx.cancel_wake(TIMER);
        self.show_activity(Screen::Form, tx);
    }

    pub fn cancel_approval(&mut self, tx: &mut Tx) {
        if matches!(self.activity.screen, Screen::Waiting(_)) {
            self.stop_approval(None, tx);
        }
    }

    pub fn poll_activity(&mut self, now: f64, tx: &mut Tx) -> bool {
        if let Screen::Waiting(deadline) = self.activity.screen
            && now >= deadline
        {
            self.stop_approval(Some("Approval timed out. Try again."), tx);
            return true;
        }
        self.check_activity(now, false, tx)
    }
}
