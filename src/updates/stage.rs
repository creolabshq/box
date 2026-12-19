use super::{feed, schedule::Status};
use rune_update::{
    config::UpdaterConfig,
    hooks::DefaultHooks,
    macos::{MacPlatform, MacUpdateConfig, bundle, receipt},
    model::{UpdateError, UpdateErrorKind},
    store::FileUpdateStore,
    transport::Transport,
};
use std::{fs, path::Path, sync::Arc};

/// Runs on the update worker. The installed bundle is only inspected, never replaced or launched.
pub(super) fn check(
    config: &UpdaterConfig,
    executable: &Path,
    dir: &Path,
    transport: &dyn Transport,
) -> Result<Status, UpdateError> {
    receipt::ensure_private_dir(dir).map_err(UpdateError::io)?;
    let archive = dir.join("update.zip");
    // A previous process may have quit halfway through a download.
    if let Err(e) = fs::remove_file(&archive)
        && e.kind() != std::io::ErrorKind::NotFound
    {
        return Err(UpdateError::io("Could not discard the partial download"));
    }
    let store = Arc::new(FileUpdateStore::new(dir.join("updater-store.json")));
    let platform = MacPlatform::from_bundle(
        executable,
        config.clone().with_updates_dir(dir),
        MacUpdateConfig {
            require_gatekeeper: Some(true),
            ..Default::default()
        },
        None,
        store.clone(),
        Arc::new(DefaultHooks),
    )
    .ok_or_else(|| UpdateError::verification("Invalid Box installation"))?;
    if platform.bundle().version != config.current_version {
        return Err(UpdateError::verification("Unexpected installed version"));
    }
    let Some(release) = feed::latest(config, transport, store.as_ref())? else {
        return Ok(Status::Current);
    };
    if bundle::check_replaceable(&platform.bundle().path, &config.app_name).is_err() {
        return Ok(Status::Download(release.version));
    }

    let digest = release.digest();
    let version = &release.version;
    let matching_receipt = || {
        receipt::read_staged_receipt(dir).filter(|r| r.version == *version && r.sha256 == digest)
    };
    if matching_receipt().is_some() {
        // Adoption reruns the bundle ID, Developer ID, Gatekeeper and short version checks.
        if !platform
            .adopt_persisted_stage(version, &digest)
            .map_err(UpdateError::verification)?
        {
            return Err(UpdateError::verification("Invalid staged app"));
        }
    } else {
        if let Err(error) = release.download(config, transport, &archive) {
            return match error.kind() {
                UpdateErrorKind::Io(_) => Ok(Status::Download(release.version)),
                _ => Err(error),
            };
        }
        let staged = platform.stage_local_zip(version, &digest, &archive);
        let _ = fs::remove_file(&archive);
        staged.map_err(UpdateError::verification)?;
    }

    // Rune checks CFBundleShortVersionString. Box also sets CFBundleVersion to X.Y.Z.
    let ready = matching_receipt()
        .and_then(|r| r.ready_dir(dir))
        .ok_or_else(|| UpdateError::verification("Missing staged app"))?;
    let build = bundle::find_app_bundle(&ready.join("unpacked"))
        .ok()
        .and_then(|app| bundle::read_plist_identity_with_key(&app, "CFBundleVersion").ok());
    if !build.is_some_and(|(id, build)| id == config.bundle_id && build == *version) {
        receipt::clear_staged_receipt(dir);
        // Rune keeps stages from a live process. Only remove this release in our staging root.
        if ready.parent() == Some(platform.stage_root().as_path()) {
            let _ = fs::remove_dir_all(ready);
        }
        return Err(UpdateError::verification("Unexpected staged version"));
    }
    Ok(Status::Ready(release.version))
}

#[cfg(all(test, feature = "acceptance"))]
#[test]
#[ignore = "Downloads the latest signed Box Dev release from GitHub"]
fn stage_box_dev_release() {
    use rune_update::{MacTeamPolicy, transport::UreqTransport};
    use std::os::unix::fs::PermissionsExt;

    // A disposable installation older than the first test release. Never run either binary.
    let root = std::env::temp_dir().join(format!("box-stage-{}", std::process::id()));
    fs::create_dir(&root).unwrap();
    let contents = root.join("Box Dev.app/Contents");
    let exe = contents.join("MacOS/Box Dev");
    fs::create_dir_all(contents.join("MacOS")).unwrap();
    fs::write(&exe, b"installed").unwrap();
    fs::write(
        contents.join("Info.plist"),
        r#"<plist version="1.0"><dict>
        <key>CFBundleIdentifier</key><string>com.joancaron.box.dev</string>
        <key>CFBundleShortVersionString</key><string>0.0.0</string>
        <key>CFBundleVersion</key><string>0.0.0</string>
        </dict></plist>"#,
    )
    .unwrap();
    let dir = root.join("Updates");
    fs::create_dir(&dir).unwrap();
    fs::write(dir.join("update.zip"), b"interrupted").unwrap();
    let (key, team) = super::PINS.unwrap();
    let key = rune_base64::STANDARD
        .decode(key)
        .unwrap()
        .try_into()
        .unwrap();
    let mut config = feed::config("0.0.0", key, team);
    let transport = UreqTransport::new();
    let run = |config: &UpdaterConfig| check(config, &exe, &dir, &transport);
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
    assert!(!dir.join("update.zip").exists());
    fs::set_permissions(&app, fs::Permissions::from_mode(0o755)).unwrap();

    assert!(matches!(run(&config).unwrap(), Status::Ready(_)));
    let ready = staged();
    assert!(!dir.join("update.zip").exists());
    assert!(matches!(run(&config).unwrap(), Status::Ready(_)));
    assert_eq!(ready, staged());

    // Reusing the receipt must still require the pinned team.
    config.trust.mac_team = MacTeamPolicy::TeamId("WRONGTEAM1".into());
    assert!(matches!(run(&config), Err(e) if matches!(e.kind(), UpdateErrorKind::Verification(_))));
    assert!(receipt::read_staged_receipt(&dir).is_none());
    assert_eq!(fs::read(exe).unwrap(), b"installed");
    fs::remove_dir_all(root).unwrap();
}
