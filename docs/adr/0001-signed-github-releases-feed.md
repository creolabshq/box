# Box updates itself from a signed manifest on GitHub Releases

Box has no update server. Each installed copy reads `latest.json` from the latest GitHub release of `creolabshq/box`. It installs only a build that Box's Developer ID team signed and Gatekeeper accepts, and whose app, artifact, channel, sequence, version, target, size and SHA-256 match a manifest entry signed with Box's own Ed25519 key. OpenCode trusts Apple's checks alone because its own HTTPS service chooses the release. Box keeps the signature so that no one without the seed can change those fields: a changed download URL can redirect the download but cannot change the bytes Box accepts. Box also refuses a sequence lower than the last one it has seen, which detects a rollback on an install that already saw the newer manifest; it does not detect a feed that keeps serving an earlier release, and a fresh install has no baseline. The feed URL, the public key, the bundle ID `com.joancaron.box` and the Team ID are built into every installed copy, so changing any of them strands existing installs until they reinstall from the DMG.

## Considered Options

- **Apple's checks only, as in OpenCode**: one fewer secret and no key backup, but nothing detects an edited manifest or a rollback below the last sequence seen.
