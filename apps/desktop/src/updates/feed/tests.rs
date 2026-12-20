use super::*;
use rune_update::{
    packaging::{
        ManifestBuildInput, TargetArtifactInput, build_and_sign_manifest, sha256_checksum,
    },
    store::FileUpdateStore,
    transport::{HttpRequest, HttpResponse, TransportError},
    trust::public_key_from_secret,
};
use std::io::Cursor;

const KEY: [u8; 32] = [7; 32];

struct Manifest(String);

impl Transport for Manifest {
    fn get(&self, request: &HttpRequest) -> Result<HttpResponse, TransportError> {
        assert_eq!(
            request.url,
            format!("{REPO}/releases/latest/download/latest.json")
        );
        Ok(HttpResponse {
            status: 200,
            headers: vec![],
            body: Box::new(Cursor::new(self.0.clone())),
        })
    }
}

fn release(version: &str, sequence: u64) -> ManifestBuildInput {
    let target = |name: &str, extension: &str| TargetArtifactInput {
        target_key: name.into(),
        url: format!("{REPO}/releases/download/v{version}/Box-mac-arm64.{extension}"),
        size: extension.len() as u64,
        checksum: sha256_checksum(extension.as_bytes()),
        patches: vec![],
    };
    ManifestBuildInput {
        app: "box".into(),
        artifact: "desktop".into(),
        channel: "stable".into(),
        version: version.into(),
        sequence,
        rollout_percent: 100,
        required: false,
        notes: None,
        targets: vec![
            target("darwin-aarch64", "zip"),
            target("macos-arm64-dmg", "dmg"),
        ],
    }
}

fn signed(input: &ManifestBuildInput) -> Manifest {
    Manifest(build_and_sign_manifest(input, Some(&KEY)).unwrap())
}

fn installed() -> UpdaterConfig {
    config("0.0.2", public_key_from_secret(&KEY), "ABCDEFGHIJ")
}

#[test]
fn older_is_current_until_a_newer_signed_release_has_been_seen() {
    let dir = std::env::temp_dir().join(format!("box-feed-{}", std::process::id()));
    std::fs::create_dir(&dir).unwrap();
    let check = |input: &ManifestBuildInput| {
        let store = FileUpdateStore::new(dir.join("updates.json"));
        latest(&installed(), &signed(input), &store)
    };
    assert!(check(&release("0.0.1", 1)).unwrap().is_none());
    let newer = release("0.0.3", 3);
    assert_eq!(check(&newer).unwrap().unwrap().offer.version, "0.0.3");
    assert!(check(&newer).unwrap().is_some());
    assert!(check(&release("0.0.1", 1)).is_err());
    for index in 0..2 {
        let mut changed = newer.clone();
        changed.targets[index].checksum = sha256_checksum(b"bad");
        assert!(check(&changed).is_err());
    }
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn rejects_invalid_metadata_before_trusting_either_target() {
    let store = rune_update::store::MemoryUpdateStore::default();
    let check = |feed: &Manifest| latest(&installed(), feed, &store);
    let valid = release("0.0.4", 4);
    let other_key = Manifest(build_and_sign_manifest(&valid, Some(&[8; 32])).unwrap());
    assert!(check(&other_key).is_err());
    let unsigned = Manifest(build_and_sign_manifest(&valid, None).unwrap());
    assert!(check(&unsigned).is_err());
    for edit in [
        |m: &mut ManifestBuildInput| m.app = "tool".into(),
        |m: &mut ManifestBuildInput| m.artifact = "cli".into(),
        |m: &mut ManifestBuildInput| m.channel = "beta".into(),
        |m: &mut ManifestBuildInput| m.targets[0].target_key = "darwin-x86_64".into(),
        |m: &mut ManifestBuildInput| m.sequence = 5,
        |m: &mut ManifestBuildInput| m.targets[1].url = "https://example.org/Box.dmg".into(),
    ] {
        let mut bad = valid.clone();
        edit(&mut bad);
        assert!(check(&signed(&bad)).is_err(), "{bad:?}");
    }
    for (version, sequence) in [
        ("0.0.5-rc.1", 5),
        ("0.1.000", 1000),
        ("0.1.1000", 2000),
        ("0.1000.0", 1_000_000),
        ("18446744073710.0.0", 1),
    ] {
        assert!(
            check(&signed(&release(version, sequence))).is_err(),
            "{version}"
        );
    }
    let body = signed(&valid).0;
    for altered in [
        "{".into(),
        body.replacen('{', "{\"sequence\":99,", 1),
        body.replace("\"release\": {", "\"release\": {\"draft\":true,"),
        body.replacen('{', "{\"prerelease\":true,", 1),
        body.replace("/releases/download/", "/releases/download/../../"),
        body.replace("\"size\": 3", "\"patches\": [], \"size\": 3"),
        body.replace("\"size\": 3", "\"sha512\": \"bad\", \"size\": 3"),
        body.replace("\"size\": 3", "\"size\": 4"),
        body.replace(
            &sha256_checksum(b"dmg").to_hex(),
            &sha256_checksum(b"bad").to_hex(),
        ),
    ] {
        assert!(check(&Manifest(altered)).is_err());
    }
    assert!(store.load().unwrap().sequences_by_channel.is_empty());
    assert!(check(&signed(&release("0.0.3", 3))).unwrap().is_some());
}

#[test]
fn offline_checks_leave_the_last_verified_release_alone() {
    struct Offline;
    impl Transport for Offline {
        fn get(&self, _: &HttpRequest) -> Result<HttpResponse, TransportError> {
            Err(TransportError::Network("offline".into()))
        }
    }
    let store = rune_update::store::MemoryUpdateStore::default();
    latest(&installed(), &signed(&release("0.0.3", 3)), &store).unwrap();
    let result = latest(&installed(), &Offline, &store);
    assert!(
        matches!(result, Err(e) if matches!(e.kind(), rune_update::model::UpdateErrorKind::Io(_)))
    );
    assert!(latest(&installed(), &signed(&release("0.0.2", 2)), &store).is_err());
}

#[test]
fn a_failed_rollout_bucket_write_keeps_its_io_error() {
    use crate::updates::stage;
    use rune_update::model::UpdateErrorKind;
    use std::{fs, os::unix::fs::PermissionsExt, path::PathBuf, sync::Arc};

    struct ReadOnly(PathBuf, Manifest);
    impl Transport for ReadOnly {
        fn get(&self, req: &HttpRequest) -> Result<HttpResponse, TransportError> {
            fs::set_permissions(&self.0, fs::Permissions::from_mode(0o500)).unwrap();
            self.1.get(req)
        }
    }

    let root = std::env::temp_dir().join(format!("box-store-{}", std::process::id()));
    let exe = stage::test_install(&root, "0.0.2");
    let dir = root.join("Updates");
    let store = FileUpdateStore::new(dir.join("updater-store.json"));
    let manifest = signed(&release("0.0.3", 3));
    // The sequence is already trusted. Only Rune's first rollout bucket needs a write.
    latest(&installed(), &manifest, &store).unwrap();
    let before = store.load().unwrap();
    assert!(before.rollout_bucket.is_none());
    let transport = Arc::new(ReadOnly(dir.clone(), manifest));
    let result = stage::check(&installed(), &exe, &dir, transport, true);
    fs::set_permissions(&dir, fs::Permissions::from_mode(0o700)).unwrap();
    assert_eq!(store.load().unwrap(), before);
    assert_eq!(fs::read(exe).unwrap(), b"installed");
    fs::remove_dir_all(root).unwrap();
    assert!(matches!(result, Err(e) if matches!(e.kind(), UpdateErrorKind::Io(_))));
}

#[test]
fn unavailable_or_interrupted_downloads_differ_from_tampering_and_leave_no_zip() {
    use crate::updates::{schedule::Status, stage};
    use rune_update::model::UpdateErrorKind;
    use std::{fs, sync::Arc};
    struct Zip(u16, &'static [u8]);
    impl Transport for Zip {
        fn get(&self, req: &HttpRequest) -> Result<HttpResponse, TransportError> {
            if req.url.ends_with("/latest.json") {
                return signed(&release("0.0.3", 3)).get(req);
            }
            assert_eq!(
                req.url,
                format!("{REPO}/releases/download/v0.0.3/Box-mac-arm64.zip")
            );
            Ok(HttpResponse {
                status: self.0,
                headers: vec![],
                body: Box::new(self.1),
            })
        }
    }
    let root = std::env::temp_dir().join(format!("box-zip-{}", std::process::id()));
    let exe = stage::test_install(&root, "0.0.2");
    let dir = root.join("Updates");
    let check = |source| {
        let result = stage::check(&installed(), &exe, &dir, Arc::new(source), true);
        assert!(
            fs::read_dir(&dir)
                .unwrap()
                .all(|e| e.unwrap().path().is_file())
        );
        assert_eq!(fs::read(&exe).unwrap(), b"installed");
        result
    };
    for source in [Zip(404, b""), Zip(200, b"zi")] {
        assert!(matches!(check(source).unwrap(), Status::Download(v) if v == "0.0.3"));
    }
    for source in [Zip(200, b"bad"), Zip(200, b"zip!")] {
        assert!(
            matches!(check(source), Err(e) if matches!(e.kind(), UpdateErrorKind::Verification(_)))
        );
    }
    fs::remove_dir_all(root).unwrap();
}

#[test]
fn a_release_that_could_not_start_waits_for_a_manual_check_and_two_failed_swaps_offer_the_dmg() {
    use crate::updates::{schedule::Status, stage};
    use rune_update::{macos::receipt, store::ApplyFailureKind};
    use std::{
        fs,
        sync::{
            Arc,
            atomic::{AtomicUsize, Ordering},
        },
    };

    // Answers the manifest and counts attempts to download the ZIP, which all fail.
    struct Zips(AtomicUsize);
    impl Transport for Zips {
        fn get(&self, req: &HttpRequest) -> Result<HttpResponse, TransportError> {
            if req.url.ends_with("/latest.json") {
                return signed(&release("0.0.3", 3)).get(req);
            }
            self.0.fetch_add(1, Ordering::SeqCst);
            Ok(HttpResponse {
                status: 404,
                headers: vec![],
                body: Box::new(&b""[..]),
            })
        }
    }

    let root = std::env::temp_dir().join(format!("box-failed-{}", std::process::id()));
    let exe = stage::test_install(&root, "0.0.2");
    let dir = root.join("Updates");
    let digest = sha256_checksum(b"zip").to_hex();
    // What Rune's helper leaves behind once Box has exited.
    let fail = |kind| {
        receipt::record_apply_failure_classified(&dir, "0.0.3", Some(&digest), kind, "failed");
        stage::recover(&dir, "0.0.2").unwrap().map(|f| f.kind)
    };
    let check = |manual: bool| {
        let zips = Arc::new(Zips(AtomicUsize::new(0)));
        let status = stage::check(&installed(), &exe, &dir, zips.clone(), !manual).unwrap();
        let version = match status {
            Status::Current => None,
            Status::Download(version) => Some(version),
            _ => panic!("unexpected status"),
        };
        (version, zips.0.load(Ordering::SeqCst) > 0)
    };
    let downloaded = (Some("0.0.3".to_owned()), true);
    assert_eq!(
        fail(ApplyFailureKind::ReplacementCrashed),
        Some(ApplyFailureKind::ReplacementCrashed)
    );
    assert!(stage::recover(&dir, "0.0.2").unwrap().is_none());
    assert_eq!(check(false), (None, false));
    assert_eq!(check(true), downloaded);

    fail(ApplyFailureKind::MechanismBlocked);
    assert_eq!(check(false), downloaded);
    fail(ApplyFailureKind::MechanismBlocked);
    for manual in [false, true] {
        assert_eq!(check(manual), (Some("0.0.3".to_owned()), false));
    }
    assert_eq!(fs::read(exe).unwrap(), b"installed");
    fs::remove_dir_all(root).unwrap();
}
