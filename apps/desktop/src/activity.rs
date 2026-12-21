mod check;
mod http;
mod inactive;
mod launch;
mod oauth;
mod store;

use crate::{BoxApp, Page};
use box_core::activity::{
    Card, Failure, Inactive, Machine, MainThread, Status, board, list, next_change,
};
use inactive::InactiveThreads;
pub use launch::Launcher;
use rune::{AppHandle, Chord, ChordKey, ChordMod, KeyEvent, LiveRegion, Tx, WakeKey, prefs::Prefs};
use rune_base64::URL_SAFE_NO_PAD;
use rune_http::{Scheme, Url};
use std::{
    collections::HashSet,
    net::IpAddr,
    sync::{Arc, Weak},
    thread,
};
pub use store::Credentials;
use store::{Access, Removal, Store};

const TIMER: WakeKey = WakeKey::new(4);
const VISIBILITY: WakeKey = WakeKey::new(5);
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

pub struct Connection {
    pub grant: oauth::Grant,
    pub manage: bool,
    pub this_mac: Machine,
    pub linked: Vec<Machine>,
    pub remembered: Option<String>,
    pub direct_link: bool,
    pub rejected: Option<(String, String)>,
    expires: f64,
    next_check: f64,
    changes_at: Option<i64>,
}

pub fn entry_key(thread: &MainThread) -> String {
    let machine = URL_SAFE_NO_PAD.encode(thread.machine.as_bytes());
    let id = URL_SAFE_NO_PAD.encode(thread.id.as_bytes());
    format!("thread-{machine}.{id}")
}

#[derive(PartialEq)]
struct Entry {
    key: String,
    status: Status,
    last_known: bool,
}

impl Connection {
    pub fn machines(&self) -> impl Iterator<Item = &Machine> {
        std::iter::once(&self.this_mac).chain(&self.linked)
    }

    fn order(&self, view: View, at: i64, inactive: Inactive) -> Vec<Entry> {
        let columns = board(self.machines(), at, inactive);
        let entry = |card: &Card| Entry {
            key: entry_key(card.thread),
            status: card.thread.status,
            last_known: card.last_known.is_some(),
        };
        match view {
            View::Kanban => columns
                .iter()
                .flat_map(|column| &column.cards)
                .map(entry)
                .collect(),
            View::List => list(&columns).map(entry).collect(),
        }
    }

    fn update(
        &mut self,
        view: View,
        inactive: Inactive,
        tx: &mut Tx,
        change: impl FnOnce(&mut Self),
    ) {
        let now = tx.unix_ms();
        let previous = tx.focus_within("main-threads").then(|| {
            let at = self.changes_at.map_or(now, |at| now.min(at - 1));
            self.order(view, at, inactive)
        });
        change(self);
        self.changes_at = next_change(self.machines(), now, inactive);
        if let Some(at) = self.changes_at {
            tx.wake_at_unix_key(VISIBILITY, at);
        } else {
            tx.cancel_wake(VISIBILITY);
        }
        if let Some(order) = previous
            && let Some(index) = order
                .iter()
                .position(|entry| Some(entry.key.as_str()) == tx.focused())
        {
            let current = self.order(view, now, inactive);
            if current.get(..=index) == Some(&order[..=index]) {
                return;
            }
            let present: HashSet<_> = current.into_iter().map(|entry| entry.key).collect();
            let target = order[index..]
                .iter()
                .chain(order[..index].iter().rev())
                .find(|entry| present.contains(&entry.key))
                .map_or(view.key(), |entry| &entry.key);
            tx.focus(target, tx.focus_visible());
            tx.scroll_into_view(target);
        }
    }
}

pub struct Activity {
    pub screen: Screen,
    pub inactive: InactiveThreads,
    pub view: View,
    pub view_unsaved: bool,
    pub server: Option<Server>,
    pub error: Option<&'static str>,
    attempt: Arc<()>,
    store: Store,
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
            server: None,
            error: None,
            attempt: Arc::new(()),
            store: Store {
                name,
                service,
                credentials,
            },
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

    pub fn set_view(&mut self, view: View, tx: &mut Tx) {
        if self.view != view || self.view_unsaved {
            self.view = view;
            self.view_unsaved =
                self.prefs.set(VIEW, view.label()).is_err() || !self.prefs.is_persistent();
        }
        let target = tx
            .focused()
            .filter(|_| tx.focus_within("main-threads"))
            .unwrap_or(view.key())
            .to_owned();
        tx.focus(&target, tx.focus_visible());
        tx.scroll_into_view(target);
        tx.instant();
    }

    fn update_direct_link(&mut self, handler: Option<String>) -> bool {
        let direct_link = handler.as_deref() == Some(launch::T3_CODE);
        if let Screen::Connected(connection) = &mut self.screen {
            connection.direct_link = direct_link;
            if !direct_link {
                connection.rejected = None;
            }
        }
        direct_link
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
        let store = self.activity.store.clone();
        let pending = self.activity.pending_removal;
        let recorded = pending.is_none_or(|removal| {
            self.activity
                .prefs
                .set(KEEP_SERVER, &(removal == Removal::Reconnect))
                .is_ok()
                && self.activity.prefs.is_persistent()
        });
        self.show_activity(Screen::Busy, tx);
        if !self.activity_task(
            move |_| store.load(pending),
            move |app, result, tx| {
                if result.is_err() && !recorded {
                    return app.show_activity(Screen::CleanupFailed, tx);
                }
                if pending.is_some() && result.is_ok() {
                    if app.activity.prefs.remove(KEEP_SERVER).is_err() {
                        return app.show_activity(Screen::CleanupFailed, tx);
                    }
                    app.activity.pending_removal = None;
                }
                app.restored(result, tx);
            },
        ) {
            self.show_activity(
                if recorded {
                    Screen::Locked
                } else {
                    Screen::CleanupFailed
                },
                tx,
            );
        }
    }

    fn restored(&mut self, result: Result<Access, ()>, tx: &mut Tx) {
        self.activity.error = None;
        self.activity.reconnect = matches!(result, Ok(Access::Reconnect(_)));
        match result {
            Err(()) => self.show_activity(Screen::Locked, tx),
            Ok(Access::None) => self.show_activity(Screen::Picker, tx),
            Ok(Access::Reconnect(server)) => {
                self.activity.server = Some(server);
                self.show_activity(Screen::Form, tx);
            }
            Ok(Access::Active(grant)) => {
                self.activity.server = None;
                let expires = tx.clock() + grant.expires.saturating_sub(oauth::now()) as f64;
                self.show_activity(
                    Screen::Connected(Box::new(Connection {
                        grant,
                        manage: false,
                        this_mac: Machine::new("This Mac"),
                        linked: Vec::new(),
                        remembered: None,
                        direct_link: false,
                        rejected: None,
                        expires,
                        next_check: tx.clock(),
                        changes_at: None,
                    })),
                    tx,
                );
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

    pub fn refresh(&mut self, tx: &mut Tx) {
        if let Screen::Connected(connection) = &mut self.activity.screen
            && connection.next_check.is_finite()
        {
            connection.next_check = tx.clock();
            self.poll_activity(tx.clock(), tx);
        }
    }

    fn end_connection(&mut self, removal: Removal, tx: &mut Tx) {
        let Screen::Connected(connection) = &self.activity.screen else {
            return;
        };
        let revoke = (removal == Removal::Disconnect).then(|| connection.grant.clone());
        self.activity.attempt = Arc::new(());
        tx.cancel_wake(TIMER);
        tx.cancel_wake(VISIBILITY);
        self.activity.pending_removal = Some(removal);
        if revoke.is_some() {
            self.activity.begin_grant_request();
        }
        self.restore_connection(tx);
        if let Some(grant) = revoke
            && !self.background(move || grant.revoke(), Self::revocation_finished)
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
        let Screen::Connected(connection) = &self.activity.screen else {
            return;
        };
        let Some((name, thread)) = connection.machines().find_map(|source| {
            let thread = source
                .threads()
                .iter()
                .find(|thread| thread.machine == machine && thread.id == id)?;
            Some((&source.name, thread))
        }) else {
            return;
        };
        let route = thread.route();
        let rejection = (
            (thread.machine.clone(), thread.id.clone()),
            crate::view::rejection(name, thread),
        );
        let unstarted = connection.direct_link.then(|| rejection.clone());
        let launcher = self.activity.launcher.clone();
        let check = launcher.clone();
        if !self.activity_task(
            move |_| check.handler(),
            move |app, handler, tx| {
                if app.activity.update_direct_link(handler) {
                    app.launched((!launcher.open(&route)).then_some(rejection), tx);
                }
                tx.instant();
            },
        ) {
            self.launched(unstarted, tx);
        }
    }

    fn launched(&mut self, rejection: Option<((String, String), String)>, tx: &mut Tx) {
        let Screen::Connected(connection) = &mut self.activity.screen else {
            return;
        };
        connection.rejected = rejection.map(|(entry, message)| {
            tx.announce(message, LiveRegion::Assertive);
            entry
        });
        tx.instant();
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

    fn activity_checked(&mut self, read: check::Read, tx: &mut Tx) {
        let Screen::Connected(connection) = &mut self.activity.screen else {
            return;
        };
        let view = self.activity.view;
        let inactive = self.activity.inactive.filter;
        let now = tx.unix_ms();
        match read {
            check::Read::Unauthorized => return self.end_connection(Removal::Reconnect, tx),
            check::Read::Complete(threads) => {
                connection.update(view, inactive, tx, |c| c.this_mac.complete(now, threads))
            }
            check::Read::Failed(failure) => {
                connection.update(view, inactive, tx, |c| c.this_mac.fail(failure))
            }
        }
        connection.next_check = tx.clock() + 30.;
        tx.wake_at_key(TIMER, connection.next_check.min(connection.expires));
        tx.instant();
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
        self.background(
            move || work(attempt),
            move |app, result, tx| {
                if guard.strong_count() > 0 {
                    finish(app, result, tx);
                }
            },
        )
    }

    fn background<T: Send + 'static>(
        &self,
        work: impl FnOnce() -> T + Send + 'static,
        finish: impl FnOnce(&mut Self, T, &mut Tx) + Send + 'static,
    ) -> bool {
        let Some(handle) = self.handle.clone() else {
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
            Redemption::Saved(grant) => self.restored(Ok(Access::Active(grant)), tx),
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
        if let Screen::Connected(connection) = &mut self.activity.screen {
            if now >= connection.expires || oauth::now() >= connection.grant.expires {
                self.end_connection(Removal::Reconnect, tx);
                return true;
            }
            let changed = connection.changes_at.is_some_and(|at| tx.unix_ms() >= at);
            if changed {
                connection.update(
                    self.activity.view,
                    self.activity.inactive.filter,
                    tx,
                    |_| {},
                );
            }
            if now >= connection.next_check {
                connection.next_check = f64::INFINITY;
                tx.wake_at_key(TIMER, connection.expires);
                let grant = connection.grant.clone();
                let name = self.activity.name();
                let launcher = self.activity.launcher.clone();
                if !self.activity_task(
                    move |attempt| (check::this_mac(name, &grant, &attempt), launcher.handler()),
                    |app, (read, handler), tx| {
                        app.activity.update_direct_link(handler);
                        app.activity_checked(read, tx);
                    },
                ) {
                    self.activity_checked(check::Read::Failed(Failure::Unavailable), tx);
                }
            }
            return changed;
        }
        false
    }
}
