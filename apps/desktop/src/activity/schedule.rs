use super::{
    BoxApp, Removal, Screen, TIMER,
    check::{self, Error, Target},
    oauth::{self, Grant},
};
use box_core::activity::{Failure, Link, Machine, MainThread, next_change};
use rune::{AppHandle, Tx, WakeKey};
use std::{
    collections::HashMap,
    sync::{Arc, Weak},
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
        workers: &mut HashMap<String, Weak<()>>,
    ) {
        let link = self.machine.link();
        if !link.reachable() || self.reading.is_some() || workers.contains_key(&self.id) {
            return;
        }
        let worker = Arc::new(());
        workers.insert(self.id.clone(), Arc::downgrade(&worker));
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
                drop(worker);
                (attempt, result)
            },
            |app, (attempt, result), tx| {
                if let Some(active) = attempt.upgrade() {
                    app.activity_checked(&active, result, tx);
                }
            },
        ) {
            self.reading = Some(read);
        } else {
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

pub struct Connection {
    pub grant: Grant,
    pub manage: bool,
    pub direct_link: bool,
    pub rejected: Option<(String, String)>,
    expires: f64,
    next_check: f64,
    next_change: Option<i64>,
    discovering: bool,
    sources: Vec<Source>,
    workers: HashMap<String, Weak<()>>,
}

impl Connection {
    pub(super) fn new(grant: Grant, now: f64) -> Self {
        Self {
            expires: now + grant.expires.saturating_sub(oauth::now()) as f64,
            grant,
            manage: false,
            direct_link: false,
            rejected: None,
            next_check: now,
            next_change: None,
            discovering: false,
            sources: vec![Source::new(Target::local(""))],
            workers: HashMap::new(),
        }
    }

    pub fn machines(&self) -> impl Iterator<Item = &Machine> {
        self.sources.iter().map(|source| &source.machine)
    }

    pub(super) fn thread(&self, machine: &str, id: &str, now: i64) -> Option<(&str, &MainThread)> {
        let source = self.sources.iter().find(|s| s.id == machine)?;
        let thread = source
            .machine
            .threads(now)
            .iter()
            .find(|thread| thread.id == id && thread.visible(now))?;
        Some((&source.machine.label, thread))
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

    fn publish(&mut self, tx: &mut Tx, change: impl FnOnce(&mut Self)) {
        let now = tx.unix_ms();
        let previous = self.next_change.map_or(now, |at| now.min(at - 1));
        self.update_board(tx, previous, change);
        if let Some((machine, id)) = &self.rejected
            && self.thread(machine, id, now).is_none()
        {
            self.rejected = None;
        }
        self.next_change = next_change(self.machines(), now);
        if let Some(at) = self.next_change {
            tx.wake_at_unix_key(CHANGE_TIMER, at);
        } else {
            tx.cancel_wake(CHANGE_TIMER);
        }
        self.schedule(tx);
        tx.instant();
    }

    fn advance(&mut self, now: f64, tx: &mut Tx) -> bool {
        let wall = tx.unix_ms();
        if !self.next_change.is_some_and(|at| wall >= at)
            && !self.sources.iter().any(|s| s.timed_out(now))
        {
            return false;
        }
        self.publish(tx, |connection| {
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

    fn replace_sources(&mut self, targets: Vec<Target>, now: i64) {
        let mut previous: HashMap<_, _> = self
            .sources
            .drain(..)
            .map(|source| (source.id.clone(), source))
            .collect();
        for target in targets {
            let link = target.link;
            let mut source = match previous.remove(&target.id) {
                Some(mut source)
                    if (source.machine.link() == Link::Local) == (link == Link::Local) =>
                {
                    source.machine.label = target.label;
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
        let changed = connection.advance(now, tx);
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

    fn discovered(&mut self, result: Result<Vec<Target>, Error>, tx: &mut Tx) {
        let name = self.activity.name();
        let Screen::Connected(connection) = &mut self.activity.screen else {
            return;
        };
        if connection.expired(tx.clock()) || matches!(result, Err(Error::Unauthorized)) {
            return self.end_connection(Removal::Reconnect, tx);
        }
        connection.discovering = false;
        connection.advance(tx.clock(), tx);
        let Ok(targets) = result else {
            return connection.publish(tx, Connection::unavailable);
        };
        let now = tx.unix_ms();
        let deadline = tx.clock() + READ_TIMEOUT;
        connection.publish(tx, |connection| {
            connection.replace_sources(targets, now);
            connection
                .workers
                .retain(|_, worker| worker.strong_count() > 0);
            for source in &mut connection.sources {
                source.check(
                    self.handle.clone(),
                    name,
                    &connection.grant,
                    deadline,
                    &mut connection.workers,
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
        connection.advance(tx.clock(), tx);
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
            Err(Error::ServerUnavailable(failure)) => connection.publish(tx, |connection| {
                connection.unavailable();
                connection.sources[index].machine.fail(failure);
            }),
            Err(Error::Failed(failure)) => connection.publish(tx, |connection| {
                connection.sources[index].fail(failure);
            }),
            Ok(threads) => connection.publish(tx, |connection| {
                let source = &mut connection.sources[index];
                source.reading = None;
                source.machine.complete(now, threads);
            }),
        }
    }
}
