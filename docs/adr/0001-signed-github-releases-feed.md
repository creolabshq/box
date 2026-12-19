# Box updates itself from a signed manifest on GitHub Releases

Box has no update server. Each installed copy reads `latest.json` from the latest GitHub release of `creolabshq/box`, and installs only a build that Box's Developer ID team signed, that Gatekeeper accepts, and that a manifest signed with Box's own Ed25519 key names. OpenCode trusts Apple's checks alone because its own HTTPS service chooses the release. Box keeps the Ed25519 signature and a monotonic sequence, so that a manifest edited or replayed by someone without the seed is rejected rather than trusted. The feed URL, the public key, the bundle ID `com.joancaron.box` and the Team ID are built into every installed copy, so changing any of them strands existing installs until they reinstall from the DMG.

## Considered Options

- **Apple's checks only, as in OpenCode**: one fewer secret and no key backup, but nothing detects an edited, replayed or frozen manifest.
