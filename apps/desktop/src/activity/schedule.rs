use super::{
    BoxApp, Removal, Results, Saved, Screen, TIMER, View,
    check::{self, Discovery, Error, Links, Target},
    entry_key, machine_prefix,
    oauth::{self, Grant},
};
use box_core::activity::{
    Card, Column, Failure, Inactive, Lane, Link, Machine, MainThread, State, Status, board, list,
    next_change,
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

    fn checked_at(&self, now: i64) -> Option<i64> {
        match self.machine.state(now) {
            State::Checked(at) | State::LastKnown(at) => Some(at),
            _ => None,
        }
    }

    fn permits(&self, saved: Link) -> bool {
        match (self.machine.link(), saved) {
            (Link::Local, Link::Local) => true,
            (current, saved) => current
                .expires()
                .zip(saved.expires())
                .is_some_and(|(until, old)| until >= old),
        }
    }

    fn set_link(&mut self, link: Link, now: i64, unsaved: &mut HashSet<String>) {
        let previous = self.machine.link();
        self.machine.set_link(link, now);
        let current = self.machine.link();
        if (current == Link::Expired && previous != current)
            || (previous.expires() != current.expires() && self.checked_at(now).is_some())
        {
            unsaved.insert(self.id.clone());
        }
        if !current.reachable() {
            self.read = Read::Idle;
        }
    }
}

#[derive(PartialEq)]
struct Entry {
    key: String,
    lane: Lane,
    grouped: bool,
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
    cleanup_pending: bool,
    unreadable: Option<HashSet<String>>,
    links_known: bool,
    pub storage_warning: Option<&'static str>,
    results: Results,
    expires: f64,
    next_check: f64,
    next_change: i64,
    discovering: bool,
    sources: Vec<Source>,
}

impl Connection {
    pub(super) fn new(grant: Grant, results: Results, now: f64) -> Self {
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
            sources: vec![Source::new(Target::local(""))],
            results,
            unsaved: HashSet::new(),
            discard: HashSet::new(),
            cleanup_pending: false,
            unreadable: None,
            links_known: false,
            storage_warning: None,
        }
    }

    fn needs_restore(&self) -> bool {
        self.unreadable
            .as_ref()
            .is_none_or(|names| !names.is_empty())
    }

    fn restore_results(&mut self, saved: Saved, now: i64) {
        self.unreadable = Some(saved.unreadable);
        self.discard.extend(saved.discard);
        self.cleanup_pending |= saved.cleanup_pending;
        let discovered = !self.sources[0].id.is_empty();
        for (id, machine) in saved.machines {
            if self.unsaved.contains(&id) {
                continue;
            }
            let local = machine.link() == Link::Local;
            let mut source = Source {
                id,
                machine,
                read: Read::Idle,
            };
            if discovered
                && let Some(current) = self.sources.iter_mut().find(|s| s.id == source.id)
                && current.permits(source.machine.link())
            {
                let link = current.machine.link();
                if source.machine.name != current.machine.name {
                    self.unsaved.insert(source.id);
                    source.machine.name = std::mem::take(&mut current.machine.name);
                }
                current.machine = source.machine;
                current.set_link(link, now, &mut self.unsaved);
            } else if local && !discovered {
                self.sources[0] = source;
            } else if !local && !self.links_known && self.sources[0].id != source.id {
                self.sources.push(source);
            } else {
                self.discard
                    .insert(self.results.filename(&self.grant, &source.id));
            }
        }
    }

    pub fn machines(&self) -> impl Iterator<Item = &Machine> {
        self.sources.iter().map(|source| &source.machine)
    }

    pub fn columns(&self, view: View, now: i64, inactive: Inactive) -> Vec<Column<'_>> {
        let mut columns = board(self.machines(), now, inactive);
        if view == View::List {
            columns.retain(|column| view.includes(column.lane));
            return columns;
        }
        for lane in [
            Lane::Status(Status::InProgress),
            Lane::Snoozed,
            Lane::Settled,
        ] {
            if !columns.iter().any(|column| column.lane == lane) {
                columns.push(Column {
                    lane,
                    current: 0,
                    cards: Vec::new(),
                });
            }
        }
        columns.sort_by_key(|column| match column.lane {
            Lane::Status(Status::AwaitingResponse) => 0,
            Lane::Status(Status::InProgress) => 1,
            Lane::Status(Status::Waiting) => 2,
            Lane::Snoozed => 3,
            Lane::Settled => 4,
            _ => 5,
        });
        columns
    }

    pub(super) fn thread(
        &self,
        machine: &str,
        id: &str,
        now: i64,
        inactive: Inactive,
        view: View,
    ) -> Option<(&str, &MainThread)> {
        let source = self.sources.iter().find(|s| s.id == machine)?;
        let thread = source.machine.threads(now).iter().find(|thread| {
            thread.id == id
                && thread
                    .lane(now, inactive)
                    .is_some_and(|lane| view.includes(lane))
        })?;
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
        let columns = self.columns(view, at, inactive);
        let entry = |card: &Card| Entry {
            key: entry_key(card.thread),
            lane: card.lane,
            grouped: card.thread.group.is_some(),
            last_known: card.last_known.is_some(),
        };
        match view {
            View::Kanban => columns
                .iter()
                .flat_map(|column| &column.cards)
                .map(entry)
                .collect(),
            View::List => list(&columns).iter().map(entry).collect(),
        }
    }

    pub(super) fn publish(
        &mut self,
        view: View,
        inactive: Inactive,
        tx: &mut Tx,
        change: impl FnOnce(&mut Self),
    ) {
        self.publish_with_results(None, view, inactive, tx, change);
    }

    pub(super) fn publish_with_results(
        &mut self,
        saved: Option<Saved>,
        view: View,
        inactive: Inactive,
        tx: &mut Tx,
        change: impl FnOnce(&mut Self),
    ) {
        let now = tx.unix_ms();
        let previous = tx
            .focus_within("main-threads")
            .then(|| self.order(view, now.min(self.next_change - 1), inactive));
        if let Some(saved) = saved {
            self.restore_results(saved, now);
        }
        change(self);
        for source in &mut self.sources {
            if source.machine.link().expires().is_some_and(|at| at <= now) {
                source.set_link(Link::Expired, now, &mut self.unsaved);
            }
        }
        self.save_changes(now);
        if let Some((machine, id)) = &self.rejected
            && self.thread(machine, id, now, inactive, view).is_none()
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
        let Some(unreadable) = &mut self.unreadable else {
            self.storage_warning = Some(
                "Box couldn’t verify saved activity. Removed activity may return if you quit. Allow access to Application Support and refresh before quitting.",
            );
            return;
        };
        let mut updates = Vec::new();
        for id in self.unsaved.drain() {
            let name = self.results.filename(&self.grant, &id);
            unreadable.remove(&name);
            if let Some(source) = self.sources.iter().find(|s| s.id == id)
                && let Some(at) = source.checked_at(now)
            {
                updates.push((id, name, &source.machine, at));
            } else {
                self.remembered
                    .take_if(|key| key.starts_with(&machine_prefix(&id)));
                self.discard.insert(name);
            }
        }
        if self.links_known && !unreadable.is_empty() {
            let permitted: HashSet<_> = self
                .sources
                .iter()
                .filter(|s| s.machine.link() != Link::Expired)
                .map(|s| self.results.filename(&self.grant, &s.id))
                .collect();
            self.discard
                .extend(unreadable.difference(&permitted).cloned());
        }
        unreadable.retain(|name| !self.discard.contains(name));
        self.cleanup_pending = (self.cleanup_pending || !self.discard.is_empty())
            && self.results.cleanup(&mut self.discard).is_err();
        let pending = if self.cleanup_pending && !updates.is_empty() {
            self.results.pending()
        } else {
            Ok(HashSet::new())
        };
        for (id, name, machine, at) in updates {
            if self.discard.contains(&name)
                || pending.as_ref().map_or(true, |names| names.contains(&name))
                || self.results.save(&self.grant, &id, machine, at).is_err()
            {
                self.unsaved.insert(id);
            }
        }
        self.storage_warning = if self.cleanup_pending && !self.discard.is_empty() {
            Some(
                "Box couldn’t record the cleanup. Removed activity may return if you quit. Allow writes to Application Support and refresh before quitting.",
            )
        } else if self.cleanup_pending || !self.unsaved.is_empty() || !self.discard.is_empty() {
            Some(
                "Box couldn’t update saved activity on this Mac. Allow writes to Application Support and refresh before quitting.",
            )
        } else if !unreadable.is_empty() {
            Some(
                "Box couldn’t read some saved activity. Check that Box can access Application Support.",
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
                if self.needs_restore() {
                    self.unsaved.extend(expired.iter().cloned());
                }
                for source in &mut self.sources[1..] {
                    if expired.contains(&source.id) {
                        source.set_link(Link::Expired, now, &mut self.unsaved);
                    }
                }
                return;
            }
        };
        self.links_known = true;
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
                    if source.machine.name != target.label && source.checked_at(now).is_some() {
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
        let now = tx.unix_ms();
        let deadline = tx.clock() + READ_TIMEOUT;
        let saved = if connection.needs_restore() {
            connection
                .results
                .load(&connection.grant, now, connection.unreadable.as_ref())
                .ok()
        } else {
            None
        };
        connection.publish_with_results(saved, view, inactive, tx, |connection| {
            let Ok(discovery) = result else {
                return connection.unavailable();
            };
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
