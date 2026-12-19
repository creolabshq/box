mod feed;
mod schedule;
mod stage;

use crate::{APP, BoxApp};
use rune::{MenuItem, MessageButton, MessageDialog, Tx, WakeKey, dirs::AppDirs};
use rune_base64::STANDARD;
use rune_update::{
    config::UpdaterConfig,
    model::{UpdateError, UpdateErrorKind},
    store::ApplyFailureKind,
    transport::UreqTransport,
};
use schedule::Status;
pub use schedule::Updates;
use std::{
    path::PathBuf,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
};

#[cfg(all(feature = "distribution", feature = "acceptance"))]
compile_error!("Box and Box Dev acceptance builds have separate update identities");

const CHECK: WakeKey = WakeKey::new(3);
const VERSION: &str = env!("CARGO_PKG_VERSION");
#[cfg(any(feature = "distribution", feature = "acceptance"))]
const PINS: Option<(&str, &str)> = Some((env!("UPDATE_PUBLIC_KEY"), env!("APPLE_TEAM_ID")));
#[cfg(not(any(feature = "distribution", feature = "acceptance")))]
const PINS: Option<(&str, &str)> = None;

/// Taken before a handoff starts and kept once Rune's helper waits for this process, so a quit
/// during a restart can't start a second helper.
static HANDING_OFF: AtomicBool = AtomicBool::new(false);

/// The pinned trust, this executable and its update workspace.
fn context() -> Result<(UpdaterConfig, PathBuf, PathBuf), Status> {
    let Some((key, team)) = PINS else {
        return Err(Status::Unavailable);
    };
    let Some(key) = STANDARD
        .decode(key)
        .ok()
        .and_then(|key| key.try_into().ok())
    else {
        return Err(Status::Rejected);
    };
    let (Some(dirs), Ok(exe)) = (AppDirs::new(APP.1), std::env::current_exe()) else {
        return Err(Status::Unavailable);
    };
    Ok((
        feed::config(VERSION, key, team),
        exe,
        dirs.state().join("Updates"),
    ))
}

fn status(error: UpdateError) -> Status {
    if matches!(error.kind(), UpdateErrorKind::Io(_)) {
        Status::Unavailable
    } else {
        Status::Rejected
    }
}

fn check(manual: bool) -> Status {
    let (config, exe, dir) = match context() {
        Ok(context) => context,
        Err(status) => return status,
    };
    let transport = Arc::new(UreqTransport::new());
    stage::check(&config, &exe, &dir, transport, !manual).unwrap_or_else(status)
}

/// Starts Rune's helper for the staged release. Box must exit once this returns `Ok`.
fn install(relaunch: bool) -> Result<(), Status> {
    if HANDING_OFF.swap(true, Ordering::AcqRel) {
        return Err(Status::Unavailable);
    }
    let result = context().and_then(|(config, exe, dir)| {
        stage::install(&config, &exe, &dir, relaunch).map_err(status)
    });
    if result.is_err() {
        HANDING_OFF.store(false, Ordering::Release);
    }
    result
}

/// Runs last as Box quits, after its windows closed: a staged release replaces this copy
/// without relaunching. Nothing checks that it opens, so the README explains manual recovery.
/// A quit while a check or restart holds the update lock leaves the release for the next quit.
pub fn install_on_quit() {
    let _ = install(false);
}

/// When Box starts as Rune's update helper, swaps the bundles and exits before any interface.
pub fn apply_if_asked() {
    rune_update::macos::run_if_asked(|| None);
}

impl Updates {
    pub fn enabled() -> Option<Self> {
        PINS.map(|_| {
            let mut updates = Self::default();
            updates.notice = rollback_notice();
            updates
        })
    }

    pub fn download(&self) -> Option<&str> {
        match &self.status {
            Status::Download(version) => Some(version),
            _ => None,
        }
    }

    /// The release a restart installs, and whether a check or install keeps it waiting.
    pub fn ready(&self) -> Option<(&str, bool)> {
        Some((self.staged.as_deref()?, self.busy()))
    }

    pub fn notice(&self) -> Option<&str> {
        self.notice.as_deref()
    }
}

/// Reads what Rune's helper recorded after a requested restart produced no first frame.
fn rollback_notice() -> Option<String> {
    let (_, _, dir) = context().ok()?;
    let failure = stage::recover(&dir, VERSION).ok()??;
    (failure.kind == ApplyFailureKind::ReplacementCrashed && failure.version != VERSION).then(
        || {
            format!(
                "Box couldn't start {}, so it reopened {VERSION}.",
                failure.version
            )
        },
    )
}

impl BoxApp {
    pub fn menu(&self) -> impl Iterator<Item = MenuItem<Self>> {
        let check = self.updates.as_ref().map(|updates| {
            MenuItem::new("Check for Updates…", |app: &mut Self, tx| {
                app.check_updates(true, tx)
            })
            .enabled(!updates.busy())
        });
        check.into_iter().chain(self.view_menu())
    }

    pub fn poll_updates(&mut self, now: f64, tx: &mut Tx) -> bool {
        let Some(due) = self.updates.as_ref().and_then(|u| u.deadline(now)) else {
            return false;
        };
        if now < due {
            tx.wake_at_key(CHECK, due);
            return false;
        }
        self.check_updates(false, tx);
        true
    }

    fn check_updates(&mut self, manual: bool, tx: &mut Tx) {
        let Some(handle) = self.handle.clone() else {
            return;
        };
        if !self.updates.as_mut().is_some_and(|u| u.start(manual)) {
            return;
        }
        tx.cancel_wake(CHECK);
        self.refresh_menu();
        // Keep the updater off the UI thread and out of the conversion worker pool.
        if std::thread::Builder::new()
            .name("box-update".into())
            .spawn(move || {
                let status = check(manual);
                handle.update(move |app, tx| app.checked(status, manual, tx));
            })
            .is_err()
        {
            self.checked(Status::Unavailable, manual, tx);
        }
    }

    fn checked(&mut self, status: Status, manual: bool, tx: &mut Tx) {
        let Some(updates) = &mut self.updates else {
            return;
        };
        if matches!(status, Status::Rejected) {
            eprintln!("Box rejected an update that failed verification.");
        }
        let ready = matches!(status, Status::Ready(_));
        let alert = manual.then(|| match &status {
            Status::Current => MessageDialog::info(format!("Box {VERSION} is the latest version.")),
            Status::Ready(version) => MessageDialog::info(format!("Box {version} is ready."))
                .detail("Restart Box now to update, or keep working and update when you quit.")
                .button(MessageButton::default_action("Restart"))
                .button(MessageButton::cancel("Later")),
            Status::Download(version) => {
                MessageDialog::warning(format!("Box couldn’t stage version {version}.")).detail(
                    format!("Choose Download Box {version} above the installed version."),
                )
            }
            Status::Rejected => MessageDialog::error("Box couldn't verify the update."),
            _ => MessageDialog::error("Box couldn't check for updates."),
        });
        updates.finish(status, tx.clock());
        tx.request_poll();
        self.refresh_menu();
        // Later leaves the update staged for the rail and for quitting.
        if let Some(alert) = alert
            && alert.show() == Some(0)
            && ready
        {
            self.restart(tx);
        }
    }

    /// Installs the staged release and relaunches. The session goes without a warning.
    pub fn restart(&mut self, tx: &mut Tx) {
        let Some(handle) = self.handle.clone() else {
            return;
        };
        if !self.updates.as_mut().is_some_and(Updates::install) {
            return;
        }
        tx.cancel_wake(CHECK);
        self.refresh_menu();
        // Gatekeeper can take a moment. Keep the window responsive while it checks the app.
        if std::thread::Builder::new()
            .name("box-update".into())
            .spawn(move || {
                let result = install(true);
                handle.update(move |app, tx| app.installed(result, tx));
            })
            .is_err()
        {
            self.installed(Err(Status::Unavailable), tx);
        }
    }

    fn installed(&mut self, result: Result<(), Status>, tx: &mut Tx) {
        let Err(status) = result else {
            // The window stays until the process ends and Rune's helper opens the new version.
            rune::fast_exit_hide_after_last(true);
            tx.quit();
            return;
        };
        if let Some(updates) = &mut self.updates {
            updates.finish(status, tx.clock());
        }
        tx.request_poll();
        self.refresh_menu();
        MessageDialog::error("Box couldn't install the update.")
            .detail(format!("Box {VERSION} keeps running."))
            .show();
    }

    pub fn download_installer(&mut self, tx: &mut Tx) {
        if let Some(version) = self.updates.as_ref().and_then(Updates::download)
            && tx.open_url(&feed::installer(version)).is_err()
        {
            MessageDialog::error("Box couldn't open the download link.").show();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use rune::Env;

    #[test]
    #[cfg(not(any(feature = "distribution", feature = "acceptance")))]
    fn idle_window_starts_checking_after_ten_seconds() {
        let app = crate::app();
        let handle = app.handle();
        let mut window = app.headless_runtime((460., 400.), Env::default());
        // Use the unconfigured build so the real worker cannot contact a release feed.
        window.state.handle = Some(handle);
        window.state.updates = Some(Updates::default());
        window.frame(0.);
        assert_eq!(window.wake_deadline(), Some(10.));
        window.frame(9.);
        assert!(window.state.menu().next().unwrap().is_enabled());
        window.frame(1.);
        assert!(!window.state.menu().next().unwrap().is_enabled());
        let start = std::time::Instant::now();
        while !window.state.menu().next().unwrap().is_enabled() {
            assert!(start.elapsed() < std::time::Duration::from_secs(5));
            std::thread::yield_now();
            window.frame(0.);
        }
        window.frame(0.); // Drain the worker's request_poll.
        assert_eq!(window.wake_deadline(), Some(610.));
    }

    #[test]
    fn the_ready_update_keeps_its_rail_slot_through_rechecks_and_the_drawer() {
        let mut window = crate::app().headless_runtime((640., 400.), Env::default());
        let mut updates = Updates::default();
        updates.notice = Some("Box couldn't start 0.0.3, so it reopened 0.0.2.".into());
        window.state.updates = Some(updates);
        window.frame(0.);
        let (x, _) = window.find("update-notice").unwrap();
        assert!(x < 76.);

        let label = "Box 0.0.4 is ready — Restart to update";
        window.update(|app, tx| app.checked(Status::Ready("0.0.4".into()), false, tx));
        window.frame(0.);
        assert!(window.find("update-notice").is_none());
        let (x, y) = window.find("base64").unwrap();
        window.pointer_down(x, y);
        window.pointer_up(x, y);
        for _ in 0..2 {
            window.frame(0.);
            let restart = window.find_by_role("button", label).unwrap();
            assert!(restart.rect[0] + restart.rect[2] <= 76. && !restart.disabled);
            window.key(rune::KeyEvent {
                key: rune::Key::Command('b'),
                mods: rune::Mods::CMD,
            });
        }
        window.update(|app, _| assert!(app.updates.as_mut().unwrap().start(false)));
        window.frame(0.);
        assert!(window.find_by_role("button", label).unwrap().disabled);
        assert!(!window.state.menu().next().unwrap().is_enabled());
        window.update(|app, tx| app.checked(Status::Unavailable, false, tx));
        window.frame(0.);
        assert!(!window.find_by_role("button", label).unwrap().disabled);
        // The rollback notice was announced once and does not come back.
        window.update(|app, tx| app.checked(Status::Rejected, false, tx));
        window.frame(0.);
        assert!(window.find_by_role("button", label).is_err());
        assert!(window.find("update-notice").is_none());
    }

    #[test]
    fn download_stays_on_the_rail_until_the_next_check() {
        let mut window = crate::app().headless_runtime((460., 400.), Env::default());
        let mut updates = Updates::default();
        updates.finish(Status::Download("0.0.3".into()), 0.);
        window.state.updates = Some(updates);
        window.frame(0.);
        let button = window.find_by_role("button", "Download Box 0.0.3").unwrap();
        assert!(button.rect[0] + button.rect[2] <= 76.);
        let (x, y) = window.find("download").unwrap();
        window.pointer_down(x, y);
        window.pointer_up(x, y);
        window.frame(0.);
        assert_eq!(window.take_url_requests(), [feed::installer("0.0.3")]);
        window.update(|app, _| {
            assert!(app.updates.as_mut().unwrap().start(true));
        });
        window.frame(0.);
        assert!(window.find("download").is_none());
        let item = window.state.menu().next().unwrap();
        assert_eq!(item.title(), "Check for Updates…");
        assert_eq!(item.location(), &rune::MenuLocation::App);
        assert!(!item.is_enabled());
    }
}
