//! Verifies every target signature in a Box update manifest with Rune's own Ed25519 checks,
//! then prints what the manifest says: one line for the release and one line per target.
//! `scripts/check-release` compares that listing with the files it describes.
//!
//! Usage: verify-manifest <latest.json> <public key in standard Base64>

use std::process::ExitCode;

use rune_base64::STANDARD;
use rune_json::Node;
use rune_update::model::Checksum;
use rune_update::trust::{TargetSigningMeta, target_signing_message, verify_signature_strict};

fn main() -> ExitCode {
    match verify(&std::env::args().skip(1).collect::<Vec<_>>()) {
        Ok(listing) => {
            print!("{listing}");
            ExitCode::SUCCESS
        }
        Err(message) => {
            eprintln!("verify-manifest: {message}");
            ExitCode::FAILURE
        }
    }
}

fn verify(args: &[String]) -> Result<String, String> {
    let [path, key] = args else {
        return Err("usage: verify-manifest <latest.json> <public key in standard Base64>".into());
    };
    let key: [u8; 32] = STANDARD
        .decode(key.trim())
        .ok()
        .and_then(|key| key.try_into().ok())
        .ok_or("the public key must be 32 bytes in standard Base64")?;
    let body = std::fs::read_to_string(path).map_err(|e| format!("cannot read {path}: {e}"))?;
    let doc = rune_json::parse(&body).map_err(|e| format!("malformed manifest: {e}"))?;
    let root = doc.root();
    if root.get("schema").and_then(Node::as_u64) != Some(1) {
        return Err("expected schema 1".into());
    }
    let release = field(root, "release")?;
    let (app, artifact, channel) = (
        text(root, "app")?,
        text(root, "artifact")?,
        text(root, "channel")?,
    );
    let sequence = number(root, "sequence")?;
    let version = text(release, "version")?;
    // Rune reads a missing rollout as 100% and a missing `required` as false.
    let rollout = release
        .get("rollout_percent")
        .map_or(Some(100), Node::as_u64);
    let required = release.get("required").map_or(Some(false), Node::as_bool);
    let (Some(rollout), Some(required)) = (rollout, required) else {
        return Err("rollout_percent must be a number and required a boolean".into());
    };
    let mut listing =
        format!("{app} {artifact} {channel} {sequence} {version} {rollout} {required}\n");

    let targets = field(release, "targets")?
        .iter_object()
        .ok_or("targets must be an object")?;
    for (target_key, target) in targets {
        // Box publishes full archives only. A patch would need its own signature check.
        if target.get("patches").is_some() {
            return Err(format!("{target_key} has patches"));
        }
        let (url, size) = (text(target, "url")?, number(target, "size")?);
        let checksum =
            Checksum::from_hex_sha256(text(target, "sha256")?).map_err(|e| e.to_string())?;
        let message = target_signing_message(TargetSigningMeta {
            app,
            artifact,
            channel,
            sequence,
            version,
            target_key,
            size,
            checksum,
        })
        .map_err(|e| e.to_string())?;
        verify_signature_strict(&[key], &message, text(target, "signature")?)
            .map_err(|e| format!("{target_key}: {e}"))?;
        listing += &format!("{target_key} {url} {size} {}\n", checksum.to_hex());
    }
    Ok(listing)
}

fn field<'a>(node: Node<'a>, name: &str) -> Result<Node<'a>, String> {
    node.get(name).ok_or_else(|| format!("missing {name}"))
}

fn text<'a>(node: Node<'a>, name: &str) -> Result<&'a str, String> {
    field(node, name)?
        .as_str()
        .ok_or_else(|| format!("{name} must be a string"))
}

fn number(node: Node<'_>, name: &str) -> Result<u64, String> {
    field(node, name)?
        .as_u64()
        .ok_or_else(|| format!("{name} must be a whole number"))
}
