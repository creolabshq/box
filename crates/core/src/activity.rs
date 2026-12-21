use std::{cmp::Reverse, collections::HashMap, fmt::Write, num::NonZeroU64};

pub const SCHEME: &str = "t3code";
const DAY: i64 = 86_400_000;
const CURRENT_FOR: i64 = 60_000;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Inactive {
    Hide,
    ShowFor(NonZeroU64),
    AlwaysShow,
}

pub const DEFAULT_DAYS: NonZeroU64 = NonZeroU64::new(7).unwrap();

impl Default for Inactive {
    fn default() -> Self {
        Self::ShowFor(DEFAULT_DAYS)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Status {
    AwaitingResponse,
    InProgress,
    Waiting,
    Failed,
    Interrupted,
    Completed,
    Cancelled,
    RolledBack,
    Idle,
    Unknown,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Wait {
    OtherAgent,
    Unknown,
}

impl Status {
    pub fn of(
        waiting_for_input: Option<bool>,
        blocked_on_thread_wait: Option<bool>,
        status: Option<&str>,
    ) -> (Self, Option<Wait>) {
        if waiting_for_input == Some(true) {
            return (Self::AwaitingResponse, None);
        }
        if blocked_on_thread_wait == Some(true) {
            return (Self::Waiting, Some(Wait::OtherAgent));
        }
        let status = match status {
            Some("waiting") => return (Self::Waiting, Some(Wait::Unknown)),
            Some("queued" | "preparing" | "starting" | "running") => Self::InProgress,
            Some("failed") => Self::Failed,
            Some("interrupted") => Self::Interrupted,
            Some("completed") => Self::Completed,
            Some("cancelled") => Self::Cancelled,
            Some("rolled_back") => Self::RolledBack,
            Some("idle") => Self::Idle,
            _ => Self::Unknown,
        };
        (status, None)
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::AwaitingResponse => "Awaiting response",
            Self::InProgress => "In progress",
            Self::Waiting => "Waiting",
            Self::Failed => "Failed",
            Self::Interrupted => "Interrupted",
            Self::Completed => "Completed",
            Self::Cancelled => "Cancelled",
            Self::RolledBack => "Rolled back",
            Self::Idle => "Idle",
            Self::Unknown => "Unknown",
        }
    }

    fn active(self) -> bool {
        matches!(
            self,
            Self::AwaitingResponse | Self::InProgress | Self::Waiting
        )
    }
}

impl Wait {
    pub fn label(self) -> &'static str {
        match self {
            Self::OtherAgent => "Waiting for another agent",
            Self::Unknown => "Reason unknown",
        }
    }
}

pub fn subagent(relationship_to_parent: Option<&str>, delegated: bool, provider_run: bool) -> bool {
    relationship_to_parent == Some("subagent") || delegated || provider_run
}

pub fn snooze(snoozed: Option<bool>, until: Option<i64>) -> Option<i64> {
    match (snoozed, until) {
        (Some(false), _) | (None, None) => None,
        (_, Some(until)) => Some(until),
        (Some(true), None) => Some(i64::MAX),
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Project {
    pub title: String,
    pub mark: Option<String>,
    pub color: Option<String>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct ThreadGroup {
    pub id: String,
    pub name: String,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum PullState {
    Open,
    Merged,
    Closed,
    Unknown,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PullRequest {
    pub number: u64,
    pub state: PullState,
}

#[derive(Clone, Debug, PartialEq)]
pub struct MainThread {
    pub machine: String,
    pub id: String,
    pub title: String,
    pub project: Option<Project>,
    pub group: Option<ThreadGroup>,
    pub provider: Option<&'static str>,
    pub pull_requests: Vec<PullRequest>,
    pub subagents: usize,
    pub status: Status,
    pub wait: Option<Wait>,
    pub settled: bool,
    pub snoozed_until: Option<i64>,
    pub updated: Option<i64>,
}

impl MainThread {
    pub fn route(&self) -> String {
        let mut route = format!("{SCHEME}://threads");
        for id in [&self.machine, &self.id] {
            route.push('/');
            for byte in id.bytes() {
                if byte.is_ascii_alphanumeric() || b"-._~".contains(&byte) {
                    route.push(byte.into());
                } else {
                    let _ = write!(route, "%{byte:02X}");
                }
            }
        }
        route
    }

    pub fn lane(&self, now: i64, inactive: Inactive) -> Option<Lane> {
        if self.snoozed_until.is_some_and(|until| now < until) {
            return Some(Lane::Snoozed);
        }
        if self.status.active() {
            return Some(Lane::Status(self.status));
        }
        if inactive == Inactive::Hide || self.expires(inactive).is_some_and(|at| now >= at) {
            return None;
        }
        Some(if self.settled {
            Lane::Settled
        } else {
            Lane::Status(self.status)
        })
    }

    fn expires(&self, inactive: Inactive) -> Option<i64> {
        let Inactive::ShowFor(days) = inactive else {
            return None;
        };
        let at = i128::from(self.updated?) + i128::from(days.get()) * i128::from(DAY);
        i64::try_from(at).ok()
    }

    fn changes(&self, inactive: Inactive) -> impl Iterator<Item = i64> {
        let leaves = self.expires(inactive).filter(|_| !self.status.active());
        [self.snoozed_until.filter(|&until| until < i64::MAX), leaves]
            .into_iter()
            .flatten()
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Failure {
    Incomplete,
    Unavailable,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum State {
    Loading,
    Incomplete,
    Unavailable,
    LinkExpired,
    Checked(i64),
    LastKnown(i64),
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Link {
    #[default]
    Local,
    Reachable(i64),
    Unreachable(i64),
    Expired,
}

impl Link {
    pub fn expires(self) -> Option<i64> {
        match self {
            Self::Reachable(at) | Self::Unreachable(at) => Some(at),
            Self::Local | Self::Expired => None,
        }
    }

    pub fn reachable(self) -> bool {
        matches!(self, Self::Local | Self::Reachable(_))
    }

    fn expired(self, now: i64) -> bool {
        self == Self::Expired || self.expires().is_some_and(|at| at <= now)
    }
}

#[derive(Default)]
pub struct Machine {
    pub name: String,
    link: Link,
    result: Option<(i64, Vec<MainThread>)>,
    failure: Option<Failure>,
}

impl Machine {
    pub fn new(name: String) -> Self {
        Self {
            name,
            ..Self::default()
        }
    }

    pub fn restore(
        name: String,
        link_expires: Option<i64>,
        at: i64,
        threads: Vec<MainThread>,
    ) -> Self {
        let mut machine = Self::new(name);
        machine.complete(at, threads);
        machine.link = link_expires.map_or(Link::Local, Link::Unreachable);
        machine.fail(Failure::Unavailable);
        machine
    }

    pub fn link(&self) -> Link {
        self.link
    }

    pub fn set_link(&mut self, link: Link, now: i64) {
        self.expire(now);
        self.link = link;
        if matches!(link, Link::Unreachable(_)) {
            self.fail(Failure::Unavailable);
        }
        self.expire(now);
    }

    pub fn start_check(&mut self) {
        if self.result.is_none() {
            self.failure = None;
        }
    }

    pub fn expire(&mut self, now: i64) {
        if self.link.expired(now) {
            self.link = Link::Expired;
            self.result = None;
            self.failure = None;
        }
    }

    pub fn complete(&mut self, at: i64, threads: impl IntoIterator<Item = MainThread>) {
        self.expire(at);
        if !self.link.reachable() {
            return;
        }
        let mut kept: HashMap<(String, String), MainThread> = HashMap::new();
        for thread in threads {
            let key = (thread.machine.clone(), thread.id.clone());
            if kept
                .get(&key)
                .is_none_or(|other| other.updated < thread.updated)
            {
                kept.insert(key, thread);
            }
        }
        self.result = Some((at, kept.into_values().collect()));
        self.failure = None;
    }

    pub fn fail(&mut self, failure: Failure) {
        if self.link != Link::Expired {
            self.failure = Some(failure);
        }
    }

    pub fn state(&self, now: i64) -> State {
        if self.link.expired(now) {
            return State::LinkExpired;
        }
        match (&self.result, self.failure) {
            (None, None) => State::Loading,
            (None, Some(Failure::Incomplete)) => State::Incomplete,
            (None, Some(Failure::Unavailable)) => State::Unavailable,
            (Some((at, _)), None) if now - at < CURRENT_FOR => State::Checked(*at),
            (Some((at, _)), _) => State::LastKnown(*at),
        }
    }

    pub fn threads(&self, now: i64) -> &[MainThread] {
        if self.link.expired(now) {
            return &[];
        }
        self.result.as_ref().map_or(&[], |(_, threads)| threads)
    }
}

#[derive(Clone, Copy)]
pub struct Card<'a> {
    pub lane: Lane,
    pub thread: &'a MainThread,
    pub machine_name: &'a str,
    pub local: bool,
    pub last_known: Option<i64>,
}

impl<'a> Card<'a> {
    pub fn group_key(&self) -> Option<(&'a str, &'a str, bool)> {
        let group = self.thread.group.as_ref()?;
        Some((&self.thread.machine, &group.id, self.last_known.is_some()))
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Lane {
    Status(Status),
    Snoozed,
    Settled,
}

impl Lane {
    pub fn label(self) -> &'static str {
        match self {
            Self::Status(Status::InProgress) => "Working",
            Self::Status(status) => status.label(),
            Self::Snoozed => "Snoozed",
            Self::Settled => "Settled",
        }
    }
}

pub struct Column<'a> {
    pub lane: Lane,
    pub current: usize,
    pub cards: Vec<Card<'a>>,
}

fn grouped<'a>(cards: impl Iterator<Item = Card<'a>>) -> Vec<Card<'a>> {
    let mut groups = HashMap::new();
    let mut rows: Vec<Vec<Card>> = Vec::new();
    for card in cards {
        if let Some(key) = card.group_key() {
            let index = *groups.entry(key).or_insert(rows.len());
            if index < rows.len() {
                rows[index].push(card);
                continue;
            }
        }
        rows.push(vec![card]);
    }
    rows.into_iter().flatten().collect()
}

pub fn list<'a>(columns: &[Column<'a>]) -> Vec<Card<'a>> {
    let current = columns
        .iter()
        .flat_map(|column| &column.cards[..column.current]);
    let last_known = columns
        .iter()
        .flat_map(|column| &column.cards[column.current..]);
    grouped(current.chain(last_known).copied())
}

pub fn board<'a>(
    machines: impl IntoIterator<Item = &'a Machine>,
    now: i64,
    inactive: Inactive,
) -> Vec<Column<'a>> {
    let mut cards: Vec<_> = machines
        .into_iter()
        .flat_map(|machine| {
            let last_known = match machine.state(now) {
                State::LastKnown(at) => Some(at),
                _ => None,
            };
            machine.threads(now).iter().filter_map(move |thread| {
                Some(Card {
                    lane: thread.lane(now, inactive)?,
                    thread,
                    machine_name: &machine.name,
                    local: machine.link() == Link::Local,
                    last_known,
                })
            })
        })
        .collect();
    cards.sort_by_key(|card| {
        let thread = card.thread;
        let order = (
            card.lane,
            card.last_known.is_some(),
            Reverse(thread.updated),
        );
        (order, &thread.machine, &thread.id)
    });
    cards
        .chunk_by(|a, b| a.lane == b.lane)
        .map(|cards| Column {
            lane: cards[0].lane,
            current: cards
                .iter()
                .filter(|card| card.last_known.is_none())
                .count(),
            cards: grouped(cards.iter().copied()),
        })
        .collect()
}

pub fn next_change<'a>(
    machines: impl IntoIterator<Item = &'a Machine>,
    now: i64,
    inactive: Inactive,
) -> Option<i64> {
    machines
        .into_iter()
        .flat_map(|machine| {
            let stale = match machine.state(now) {
                State::Checked(at) => Some(at + CURRENT_FOR),
                _ => None,
            };
            machine
                .threads(now)
                .iter()
                .flat_map(move |thread| thread.changes(inactive))
                .chain(stale)
                .chain(machine.link.expires())
        })
        .filter(|&at| at > now)
        .min()
}

#[cfg(test)]
mod tests {
    use super::{Status::*, *};

    const NOW: i64 = 1_797_847_320_000;
    const HOUR: i64 = 3_600_000;

    fn thread(machine: &str, id: &str, status: Status, updated: Option<i64>) -> MainThread {
        MainThread {
            machine: machine.into(),
            id: id.into(),
            title: format!("Title of {id}"),
            project: Some(Project {
                title: "Field Guide".into(),
                mark: None,
                color: None,
            }),
            group: None,
            provider: None,
            pull_requests: vec![],
            subagents: 0,
            status,
            wait: None,
            settled: false,
            snoozed_until: None,
            updated,
        }
    }

    fn checked(at: i64, threads: impl IntoIterator<Item = MainThread>) -> Machine {
        let mut machine = Machine::default();
        machine.complete(at, threads);
        machine
    }

    type Layout<'a> = Vec<(Lane, usize, Vec<(&'a str, &'a str, bool)>)>;

    fn layout<'a>(columns: &[Column<'a>]) -> Layout<'a> {
        columns
            .iter()
            .map(|column| {
                let cards = column.cards.iter().map(|card| {
                    let thread = card.thread;
                    (
                        thread.machine.as_str(),
                        thread.id.as_str(),
                        card.last_known.is_some(),
                    )
                });
                (column.lane, column.current, cards.collect())
            })
            .collect()
    }

    #[test]
    fn status_follows_the_main_threads_own_signals_in_priority_order() {
        let other = Some(Wait::OtherAgent);
        let unknown = Some(Wait::Unknown);
        for (input, blocked, status, expected) in [
            (
                Some(true),
                Some(true),
                Some("completed"),
                (AwaitingResponse, None),
            ),
            (Some(true), None, None, (AwaitingResponse, None)),
            (Some(false), Some(true), Some("completed"), (Waiting, other)),
            (None, Some(true), Some("running"), (Waiting, other)),
            (None, None, Some("waiting"), (Waiting, unknown)),
            (
                Some(false),
                Some(false),
                Some("waiting"),
                (Waiting, unknown),
            ),
            (None, None, Some("queued"), (InProgress, None)),
            (None, None, Some("preparing"), (InProgress, None)),
            (None, None, Some("starting"), (InProgress, None)),
            (
                Some(false),
                Some(false),
                Some("running"),
                (InProgress, None),
            ),
            (None, None, Some("completed"), (Completed, None)),
            (None, None, Some("failed"), (Failed, None)),
            (None, None, Some("interrupted"), (Interrupted, None)),
            (None, None, Some("cancelled"), (Cancelled, None)),
            (None, None, Some("rolled_back"), (RolledBack, None)),
            (None, None, Some("idle"), (Idle, None)),
            (None, None, None, (Unknown, None)),
            (None, None, Some("Running"), (Unknown, None)),
            (Some(false), Some(false), Some(""), (Unknown, None)),
        ] {
            assert_eq!(
                Status::of(input, blocked, status),
                expected,
                "{input:?} {blocked:?} {status:?}"
            );
        }
    }

    #[test]
    fn statuses_and_wait_reasons_have_their_own_text_labels() {
        let labels: Vec<_> = [
            Unknown,
            Idle,
            RolledBack,
            Cancelled,
            Completed,
            Interrupted,
            Failed,
            Waiting,
            InProgress,
            AwaitingResponse,
        ]
        .into_iter()
        .rev()
        .map(Status::label)
        .collect();
        assert_eq!(
            labels,
            [
                "Awaiting response",
                "In progress",
                "Waiting",
                "Failed",
                "Interrupted",
                "Completed",
                "Cancelled",
                "Rolled back",
                "Idle",
                "Unknown"
            ]
        );
        assert_eq!(Wait::OtherAgent.label(), "Waiting for another agent");
        assert_eq!(Wait::Unknown.label(), "Reason unknown");
    }

    #[test]
    fn local_remote_nested_and_parentless_subagents_are_not_main_threads() {
        for (relationship, delegated, provider_run, expected) in [
            (None, false, false, false),
            (Some("fork"), false, false, false),
            (Some("subagent"), false, false, true),
            (None, true, false, true),
            (Some("fork"), true, false, true),
            (None, false, true, true),
        ] {
            assert_eq!(
                subagent(relationship, delegated, provider_run),
                expected,
                "{relationship:?} {delegated} {provider_run}"
            );
        }
    }

    #[test]
    fn only_a_reported_snooze_has_an_end() {
        for (snoozed, until, expected) in [
            (Some(true), Some(NOW + HOUR), Some(NOW + HOUR)),
            (None, Some(NOW + HOUR), Some(NOW + HOUR)),
            (Some(true), None, Some(i64::MAX)),
            (Some(false), Some(NOW + HOUR), None),
            (None, None, None),
        ] {
            assert_eq!(snooze(snoozed, until), expected, "{snoozed:?} {until:?}");
        }
    }

    #[test]
    fn active_and_snoozed_threads_stay_visible_while_inactive_threads_obey_the_filter() {
        let edge = NOW - 7 * DAY;
        let choices = [Inactive::Hide, Inactive::default(), Inactive::AlwaysShow];
        let all = [true; 3];
        let recent = [false, true, true];
        let old = [false, false, true];
        for (status, settled, snoozed_until, updated, expected) in [
            (AwaitingResponse, false, Some(NOW + 1), Some(NOW), all),
            (Idle, false, Some(NOW + 1), None, all),
            (AwaitingResponse, true, None, Some(NOW - 30 * DAY), all),
            (InProgress, true, None, Some(NOW - 30 * DAY), all),
            (Waiting, true, None, None, all),
            (AwaitingResponse, false, Some(NOW), Some(edge), all),
            (Completed, true, None, Some(NOW), recent),
            (Unknown, true, None, None, recent),
            (Failed, false, None, Some(edge + 1), recent),
            (Failed, false, None, Some(edge), old),
            (Unknown, false, None, Some(NOW - 2 * HOUR), recent),
            (Unknown, false, None, Some(NOW - 8 * DAY), old),
            (Idle, false, None, None, recent),
            (Completed, false, None, Some(NOW + HOUR), recent),
            (Completed, false, Some(NOW), Some(edge + 1), recent),
            (Completed, false, Some(NOW), Some(edge), old),
            (Completed, false, Some(NOW + 1), Some(edge + 1), all),
        ] {
            let main = MainThread {
                settled,
                snoozed_until,
                ..thread("this-mac", "trail", status, updated)
            };
            assert_eq!(
                choices.map(|choice| main.lane(NOW, choice).is_some()),
                expected,
                "{status:?} settled {settled} snoozed {snoozed_until:?} updated {updated:?}"
            );
        }
    }

    #[test]
    fn changing_the_window_refilters_current_and_last_known_results_without_a_check() {
        let mac = checked(NOW, [thread("this-mac", "trail", Failed, Some(NOW - DAY))]);
        let mut cedar = checked(
            NOW,
            [
                thread("cedar", "trail", Failed, Some(NOW - DAY + 1)),
                thread("cedar", "map", Failed, None),
            ],
        );
        cedar.fail(Failure::Unavailable);
        let machines = [&mac, &cedar];
        let one_day = Inactive::ShowFor(NonZeroU64::MIN);
        let results = |now, choice| layout(&board(machines, now, choice));
        let current = ("this-mac", "trail", false);
        let last_known = ("cedar", "trail", true);
        let unknown = ("cedar", "map", true);
        assert_eq!(results(NOW, Inactive::Hide), []);
        for choice in [Inactive::AlwaysShow, Inactive::ShowFor(NonZeroU64::MAX)] {
            assert_eq!(
                results(NOW, choice),
                [(Lane::Status(Failed), 1, vec![current, last_known, unknown])]
            );
            assert_eq!(next_change(machines, NOW, choice), Some(NOW + 60_000));
        }
        assert_eq!(
            results(NOW, one_day),
            [(Lane::Status(Failed), 0, vec![last_known, unknown])]
        );
        assert_eq!(next_change(machines, NOW, one_day), Some(NOW + 1));
        assert_eq!(
            results(NOW + 1, one_day),
            [(Lane::Status(Failed), 0, vec![unknown])]
        );
    }

    #[test]
    fn the_same_main_thread_can_resume_clear_a_request_and_return_after_an_edit() {
        let mut mac = Machine::default();
        let mut trail = thread("this-mac", "trail", Completed, Some(NOW - 8 * DAY));
        for (status, settled, updated, visible) in [
            (Completed, true, false, false),
            (InProgress, true, false, true),
            (AwaitingResponse, false, false, true),
            (Completed, false, false, false),
            (Completed, false, true, true),
        ] {
            trail.status = status;
            trail.settled = settled;
            if updated {
                trail.updated = Some(NOW);
            }
            mac.complete(NOW, [trail.clone()]);
            let columns = board([&mac], NOW, Inactive::default());
            if visible {
                assert_eq!(
                    layout(&columns),
                    [(Lane::Status(status), 1, vec![("this-mac", "trail", false)])]
                );
            } else {
                assert!(columns.is_empty());
            }
        }
    }

    #[test]
    fn each_route_names_its_own_machine_and_thread_with_every_id_in_one_segment() {
        for (machine, id, route) in [
            ("this-mac", "trail", "t3code://threads/this-mac/trail"),
            ("cedar", "trail", "t3code://threads/cedar/trail"),
            (
                "AZaz09-._~",
                "Trail_2.0~beta",
                "t3code://threads/AZaz09-._~/Trail_2.0~beta",
            ),
            (
                "cedar/../this-mac",
                "trail?prompt=marker#top",
                "t3code://threads/cedar%2F..%2Fthis-mac/trail%3Fprompt%3Dmarker%23top",
            ),
            (
                "lab 7:1@host",
                "a%2Fb&c=d+e",
                "t3code://threads/lab%207%3A1%40host/a%252Fb%26c%3Dd%2Be",
            ),
            (
                "café",
                "[x](t3-thread://v2/lab/demo)",
                "t3code://threads/caf%C3%A9/%5Bx%5D%28t3-thread%3A%2F%2Fv2%2Flab%2Fdemo%29",
            ),
        ] {
            assert_eq!(
                thread(machine, id, Completed, Some(NOW)).route(),
                route,
                "{machine} {id}"
            );
        }
    }

    #[test]
    fn a_check_keeps_one_entry_per_machine_and_thread() {
        let mut first = thread("cedar", "trail", Completed, Some(NOW - HOUR));
        first.title = "Index trail maps".into();
        let mut repeat = first.clone();
        repeat.updated = Some(NOW - 2 * HOUR);
        let mut newer = first.clone();
        newer.status = AwaitingResponse;
        newer.updated = Some(NOW);
        let mut same_title = thread("cedar", "copy", Completed, Some(NOW - HOUR));
        same_title.title = first.title.clone();
        let machine = checked(
            NOW,
            [
                first.clone(),
                repeat,
                same_title.clone(),
                newer.clone(),
                first,
            ],
        );
        let mut threads: Vec<_> = machine.threads(NOW).iter().collect();
        threads.sort_by_key(|thread| &thread.id);
        assert_eq!(threads, [&same_title, &newer]);
    }

    #[test]
    fn columns_follow_status_order_and_sort_newest_first_with_ties_by_ids() {
        let mac = checked(
            NOW,
            [
                thread("this-mac", "b", Completed, Some(NOW - HOUR)),
                thread("this-mac", "a", Completed, Some(NOW - HOUR)),
                thread("this-mac", "old", Completed, Some(NOW - 2 * HOUR)),
                thread("this-mac", "unknown", Completed, None),
                thread("this-mac", "new", Completed, Some(NOW)),
                thread("this-mac", "trail", InProgress, None),
                thread("this-mac", "ask", AwaitingResponse, Some(NOW - 9 * DAY)),
                thread("this-mac", "gone", Idle, Some(NOW - 8 * DAY)),
            ],
        );
        let cedar = checked(
            NOW,
            [
                thread("cedar", "trail", Completed, Some(NOW - HOUR)),
                thread("cedar", "a", Completed, Some(NOW - HOUR)),
            ],
        );
        assert_eq!(
            layout(&board([&mac, &cedar], NOW, Inactive::default())),
            [
                (
                    Lane::Status(AwaitingResponse),
                    1,
                    vec![("this-mac", "ask", false)]
                ),
                (
                    Lane::Status(InProgress),
                    1,
                    vec![("this-mac", "trail", false)]
                ),
                (
                    Lane::Status(Completed),
                    7,
                    vec![
                        ("this-mac", "new", false),
                        ("cedar", "a", false),
                        ("cedar", "trail", false),
                        ("this-mac", "a", false),
                        ("this-mac", "b", false),
                        ("this-mac", "old", false),
                        ("this-mac", "unknown", false),
                    ]
                ),
            ]
        );
    }

    #[test]
    fn machine_state_tells_loading_and_failures_from_current_and_last_known_results() {
        let mut machine = Machine::default();
        assert_eq!(machine.state(NOW), State::Loading);
        machine.fail(Failure::Unavailable);
        assert_eq!(machine.state(NOW), State::Unavailable);
        machine.fail(Failure::Incomplete);
        assert_eq!(machine.state(NOW), State::Incomplete);
        machine.complete(NOW, []);
        assert_eq!(machine.state(NOW), State::Checked(NOW));
        assert_eq!(machine.state(NOW + 59_999), State::Checked(NOW));
        assert_eq!(machine.state(NOW + 60_000), State::LastKnown(NOW));
        machine.complete(NOW + 30_000, []);
        machine.fail(Failure::Unavailable);
        assert_eq!(machine.state(NOW + 30_001), State::LastKnown(NOW + 30_000));
        machine.fail(Failure::Incomplete);
        assert_eq!(machine.state(NOW + 30_001), State::LastKnown(NOW + 30_000));
        machine.complete(NOW + 31_000, []);
        assert_eq!(machine.state(NOW + 31_000), State::Checked(NOW + 31_000));
    }

    #[test]
    fn a_restored_check_is_last_known_until_a_complete_check_even_on_a_reachable_machine() {
        let request = thread("cedar", "proof", AwaitingResponse, Some(NOW - HOUR));
        let mut cedar = Machine::restore("Cedar".into(), Some(NOW + HOUR), NOW, vec![request]);
        cedar.set_link(Link::Reachable(NOW + HOUR), NOW + 1);
        cedar.start_check();
        assert_eq!(cedar.state(NOW + 1), State::LastKnown(NOW));
        assert_eq!(
            next_change([&cedar], NOW + 1, Inactive::Hide),
            Some(NOW + HOUR)
        );
        cedar.complete(NOW + 2, []);
        assert_eq!(cedar.state(NOW + 2), State::Checked(NOW + 2));
        assert!(cedar.threads(NOW + 2).is_empty());
    }

    #[test]
    fn a_link_loses_its_result_at_expiry_even_if_the_machine_is_offline() {
        let mut cedar = checked(NOW, [thread("cedar", "proof", AwaitingResponse, Some(NOW))]);
        cedar.name = "Cedar".into();
        let choice = Inactive::default();
        cedar.set_link(Link::Unreachable(NOW + 500), NOW);
        assert_eq!(cedar.state(NOW), State::LastKnown(NOW));
        assert_eq!(
            board([&cedar], NOW, choice)[0].cards[0].machine_name,
            "Cedar"
        );
        assert_eq!(next_change([&cedar], NOW, choice), Some(NOW + 500));
        cedar.expire(NOW + 499);
        assert_eq!(cedar.threads(NOW + 499).len(), 1);
        assert!(board([&cedar], NOW + 500, choice).is_empty());
        cedar.expire(NOW + 500);
        assert_eq!(cedar.state(NOW + 500), State::LinkExpired);
        assert!(cedar.result.is_none());
        cedar.fail(Failure::Unavailable);
        assert_eq!(cedar.state(NOW + 501), State::LinkExpired);
        cedar.set_link(Link::Reachable(NOW + HOUR), NOW + 502);
        assert_eq!(cedar.state(NOW + 502), State::Loading);
        assert!(board([&cedar], NOW + 502, choice).is_empty());
        cedar.complete(
            NOW + 503,
            [thread("cedar", "proof", AwaitingResponse, Some(NOW))],
        );
        cedar.set_link(Link::Reachable(NOW + 2 * HOUR), NOW + HOUR);
        assert_eq!(cedar.state(NOW + HOUR), State::Loading);
        assert!(cedar.threads(NOW + HOUR).is_empty());
    }

    #[test]
    fn a_failed_check_keeps_its_last_result_as_last_known_outside_the_counts() {
        let mut cedar = checked(
            NOW,
            [
                thread("cedar", "proof", AwaitingResponse, Some(NOW - HOUR)),
                thread("cedar", "older", AwaitingResponse, Some(NOW - 2 * HOUR)),
            ],
        );
        let mac = checked(
            NOW,
            [thread(
                "this-mac",
                "oldest",
                AwaitingResponse,
                Some(NOW - 3 * HOUR),
            )],
        );
        cedar.fail(Failure::Unavailable);
        let columns = board([&cedar, &mac], NOW + 1, Inactive::default());
        assert_eq!(
            layout(&columns),
            [(
                Lane::Status(AwaitingResponse),
                1,
                vec![
                    ("this-mac", "oldest", false),
                    ("cedar", "proof", true),
                    ("cedar", "older", true),
                ]
            )]
        );
        assert_eq!(columns[0].cards[1].last_known, Some(NOW));
        cedar.complete(NOW + 2, []);
        assert_eq!(
            layout(&board([&cedar, &mac], NOW + 2, Inactive::default())),
            [(
                Lane::Status(AwaitingResponse),
                1,
                vec![("this-mac", "oldest", false)]
            )]
        );
    }

    #[test]
    fn last_known_results_still_age_out_and_move_when_a_snooze_ends() {
        let choice = Inactive::ShowFor(NonZeroU64::new(2).unwrap());
        let old = thread("cedar", "proof", Completed, Some(NOW - 2 * DAY + HOUR));
        let mut napping = thread("cedar", "nap", Completed, Some(NOW));
        napping.snoozed_until = Some(NOW + 2 * HOUR);
        let cedar = checked(NOW, [old, napping]);
        assert_eq!(
            layout(&board([&cedar], NOW, choice)),
            [
                (Lane::Status(Completed), 1, vec![("cedar", "proof", false)]),
                (Lane::Snoozed, 1, vec![("cedar", "nap", false)])
            ]
        );
        assert_eq!(next_change([&cedar], NOW, choice), Some(NOW + 60_000));
        assert_eq!(
            layout(&board([&cedar], NOW + 60_000, choice)),
            [
                (Lane::Status(Completed), 0, vec![("cedar", "proof", true)]),
                (Lane::Snoozed, 0, vec![("cedar", "nap", true)])
            ]
        );
        assert_eq!(
            next_change([&cedar], NOW + 60_000, choice),
            Some(NOW + HOUR)
        );
        assert_eq!(
            layout(&board([&cedar], NOW + HOUR, choice)),
            [(Lane::Snoozed, 0, vec![("cedar", "nap", true)])]
        );
        assert_eq!(
            next_change([&cedar], NOW + HOUR, choice),
            Some(NOW + 2 * HOUR)
        );
        assert_eq!(
            layout(&board([&cedar], NOW + 2 * HOUR, choice)),
            [(Lane::Status(Completed), 0, vec![("cedar", "nap", true)])]
        );
        assert_eq!(
            next_change([&cedar], NOW + 2 * HOUR, choice),
            Some(NOW + 2 * DAY)
        );
        assert_eq!(layout(&board([&cedar], NOW + 2 * DAY, choice)), []);
        assert_eq!(next_change([&cedar], NOW + 2 * DAY, choice), None);
    }
}
