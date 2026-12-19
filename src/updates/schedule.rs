use rune_update::{
    config::{DEFAULT_CHECK_INTERVAL, DEFAULT_INITIAL_DELAY},
    schedule::{ACTIVE_GRACE, BACKOFF_FIRST, BACKOFF_SECOND, READY_REFRESH_RELEASE},
};

pub(super) enum Status {
    Idle,
    Checking,
    /// Verifying the staged app and starting Rune's helper before a restart.
    Installing,
    Current,
    Ready(String),
    Download(String),
    Unavailable,
    Rejected,
}

pub struct Updates {
    pub(super) status: Status,
    /// The verified release the rail offers to restart into. Rechecks and network failures keep
    /// it. Quitting installs whatever is staged on disk, after the same checks.
    pub(super) staged: Option<String>,
    /// Says once, for this run, that a requested restart rolled back.
    pub(super) notice: Option<String>,
    next: Option<f64>,
    background_since: Option<f64>,
    failures: u8,
}

impl Default for Updates {
    fn default() -> Self {
        Self {
            status: Status::Idle,
            staged: None,
            notice: None,
            next: Some(DEFAULT_INITIAL_DELAY.as_secs_f64()),
            background_since: None,
            failures: 0,
        }
    }
}

impl Updates {
    pub fn focus(&mut self, focused: bool, now: f64) {
        if focused {
            self.background_since = None;
        } else {
            self.background_since.get_or_insert(now);
        }
    }

    pub(super) fn busy(&self) -> bool {
        matches!(self.status, Status::Checking | Status::Installing)
    }

    pub(super) fn deadline(&self, now: f64) -> Option<f64> {
        if self
            .background_since
            .is_some_and(|t| now - t >= ACTIVE_GRACE.as_secs_f64())
        {
            return None;
        }
        self.next
    }

    pub(super) fn start(&mut self, manual: bool) -> bool {
        if self.busy() {
            return false;
        }
        if manual {
            self.failures = 0;
        }
        self.next = None;
        self.status = Status::Checking;
        true
    }

    /// Starts a restart into the staged release, unless a check or another install runs.
    pub(super) fn install(&mut self) -> bool {
        if self.busy() || self.staged.is_none() {
            return false;
        }
        self.next = None;
        self.status = Status::Installing;
        true
    }

    pub(super) fn finish(&mut self, status: Status, now: f64) {
        if matches!(status, Status::Current | Status::Ready(_)) {
            self.failures = 0;
        }
        let delay = match status {
            Status::Rejected => {
                self.failures += 1;
                match self.failures {
                    1 => Some(BACKOFF_FIRST),
                    2 => Some(BACKOFF_SECOND),
                    _ => None,
                }
            }
            Status::Ready(_) | Status::Download(_) => Some(READY_REFRESH_RELEASE),
            _ => Some(DEFAULT_CHECK_INTERVAL),
        };
        if matches!(status, Status::Ready(_) | Status::Download(_)) {
            // An action replaces the rollback notice, which must not be announced twice.
            self.notice = None;
        }
        match &status {
            Status::Ready(version) => self.staged = Some(version.clone()),
            // The staged app stays on disk and verifies again before it installs.
            Status::Unavailable => {}
            _ => self.staged = None,
        }
        self.status = status;
        self.next = delay.map(|duration| now + duration.as_secs_f64());
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn checks_pause_after_half_an_hour_and_refresh_ready_releases_hourly() {
        let mut updates = Updates::default();
        assert_eq!(updates.deadline(0.), Some(10.));
        updates.finish(Status::Current, 10.);
        assert_eq!(updates.deadline(10.), Some(610.));
        updates.focus(false, 20.);
        assert_eq!(updates.deadline(1819.), Some(610.));
        assert_eq!(updates.deadline(1820.), None);
        updates.focus(true, 2000.);
        assert_eq!(updates.deadline(2000.), Some(610.));
        updates.finish(Status::Ready("0.0.3".into()), 2010.);
        assert_eq!(updates.deadline(2010.), Some(5610.));
    }

    #[test]
    fn network_failures_do_not_reset_the_verification_retry_limit() {
        let mut updates = Updates::default();
        for (now, result, next) in [
            (10., Status::Rejected, Some(3610.)),
            (3610., Status::Unavailable, Some(4210.)),
            (4210., Status::Rejected, Some(18610.)),
            (18610., Status::Download("0.0.3".into()), Some(22210.)),
            (22210., Status::Rejected, None),
        ] {
            assert!(updates.start(false));
            assert!(!updates.start(true));
            updates.finish(result, now);
            assert_eq!(updates.deadline(now), next);
        }
        assert!(updates.start(true));
        updates.finish(Status::Rejected, 23000.);
        assert_eq!(updates.deadline(23000.), Some(26600.));
    }

    #[test]
    fn a_staged_release_survives_rechecks_until_a_check_replaces_it() {
        let mut updates = Updates::default();
        assert!(!updates.install());
        updates.finish(Status::Ready("0.0.3".into()), 10.);
        for (status, staged) in [
            (Status::Unavailable, Some("0.0.3")),
            (Status::Ready("0.0.4".into()), Some("0.0.4")),
            (Status::Current, None),
        ] {
            assert!(updates.start(false));
            assert!(!updates.install());
            updates.finish(status, 20.);
            assert_eq!(updates.staged.as_deref(), staged);
        }
        updates.finish(Status::Ready("0.0.4".into()), 30.);
        assert!(updates.install());
        assert!(!updates.start(true) && !updates.install());
        assert_eq!(updates.deadline(30.), None);
        updates.finish(Status::Rejected, 40.);
        assert!(updates.staged.is_none());
    }
}
