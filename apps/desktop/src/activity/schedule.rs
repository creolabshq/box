use super::{
    BoxApp, Removal, Screen, TIMER, View,
    check::{self, Discovery, Error, Target},
    entry_key,
    oauth::{self, Grant},
};
use box_core::activity::{
    Card, Failure, Inactive, Link, Machine, MainThread, Status, board, list, next_change,
};
use rune::{AppHandle, Tx, WakeKey};
use std::{
    collections::{HashMap, HashSet},
    sync::Arc,
};

pub(super) const CHANGE_TIMER: WakeKey = WakeKey::new(5);
const CHECK_INTERVAL: f64 = 30.;
const READ_TIMEOUT: f64 = 45.;

struct Reading {
    deadline: f64,
    active: Arc<()>,
}

struct Source {
    id: String,
    machine: Machine,
    reading: Option<Reading>,
}

impl Source {
    fn new(target: Target) -> Self {
        Self {
            id: target.id,
            machine: Machine::new(target.label),
            reading: None,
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
        if !link.reachable() || !workers.insert(self.id.clone()) {
            return;
        }
        let id = self.id.clone();
        let grant = grant.clone();
        let read = Reading {
            deadline,
            active: Arc::new(()),
        };
        let attempt = Arc::downgrade(&read.active);
        if BoxApp::background(
            handle,
            move || {
                let result = check::read(name, &grant, &id, link != Link::Local, &attempt);
                (id, attempt, result)
            },
            |app, (id, attempt, result), tx| {
                app.activity.workers.remove(&id);
                if let Some(active) = attempt.upgrade() {
                    app.activity_checked(&active, result, tx);
                }
            },
        ) {
            self.reading = Some(read);
        } else {
            workers.remove(&self.id);
            self.fail(Failure::Unavailable);
        }
    }

    fn timed_out(&self, now: f64) -> bool {
        self.reading
            .as_ref()
            .is_some_and(|read| now >= read.deadline)
    }

    fn fail(&mut self, failure: Failure) {
        self.reading = None;
        self.machine.fail(failure);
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
    expires: f64,
    next_check: f64,
    next_change: Option<i64>,
    discovering: bool,
    sources: Vec<Source>,
}

impl Connection {
    pub(super) fn new(grant: Grant, now: f64) -> Self {
        Self {
            expires: now + grant.expires.saturating_sub(oauth::now()) as f64,
            grant,
            manage: false,
            remembered: None,
            direct_link: false,
            rejected: None,
            links_unavailable: false,
            next_check: now,
            next_change: None,
            discovering: false,
            sources: vec![Source::new(Target::local(""))],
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

    pub(super) fn expired(&self, now: f64) -> bool {
        now >= self.expires || oauth::now() >= self.grant.expires
    }

    fn schedule(&self, tx: &mut Tx) {
        let deadline = self
            .sources
            .iter()
            .filter_map(|s| s.reading.as_ref().map(|r| r.deadline))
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
        let previous = tx.focus_within("main-threads").then(|| {
            let at = self.next_change.map_or(now, |at| now.min(at - 1));
            self.order(view, at, inactive)
        });
        change(self);
        if let Some((machine, id)) = &self.rejected
            && self.thread(machine, id, now, inactive).is_none()
        {
            self.rejected = None;
        }
        self.next_change = next_change(self.machines(), now, inactive);
        if let Some(at) = self.next_change {
            tx.wake_at_unix_key(CHANGE_TIMER, at);
        } else {
            tx.cancel_wake(CHANGE_TIMER);
        }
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

    fn advance(&mut self, now: f64, view: View, inactive: Inactive, tx: &mut Tx) -> bool {
        let wall = tx.unix_ms();
        if !self.next_change.is_some_and(|at| wall >= at)
            && !self.sources.iter().any(|s| s.timed_out(now))
        {
            return false;
        }
        self.publish(view, inactive, tx, |connection| {
            for source in &mut connection.sources {
                source.machine.expire(wall);
                if !source.machine.link().reachable() {
                    source.reading = None;
                } else if source.timed_out(now) {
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
            self.sources.retain(|s| s.id != discovery.local.id);
            self.sources[0] = Source::new(discovery.local);
        }
        self.sources[0].machine.set_link(Link::Local, now);
        self.links_unavailable = discovery.links.is_none();
        let Some(links) = discovery.links else {
            return;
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
                    source.machine.name = target.label;
                    source
                }
                _ => Source::new(target),
            };
            source.machine.set_link(link, now);
            if !source.machine.link().reachable() {
                source.reading = None;
            }
            self.sources.push(source);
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
        if connection.expired(now) {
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
        if connection.expired(tx.clock()) || matches!(result, Err(Error::Unauthorized)) {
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
        active: &Arc<()>,
        result: Result<Vec<MainThread>, Error>,
        tx: &mut Tx,
    ) {
        let Screen::Connected(connection) = &mut self.activity.screen else {
            return;
        };
        let view = self.activity.view;
        let inactive = self.activity.inactive.filter;
        connection.advance(tx.clock(), view, inactive, tx);
        let Some(index) = connection.sources.iter().position(|s| {
            s.reading
                .as_ref()
                .is_some_and(|read| Arc::ptr_eq(&read.active, active))
        }) else {
            return;
        };
        if connection.expired(tx.clock()) {
            return self.end_connection(Removal::Reconnect, tx);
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
                source.reading = None;
                source.machine.complete(now, threads);
            }),
        }
    }
}
