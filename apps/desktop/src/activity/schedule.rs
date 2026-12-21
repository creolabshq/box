use super::{
    BoxApp, Removal, Results, Saved, Screen, TIMER, View,
    check::{self, Discovery, Error, Links, Target},
    entry_key, machine_prefix,
    oauth::{self, Grant},
};
use box_core::activity::{
    Card, Failure, Inactive, Link, Machine, MainThread, State, Status, board, list, next_change,
};
use rune::{AppHandle, Tx, WakeKey};
use std::{
    collections::{HashMap, HashSet},
    sync::{Arc, Weak},
};

pub(super) const CHANGE_TIMER: WakeKey = WakeKey::new(5);
const CHECK_INTERVAL: f64 = 30.;
const READ_TIMEOUT: f64 = 45.;

enum Read {
    Idle,
    Queued,
    Running { deadline: f64, active: Arc<()> },
}

struct Source {
    id: String,
    machine: Machine,
    read: Read,
}

impl Source {
    fn new(target: Target) -> Self {
        Self {
            id: target.id,
            machine: Machine::new(target.label),
            read: Read::Idle,
        }
    }

    fn check(
        &mut self,
        handle: Option<AppHandle<BoxApp>>,
        name: &'static str,
        grant: &Grant,
        deadline: f64,
        workers: &mut HashSet<String>,
    ) {
        let link = self.machine.link();
        if !link.reachable() || matches!(self.read, Read::Running { .. }) {
            return;
        }
        if !workers.insert(self.id.clone()) {
            self.read = Read::Queued;
            return;
        }
        let id = self.id.clone();
        let grant = grant.clone();
        let active = Arc::new(());
        let attempt = Arc::downgrade(&active);
        if BoxApp::background(
            handle,
            move || {
                let result = check::read(name, &grant, &id, link != Link::Local, &attempt);
                (id, attempt, result)
            },
            |app, (id, attempt, result), tx| {
                app.activity.workers.remove(&id);
                app.activity_checked(&id, attempt, result, tx);
            },
        ) {
            self.read = Read::Running { deadline, active };
            self.machine.start_check();
        } else {
            workers.remove(&self.id);
            self.fail(Failure::Unavailable);
        }
    }

    fn deadline(&self) -> Option<f64> {
        match self.read {
            Read::Running { deadline, .. } => Some(deadline),
            _ => None,
        }
    }

    fn timed_out(&self, now: f64) -> bool {
        self.deadline().is_some_and(|at| now >= at)
    }

    fn fail(&mut self, failure: Failure) {
        self.read = Read::Idle;
        self.machine.fail(failure);
    }

    fn set_link(&mut self, link: Link, now: i64, unsaved: &mut HashSet<String>) {
        let previous = self.machine.link().expires();
        self.machine.set_link(link, now);
        if previous.is_some() && previous != self.machine.link().expires() {
            unsaved.insert(self.id.clone());
        }
        if !self.machine.link().reachable() {
            self.read = Read::Idle;
        }
    }
}

#[derive(PartialEq)]
struct Entry {
    key: String,
    status: Status,
    last_known: bool,
}

pub struct Connection {
    pub grant: Grant,
    pub manage: bool,
    pub remembered: Option<String>,
    pub direct_link: bool,
    pub rejected: Option<(String, String)>,
    pub links_unavailable: bool,
    unsaved: HashSet<String>,
    discard: HashSet<String>,
    retry_load: bool,
    pub storage_warning: Option<&'static str>,
    results: Results,
    expires: f64,
    next_check: f64,
    next_change: i64,
    discovering: bool,
    sources: Vec<Source>,
}

impl Connection {
    pub(super) fn new(grant: Grant, results: Results, saved: Option<Saved>, now: f64) -> Self {
        let retry_load = saved.is_none();
        let saved = saved.unwrap_or_default();
        let mut sources = vec![Source::new(Target::local(""))];
        for (id, machine) in saved.machines {
            let source = Source {
                id,
                machine,
                read: Read::Idle,
            };
            if source.machine.link() == Link::Local {
                sources[0] = source;
            } else {
                sources.push(source);
            }
        }
        Self {
            expires: now + grant.expires.saturating_sub(oauth::now()) as f64,
            next_change: oauth::expiry_ms(grant.expires),
            grant,
            manage: false,
            remembered: None,
            direct_link: false,
            rejected: None,
            links_unavailable: false,
            next_check: now,
            discovering: false,
            sources,
            results,
            unsaved: HashSet::new(),
            discard: saved.discard,
            retry_load,
            storage_warning: None,
        }
    }

    pub fn machines(&self) -> impl Iterator<Item = &Machine> {
        self.sources.iter().map(|source| &source.machine)
    }

    pub(super) fn thread(
        &self,
        machine: &str,
        id: &str,
        now: i64,
        inactive: Inactive,
    ) -> Option<(&str, &MainThread)> {
        let source = self.sources.iter().find(|s| s.id == machine)?;
        let thread = source
            .machine
            .threads(now)
            .iter()
            .find(|thread| thread.id == id && thread.visible(now, inactive))?;
        Some((&source.machine.name, thread))
    }

    pub(super) fn expired(&self, tx: &Tx) -> bool {
        tx.clock() >= self.expires || tx.unix_ms() >= oauth::expiry_ms(self.grant.expires)
    }

    fn schedule(&self, tx: &mut Tx) {
        let deadline = self
            .sources
            .iter()
            .filter_map(Source::deadline)
            .fold(self.next_check.min(self.expires), f64::min);
        tx.wake_at_key(TIMER, deadline);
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

    pub(super) fn publish(
        &mut self,
        view: View,
        inactive: Inactive,
        tx: &mut Tx,
        change: impl FnOnce(&mut Self),
    ) {
        let now = tx.unix_ms();
        let previous = tx
            .focus_within("main-threads")
            .then(|| self.order(view, now.min(self.next_change - 1), inactive));
        change(self);
        for source in &mut self.sources {
            if source.machine.link().expires().is_some_and(|at| at <= now) {
                source.set_link(Link::Expired, now, &mut self.unsaved);
            }
        }
        self.save_changes(now);
        if let Some((machine, id)) = &self.rejected
            && self.thread(machine, id, now, inactive).is_none()
        {
            self.rejected = None;
        }
        let expiry = oauth::expiry_ms(self.grant.expires);
        self.next_change =
            next_change(self.machines(), now, inactive).map_or(expiry, |at| at.min(expiry));
        tx.wake_at_unix_key(CHANGE_TIMER, self.next_change);
        self.schedule(tx);
        tx.instant();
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

    fn save_changes(&mut self, now: i64) {
        if self.retry_load {
            self.storage_warning = Some(
                "Box couldn’t verify saved activity. Removed activity may return if you quit. Allow access to Application Support and refresh before quitting.",
            );
            return;
        }
        if self.unsaved.is_empty() && self.discard.is_empty() {
            return;
        }
        let retrying = !self.discard.is_empty();
        self.unsaved.retain(|id| {
            let name = self.results.filename(&self.grant, id);
            if let Some(source) = self.sources.iter().find(|s| s.id == *id)
                && let State::Checked(at) | State::LastKnown(at) = source.machine.state(now)
            {
                if self
                    .results
                    .save(&self.grant, id, &source.machine, at)
                    .is_err()
                {
                    return true;
                }
                self.discard.remove(&name);
            } else {
                self.remembered
                    .take_if(|key| key.starts_with(&machine_prefix(id)));
                self.discard.insert(name);
            }
            false
        });
        self.storage_warning = if (retrying || !self.discard.is_empty())
            && self.results.cleanup(&mut self.discard).is_err()
        {
            Some(
                "Box couldn’t record the cleanup. Removed activity may return if you quit. Allow writes to Application Support and refresh before quitting.",
            )
        } else if !self.unsaved.is_empty() || !self.discard.is_empty() {
            Some(
                "Box couldn’t update saved activity on this Mac. Check that Box can write to Application Support.",
            )
        } else {
            None
        };
    }

    fn advance(&mut self, now: f64, view: View, inactive: Inactive, tx: &mut Tx) -> bool {
        let wall = tx.unix_ms();
        if wall < self.next_change && !self.sources.iter().any(|s| s.timed_out(now)) {
            return false;
        }
        self.publish(view, inactive, tx, |connection| {
            for source in &mut connection.sources {
                if source.timed_out(now) {
                    source.fail(Failure::Incomplete);
                }
            }
        });
        true
    }

    fn unavailable(&mut self) {
        for source in &mut self.sources {
            source.fail(Failure::Unavailable);
        }
    }

    fn replace_sources(&mut self, discovery: Discovery, now: i64) {
        if self.sources[0].id != discovery.local.id {
            if let Some(i) = self.sources.iter().position(|s| s.id == discovery.local.id) {
                self.unsaved.insert(self.sources.remove(i).id);
            }
            if !self.sources[0].id.is_empty() {
                self.unsaved.insert(self.sources[0].id.clone());
            }
            self.sources[0] = Source::new(discovery.local);
        }
        self.sources[0].machine.set_link(Link::Local, now);
        self.links_unavailable = matches!(discovery.links, Links::Incomplete { .. });
        let links = match discovery.links {
            Links::Complete(links) => links,
            Links::Incomplete { expired } => {
                for source in &mut self.sources[1..] {
                    if expired.contains(&source.id) {
                        source.set_link(Link::Expired, now, &mut self.unsaved);
                    }
                }
                return;
            }
        };
        let mut previous: HashMap<_, _> = self
            .sources
            .drain(1..)
            .map(|source| (source.id.clone(), source))
            .collect();
        for target in links {
            let link = target.link;
            let mut source = match previous.remove(&target.id) {
                Some(mut source) => {
                    if link.expires() < source.machine.link().expires() {
                        self.discard
                            .insert(self.results.filename(&self.grant, &source.id));
                    }
                    if source.machine.name != target.label {
                        self.unsaved.insert(source.id.clone());
                    }
                    source.machine.name = target.label;
                    source
                }
                _ => Source::new(target),
            };
            source.set_link(link, now, &mut self.unsaved);
            self.sources.push(source);
        }
        self.unsaved.extend(previous.into_keys());
        if self.retry_load
            && let Ok(saved) = self.results.load(&self.grant, now)
        {
            self.retry_load = false;
            self.storage_warning = None;
            self.discard.extend(saved.discard);
            for (id, machine) in saved.machines {
                let permitted = self.sources.iter().any(|source| {
                    let link = source.machine.link();
                    source.id == id
                        && match (link, machine.link()) {
                            (Link::Local, Link::Local) => true,
                            (a, b) => a
                                .expires()
                                .zip(b.expires())
                                .is_some_and(|(new, old)| new >= old),
                        }
                });
                if !permitted {
                    self.discard.insert(self.results.filename(&self.grant, &id));
                }
            }
        }
    }
}

impl BoxApp {
    pub fn refresh(&mut self, tx: &mut Tx) {
        self.check_activity(tx.clock(), true, tx);
    }

    pub(super) fn check_activity(&mut self, now: f64, manual: bool, tx: &mut Tx) -> bool {
        let Screen::Connected(connection) = &mut self.activity.screen else {
            return false;
        };
        if connection.expired(tx) {
            self.end_connection(Removal::Reconnect, tx);
            return true;
        }
        let changed =
            connection.advance(now, self.activity.view, self.activity.inactive.filter, tx);
        let due = now >= connection.next_check;
        if due {
            connection.next_check = now + CHECK_INTERVAL;
            connection.schedule(tx);
        }
        if (manual || due) && !connection.discovering {
            connection.discovering = true;
            let grant = connection.grant.clone();
            let name = self.activity.name();
            let launcher = self.activity.launcher.clone();
            if !self.activity_task(
                move |attempt| (check::discover(name, &grant, &attempt), launcher.handler()),
                |app, (result, handler), tx| {
                    app.activity.update_direct_link(handler);
                    app.discovered(result, tx);
                },
            ) {
                self.discovered(Err(Error::Failed(Failure::Unavailable)), tx);
            }
        }
        changed
    }

    fn discovered(&mut self, result: Result<Discovery, Error>, tx: &mut Tx) {
        let name = self.activity.name();
        let Screen::Connected(connection) = &mut self.activity.screen else {
            return;
        };
        if connection.expired(tx) || matches!(result, Err(Error::Unauthorized)) {
            return self.end_connection(Removal::Reconnect, tx);
        }
        connection.discovering = false;
        let view = self.activity.view;
        let inactive = self.activity.inactive.filter;
        connection.advance(tx.clock(), view, inactive, tx);
        let Ok(discovery) = result else {
            return connection.publish(view, inactive, tx, Connection::unavailable);
        };
        let now = tx.unix_ms();
        let deadline = tx.clock() + READ_TIMEOUT;
        connection.publish(view, inactive, tx, |connection| {
            connection.replace_sources(discovery, now);
            for source in &mut connection.sources {
                if connection.links_unavailable && source.machine.link() != Link::Local {
                    source.fail(Failure::Unavailable);
                    continue;
                }
                source.check(
                    self.handle.clone(),
                    name,
                    &connection.grant,
                    deadline,
                    &mut self.activity.workers,
                );
            }
        });
    }

    fn activity_checked(
        &mut self,
        id: &str,
        attempt: Weak<()>,
        result: Result<Vec<MainThread>, Error>,
        tx: &mut Tx,
    ) {
        let name = self.activity.name();
        let Screen::Connected(connection) = &mut self.activity.screen else {
            return;
        };
        if connection.expired(tx) {
            return self.end_connection(Removal::Reconnect, tx);
        }
        let view = self.activity.view;
        let inactive = self.activity.inactive.filter;
        connection.advance(tx.clock(), view, inactive, tx);
        let Some(index) = connection.sources.iter().position(|s| s.id == id) else {
            return;
        };
        match &connection.sources[index].read {
            Read::Queued => {
                let deadline = tx.clock() + READ_TIMEOUT;
                return connection.publish(view, inactive, tx, |connection| {
                    connection.sources[index].check(
                        self.handle.clone(),
                        name,
                        &connection.grant,
                        deadline,
                        &mut self.activity.workers,
                    );
                });
            }
            Read::Running { active, .. } if attempt.ptr_eq(&Arc::downgrade(active)) => {}
            _ => return,
        }
        let now = tx.unix_ms();
        match result {
            Err(Error::Unauthorized) => self.end_connection(Removal::Reconnect, tx),
            Err(Error::ServerUnavailable(failure)) => {
                connection.publish(view, inactive, tx, |connection| {
                    connection.unavailable();
                    connection.sources[index].machine.fail(failure);
                })
            }
            Err(Error::Failed(failure)) => connection.publish(view, inactive, tx, |connection| {
                connection.sources[index].fail(failure);
            }),
            Ok(threads) => connection.publish(view, inactive, tx, |connection| {
                let source = &mut connection.sources[index];
                source.read = Read::Idle;
                source.machine.complete(now, threads);
                connection.unsaved.insert(source.id.clone());
            }),
        }
    }
}
