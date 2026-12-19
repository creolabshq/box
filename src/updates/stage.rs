use super::{feed, schedule::Status};
use rune_update::{
    config::UpdaterConfig,
    engine::UpdateEngine,
    feed::{CheckCtx, Feed, FeedCandidate, FeedOutcome},
    hooks::DefaultHooks,
    machine::Target,
    macos::{MacPlatform, MacUpdateConfig, bundle, receipt},
    model::UpdateError,
    platform::Platform,
    store::{FileUpdateStore, MemoryUpdateStore, UpdateStore},
    transport::Transport,
};
use std::{
    fs,
    path::Path,
    sync::{Arc, OnceLock},
};

// Check the installed bundle before fetching. Give Rune the verified offer without a second fetch.
#[derive(Default)]
struct VerifiedFeed(OnceLock<Box<FeedCandidate>>);

impl Feed for VerifiedFeed {
    fn id(&self) -> &str {
        "box"
    }

    fn check(&self, _: &CheckCtx<'_>) -> Result<FeedOutcome, UpdateError> {
        self.0
            .get()
            .cloned()
            .map(FeedOutcome::Available)
            .ok_or_else(|| UpdateError::verification("No verified release"))
    }
}

/// Runs on the update worker. The installed bundle is only inspected, never replaced or launched.
pub(super) fn check(
    config: &UpdaterConfig,
    executable: &Path,
    dir: &Path,
    transport: Arc<dyn Transport>,
) -> Result<Status, UpdateError> {
    receipt::ensure_private_dir(dir).map_err(UpdateError::io)?;
    // Bundled copies can run side by side. Keep the sequence store and receipts in sync.
    let workspace = fs::File::open(dir).map_err(|e| UpdateError::io(e.to_string()))?;
    workspace
        .try_lock()
        .map_err(|e| UpdateError::io(e.to_string()))?;
    // Platform::check erases error kinds. Keep store I/O outside it and save before staging.
    let file = FileUpdateStore::new(dir.join("updater-store.json"));
    let previous = file.load()?;
    let store = Arc::new(MemoryUpdateStore::new(previous.clone()));
    let verified = Arc::new(VerifiedFeed::default());
    let engine = Arc::new(UpdateEngine::new(
        config.clone(),
        verified.clone(),
        transport.clone(),
        store.clone(),
    ));
    let platform = MacPlatform::with_engine(
        executable,
        config.clone().with_updates_dir(dir),
        MacUpdateConfig {
            require_gatekeeper: Some(true),
            ..Default::default()
        },
        engine,
        Arc::new(DefaultHooks),
    )
    .ok_or_else(|| UpdateError::verification("Invalid Box installation"))?;
    if platform.bundle().version != config.current_version {
        return Err(UpdateError::verification("Unexpected installed version"));
    }
    let checked = feed::latest(config, transport.as_ref(), store.as_ref()).and_then(|release| {
        let Some(release) = release else {
            return Ok(None);
        };
        let offer = &verified.0.get_or_init(|| release).offer;
        let target = platform.check().map_err(UpdateError::verification)?;
        Ok(Some((offer, target)))
    });
    // Even a release older than this installation can advance the trusted sequence.
    let next = store.load()?;
    if next != previous {
        file.save(&next)?;
    }
    let Some((offer, target)) = checked? else {
        return Ok(Status::Current);
    };
    let version = match target {
        Some(Target::Restart(version)) => version,
        Some(Target::External { version, .. }) => return Ok(Status::Download(version)),
        _ => return Err(UpdateError::verification("Unexpected update target")),
    };
    let digest = offer
        .payload
        .as_ref()
        .ok_or_else(|| UpdateError::verification("Missing ZIP"))?
        .checksum
        .to_hex();
    let matching_receipt =
        || receipt::read_staged_receipt(dir).filter(|r| r.version == version && r.sha256 == digest);
    if matching_receipt().is_some() {
        // Adoption reruns the bundle ID, Developer ID, Gatekeeper and short version checks.
        if !platform
            .adopt_persisted_stage(&version, &digest)
            .map_err(UpdateError::verification)?
        {
            return Err(UpdateError::verification("Invalid staged app"));
        }
    } else if let Err(error) = platform.stage(&|_, _, _| {}) {
        if platform.stage_allows_external_fallback() {
            return Ok(Status::Download(version));
        }
        return Err(UpdateError::verification(error));
    }

    // Rune checks CFBundleShortVersionString. Box also sets CFBundleVersion to X.Y.Z.
    let ready = matching_receipt()
        .and_then(|r| r.ready_dir(dir))
        .ok_or_else(|| UpdateError::verification("Missing staged app"))?;
    let build = bundle::find_app_bundle(&ready.join("unpacked"))
        .ok()
        .and_then(|app| bundle::read_plist_identity_with_key(&app, "CFBundleVersion").ok());
    if !build.is_some_and(|(id, build)| id == config.bundle_id && build == version) {
        receipt::clear_staged_receipt(dir);
        // Rune keeps stages from a live process. Only remove this release in our staging root.
        if ready.parent() == Some(platform.stage_root().as_path()) {
            let _ = fs::remove_dir_all(ready);
        }
        return Err(UpdateError::verification("Unexpected staged version"));
    }
    Ok(Status::Ready(version))
}

#[cfg(test)]
pub(super) fn test_install(root: &Path, version: &str) -> std::path::PathBuf {
    let (name, id) = crate::APP;
    fs::create_dir(root).unwrap();
    let contents = root.join(format!("{name}.app/Contents"));
    let exe = contents.join("MacOS").join(name);
    fs::create_dir_all(contents.join("MacOS")).unwrap();
    fs::write(&exe, b"installed").unwrap();
    fs::write(
        contents.join("Info.plist"),
        format!(
            r#"<plist version="1.0"><dict>
        <key>CFBundleIdentifier</key><string>{id}</string>
        <key>CFBundleShortVersionString</key><string>{version}</string>
        <key>CFBundleVersion</key><string>{version}</string>
        </dict></plist>"#
        ),
    )
    .unwrap();
    exe
}

#[cfg(all(test, feature = "acceptance"))]
#[test]
#[ignore = "Downloads the latest signed Box Dev release from GitHub"]
fn stage_box_dev_release() {
    use rune_update::{MacTeamPolicy, model::UpdateErrorKind, transport::UreqTransport};
    use std::os::unix::fs::PermissionsExt;

    // A disposable installation older than the first test release. Never run either binary.
    let root = std::env::temp_dir().join(format!("box-stage-{}", std::process::id()));
    let exe = test_install(&root, "0.0.0");
    let dir = root.join("Updates");
    let partial = dir.join("stage-0-1");
    fs::create_dir_all(&partial).unwrap();
    fs::write(partial.join("update.zip"), b"interrupted").unwrap();
    let (key, team) = super::PINS.unwrap();
    let key = rune_base64::STANDARD
        .decode(key)
        .unwrap()
        .try_into()
        .unwrap();
    let mut config = feed::config("0.0.0", key, team);
    let transport = Arc::new(UreqTransport::new());
    let run = |config: &UpdaterConfig| check(config, &exe, &dir, transport.clone());
    let staged = || {
        receipt::read_staged_receipt(&dir)
            .unwrap()
            .ready_dir(&dir)
            .unwrap()
    };
    let app = root.join("Box Dev.app");
    fs::set_permissions(&app, fs::Permissions::from_mode(0o555)).unwrap();
    assert!(matches!(run(&config).unwrap(), Status::Download(_)));
    assert!(receipt::read_staged_receipt(&dir).is_none());
    assert!(!partial.exists());
    fs::set_permissions(&app, fs::Permissions::from_mode(0o755)).unwrap();

    // Block the receipt write after Gatekeeper has accepted the app.
    let receipt_path = dir.join(receipt::STAGED_RECEIPT);
    fs::create_dir(&receipt_path).unwrap();
    assert!(matches!(run(&config).unwrap(), Status::Download(_)));
    fs::remove_dir(&receipt_path).unwrap();

    assert!(matches!(run(&config).unwrap(), Status::Ready(_)));
    let ready = staged();
    assert!(matches!(run(&config).unwrap(), Status::Ready(_)));
    assert_eq!(ready, staged());

    // Reject the wrong team both when reusing the receipt and on a fresh download.
    config.trust.mac_team = MacTeamPolicy::TeamId("WRONGTEAM1".into());
    for _ in 0..2 {
        assert!(
            matches!(run(&config), Err(e) if matches!(e.kind(), UpdateErrorKind::Verification(_)))
        );
        assert!(receipt::read_staged_receipt(&dir).is_none());
    }
    assert_eq!(fs::read(exe).unwrap(), b"installed");
    fs::remove_dir_all(root).unwrap();
}
