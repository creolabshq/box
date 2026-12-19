use crate::APP;
use rune_update::{
    MacTeamPolicy,
    config::UpdaterConfig,
    feed::{CheckCtx, FeedOutcome, StaticJsonFeed},
    model::{InstallKind, Payload, TargetArch, TargetOs, TargetPlatform, UpdateError},
    store::UpdateStore,
    transport::{HttpRequest, Transport, copy_verified},
    trust::{SignatureMode, TargetSigningMeta, TrustPolicy},
};
use std::{fs, path::Path};

#[cfg(test)]
mod tests;

const REPO: &str = if cfg!(feature = "distribution") {
    "https://github.com/creolabshq/box"
} else {
    "https://github.com/creolabshq/box-release-test"
};
const ZIP: &str = "darwin-aarch64";
const DMG: &str = "macos-arm64-dmg";

pub(super) fn config(version: &str, key: [u8; 32], team: &str) -> UpdaterConfig {
    UpdaterConfig {
        bundle_id: APP.1.into(),
        prewarm: false,
        trust: TrustPolicy {
            ed25519_public_keys: vec![key],
            signature_mode: SignatureMode::Required,
            enforce_monotonic_sequence: true,
            mac_team: MacTeamPolicy::TeamId(team.into()),
            ..Default::default()
        },
        ..UpdaterConfig::new(APP.0, version)
    }
}

pub(super) struct Release {
    pub version: String,
    zip: Payload,
}

impl Release {
    pub fn digest(&self) -> String {
        self.zip.checksum.to_hex()
    }

    pub fn download(
        &self,
        config: &UpdaterConfig,
        transport: &dyn Transport,
        path: &Path,
    ) -> Result<(), UpdateError> {
        let response = transport.get(&HttpRequest {
            url: self.zip.url.clone(),
            headers: vec![("User-Agent".into(), config.effective_user_agent())],
            timeout: Some(config.effective_download_timeout()),
        })?;
        if response.status != 200 {
            return Err(UpdateError::io("Could not download Box"));
        }
        let mut file = fs::File::create_new(path).map_err(|e| UpdateError::io(e.to_string()))?;
        copy_verified(
            response.body,
            &mut file,
            self.zip.size,
            self.zip.checksum,
            |_, _| {},
        )
        .map(|_| ())
        .inspect_err(|_| {
            let _ = fs::remove_file(path);
        })
    }
}

// Neither URL is signed. Only open the installer we publish for this exact version and edition.
pub(super) fn installer(version: &str) -> String {
    format!("{REPO}/releases/download/v{version}/Box-mac-arm64.dmg")
}

fn invalid() -> UpdateError {
    UpdateError::verification("Invalid Box release")
}

fn sequence(version: &str) -> Result<u64, UpdateError> {
    let mut parts = version.split('.');
    let mut next = || parts.next()?.parse::<u64>().ok();
    let (Some(major), Some(minor), Some(patch)) = (next(), next(), next()) else {
        return Err(invalid());
    };
    if minor >= 1000 || patch >= 1000 || version != format!("{major}.{minor}.{patch}") {
        return Err(invalid());
    }
    major
        .checked_mul(1_000_000)
        .and_then(|n| n.checked_add(minor * 1000 + patch))
        .ok_or_else(invalid)
}

// Rune also accepts flat manifests, alternate checksums and patches. Box ships full archives only.
fn validate_manifest(body: &str) -> Result<(), UpdateError> {
    let doc = rune_json::parse_with(
        body,
        rune_json::ParseOptions::new().reject_duplicate_keys(true),
    )
    .map_err(|_| invalid())?;
    let root = doc.root();
    let release = root.get("release").ok_or_else(invalid)?;
    if root.get("schema").and_then(|n| n.as_u64()) != Some(1) {
        return Err(invalid());
    }
    for entry in [root, release] {
        for field in ["draft", "prerelease"] {
            if entry
                .get(field)
                .is_some_and(|flag| flag.as_bool() != Some(false))
            {
                return Err(invalid());
            }
        }
    }
    let targets = release.get("targets").ok_or_else(invalid)?;
    for key in [ZIP, DMG] {
        let target = targets.get(key).ok_or_else(invalid)?;
        if target.get("sha256").is_none()
            || ["checksum", "sha512", "patches"]
                .iter()
                .any(|field| target.get(field).is_some())
        {
            return Err(invalid());
        }
    }
    Ok(())
}

pub(super) fn latest(
    config: &UpdaterConfig,
    transport: &dyn Transport,
    store: &dyn UpdateStore,
) -> Result<Option<Release>, UpdateError> {
    let feed = StaticJsonFeed::new(format!("{REPO}/releases/latest/download/latest.json"))
        .with_expected_identity("box", "desktop", "stable");
    let ctx = CheckCtx {
        transport,
        platform: TargetPlatform {
            os: TargetOs::Macos,
            arch: TargetArch::Aarch64,
            install: InstallKind::MacosApp,
        },
        // Authenticate older releases too. Rune's up-to-date shortcut would hide a rollback.
        current_version: "0.0.0",
        installed_sha256: None,
        build_channel: config.build_channel,
        feed_channel: &config.feed_channel,
        rollout_bucket: 0,
        preferred_targets: &[ZIP, DMG],
        cache: None,
    };
    let manifest = ctx.fetch_manifest_cached(
        feed.manifest_url(),
        &[("User-Agent".into(), config.effective_user_agent())],
    )?;
    validate_manifest(&manifest.body)?;
    let FeedOutcome::Available(candidate) = feed.parse_body(&manifest.body, &ctx, false)? else {
        return Err(invalid());
    };
    let version = candidate.offer.version;
    let number = sequence(&version)?;
    let current = sequence(&config.current_version)?;
    if number == 0
        || candidate.offer.sequence != Some(number)
        || candidate.target_key != ZIP
        || candidate.fallback_target_key.as_deref() != Some(DMG)
        || candidate.required
        || candidate.rollout_percent != 100
    {
        return Err(invalid());
    }
    let zip = candidate.offer.payload.ok_or_else(invalid)?;
    let dmg = candidate.fallback.ok_or_else(invalid)?;
    if dmg.url != installer(&version)
        || zip.url != format!("{REPO}/releases/download/v{version}/Box-mac-arm64.zip")
    {
        return Err(invalid());
    }
    // Keep the two signed digests independently and commit them together.
    let mut state = store.load()?;
    let mut changed = false;
    for (target_key, payload, scope) in
        [(ZIP, &zip, "stable"), (DMG, &dmg, "stable/macos-arm64-dmg")]
    {
        let next = config
            .trust
            .verify_target(
                TargetSigningMeta {
                    app: &candidate.app,
                    artifact: &candidate.artifact,
                    channel: &candidate.channel,
                    sequence: number,
                    version: &version,
                    target_key,
                    size: payload.size,
                    checksum: payload.checksum,
                },
                payload.signature.as_deref(),
                state.sequence_for_channel(scope, "stable"),
            )?
            .ok_or_else(invalid)?;
        changed |= state.record_channel_sequence(scope, "stable", next);
    }
    if changed {
        store.save(&state)?;
    }
    Ok((number > current).then_some(Release { version, zip }))
}
