# How OpenCode updates on macOS and where GitHub Releases fit

**GitHub hosts copies of OpenCode’s release files. OpenCode’s own service selects the update.** Box could host both downloads and a static update feed on GitHub. OpenCode’s native Rust client uses [`rune-update`][stable], which already has a [GitHub Releases adapter][github].

This source review covers [OpenCode v2.6.4][release] on Apple Silicon as of December 19, 2026. The [development branch][dev] pins a later Rune revision and uses the same [feed and trust settings][dev-config]. Older Electron clients use [YAML feeds][electron]. The bundled [Squirrel helper][squirrel] lets those clients relaunch into Rune during migration.

## First install

Open [`opencode-desktop-mac-arm64.dmg`][assets], drag **OpenCode.app** into Applications and launch the installed copy. OpenCode’s [release script][sign] signs the app and nested executables, submits the app to Apple for notarization and staples the resulting ticket to it. It then builds the ZIP and `.tar.zst` archives and separately signs, notarizes and staples the DMG. [Gatekeeper][cert] checks the downloaded software’s identity and integrity.

The [GitHub publisher][publish] includes the DMG, ZIP and `SHA256SUMS`. It excludes the `.tar.zst` archives and `.ocpatch` files that [OpenCode hosts separately][targets] for in-app updates.

## The next update

1. **Check.** OpenCode [checks automatically][prefs] after launch and normally every ten minutes. It also offers a manual check. [Stable builds][channels] request `https://opencode.ai/update/api/latest/desktop/opencode?current=<version>`. OpenCode Dev uses `dev` and a [separate bundle ID][ids]. The [service][selection] can return a minimum compatible release first or hold back an update during a gradual rollout.
2. **Select.** Rune reads the [JSON response][feed], prefers `macos-arm64-zst` and keeps `macos-arm64` as a ZIP fallback. Its [comparison rule][compare] checks whether the installed SHA-256 matches either archive. Without a recorded hash it compares version strings for equality. This [policy][different] allows an older version or even a rebuild of the same version if its hash differs.
3. **Download and verify.** Rune prepares a separate app bundle by trying a matching [delta patch, then the full archive, then the ZIP][delta]. It checks [size and SHA-256][checks] against the HTTPS feed. Those checks detect corruption. Rune verifies the [bundle ID, code signature, expected Apple team and Gatekeeper approval][verify] and checks the [bundle version][version] against the feed. OpenCode [disables][trust] Rune’s optional Ed25519 signatures and monotonic release sequence checks.
4. **Restart.** When the user chooses [Install and restart][ui], OpenCode [starts the staged executable][handoff] in `--apply-update` mode. This helper waits for the old process to exit and [swaps the bundles][swap] atomically on APFS. It [monitors the new app][supervisor] through its first frame on direct launch and can restore and reopen the previous copy after startup failure. [Install on quit][quit] is optional and skips the immediate launch check.

An interrupted download leaves the installed app intact. On the next run Rune [cleans up partial downloads][cleanup] and can [reverify and reuse][resume] a complete staged bundle. On volumes without atomic swaps, interrupting the [fallback rename][swap] can leave the app missing from its usual path. Reinstall from the DMG in that case. Rune also [offers the DMG][fallback] for read-only or translocated installs.

## Options for Box

**In-app updates** come closest to OpenCode’s workflow. Box could reuse Rune’s macOS installer and [`GitHubReleasesFeed::latest_download`][github]. It fetches `/releases/latest/download/latest.json` and defaults to newer semantic versions. Publish a signed, notarized Apple Silicon DMG for the first install, a full ZIP of the app for updates and the manifest in the same [GitHub release][links]. In `latest.json`, use a versioned ZIP URL under [`darwin-aarch64`][arch]. [Sign the target metadata][signer], embed Box’s public key and [require signature verification and monotonic sequence checks][policy]. This avoids a separate server and patch generator. Box still needs to integrate quit and restart handling, protect the signing key and test interrupted installs.

**Manual replacement** provides a fallback. A **Check for Updates** action could compare the [latest published release][api] with the installed version and open its download page. Rune’s [REST adapter][rest] supports that flow when there’s no manifest. Users quit, replace Box from the DMG and reopen it themselves.

### Apple requirements for either option

[Free registration][free] covers personal testing. For public distribution with Gatekeeper approval, Box needs its own bundle ID and a [Developer ID Application certificate][cert] from the team’s Account Holder. [Apple Developer Program membership][membership] normally costs US$99 per year. Sign with [Hardened Runtime and a secure timestamp][notary], submit with `notarytool` and [staple the ticket][staple] for offline checks.

[stable]: https://github.com/anomalyco/opencode/blob/v2.6.4/packages/desktop/Cargo.toml#L135
[release]: https://github.com/anomalyco/opencode/releases/tag/v2.6.4
[dev]: https://github.com/anomalyco/opencode/blob/b0198aaf0369da467f8395a626fd654b4e081793/packages/desktop/Cargo.toml#L152
[dev-config]: https://github.com/anomalyco/opencode/blob/b0198aaf0369da467f8395a626fd654b4e081793/packages/desktop/features/updater/src/config.rs#L256-L359
[electron]: https://github.com/anomalyco/opencode/blob/v2.6.4/services/update/README.md#desktop-update-feeds
[squirrel]: https://github.com/anomalyco/opencode/blob/v2.6.4/packages/desktop/apps/desktop/scripts/build-app.sh#L60-L63
[assets]: https://github.com/anomalyco/opencode/releases/expanded_assets/v2.6.4
[sign]: https://github.com/anomalyco/opencode/blob/v2.6.4/.github/release/sign-macos-bundle.sh#L348-L391
[cert]: https://developer.apple.com/help/account/certificates/create-developer-id-certificates
[publish]: https://github.com/anomalyco/opencode/blob/v2.6.4/.github/release/publish-github-release.sh#L7-L19
[targets]: https://github.com/anomalyco/opencode/blob/v2.6.4/.github/release/publish-desktop.sh#L348-L361
[prefs]: https://github.com/anomalyco/opencode/blob/v2.6.4/packages/desktop/plugins/updater/plugin.toml#L13-L47
[channels]: https://github.com/anomalyco/opencode/blob/v2.6.4/packages/desktop/features/updater/src/config.rs#L202-L216
[ids]: https://github.com/anomalyco/opencode/blob/v2.6.4/.github/release/sign-macos-bundle.sh#L61-L86
[selection]: https://github.com/anomalyco/opencode/blob/v2.6.4/services/update/src/index.ts#L212-L246
[different]: https://github.com/anomalyco/rune/blob/0762f0724dee1661040455f44d7d7178e71410d8/crates/rune-update/src/feed/anomaly.rs#L79-L96
[feed]: https://github.com/anomalyco/rune/blob/0762f0724dee1661040455f44d7d7178e71410d8/crates/rune-update/src/feed/anomaly.rs#L150-L175
[compare]: https://github.com/anomalyco/rune/blob/0762f0724dee1661040455f44d7d7178e71410d8/crates/rune-update/src/feed/static_json.rs#L546-L573
[delta]: https://github.com/anomalyco/rune/blob/0762f0724dee1661040455f44d7d7178e71410d8/crates/rune-update/src/engine/stage.rs#L23-L145
[checks]: https://github.com/anomalyco/opencode/blob/v2.6.4/packages/desktop/docs/releasing.md#binary-delta-updates-ocpatch-v1
[verify]: https://github.com/anomalyco/rune/blob/0762f0724dee1661040455f44d7d7178e71410d8/crates/rune-update/src/macos/bundle.rs#L282-L332
[version]: https://github.com/anomalyco/rune/blob/0762f0724dee1661040455f44d7d7178e71410d8/crates/rune-update/src/macos/mod.rs#L309-L331
[trust]: https://github.com/anomalyco/opencode/blob/v2.6.4/packages/desktop/features/updater/src/config.rs#L302-L359
[ui]: https://github.com/anomalyco/opencode/blob/v2.6.4/packages/desktop/plugins/updater/locales/en.json#L2-L23
[handoff]: https://github.com/anomalyco/rune/blob/0762f0724dee1661040455f44d7d7178e71410d8/crates/rune-update/src/macos/mod.rs#L417-L465
[swap]: https://github.com/anomalyco/rune/blob/0762f0724dee1661040455f44d7d7178e71410d8/crates/rune-update/src/tx/macos.rs#L271-L393
[supervisor]: https://github.com/anomalyco/rune/blob/0762f0724dee1661040455f44d7d7178e71410d8/crates/rune-update/src/macos/supervisor.rs#L1-L12
[quit]: https://github.com/anomalyco/rune/blob/0762f0724dee1661040455f44d7d7178e71410d8/crates/rune-update/src/macos/supervisor.rs#L543-L550
[cleanup]: https://github.com/anomalyco/rune/blob/0762f0724dee1661040455f44d7d7178e71410d8/crates/rune-update/src/macos/receipt.rs#L142-L180
[resume]: https://github.com/anomalyco/rune/blob/0762f0724dee1661040455f44d7d7178e71410d8/crates/rune-update/src/macos/stage.rs#L40-L103
[fallback]: https://github.com/anomalyco/rune/blob/0762f0724dee1661040455f44d7d7178e71410d8/crates/rune-update/src/macos/mod.rs#L497-L527
[links]: https://docs.github.com/en/repositories/releasing-projects-on-github/linking-to-releases
[api]: https://docs.github.com/en/rest/releases/releases#get-the-latest-release
[rest]: https://github.com/anomalyco/rune/blob/02e5210e07af16fcc6493628802a7a64d0794a0d/crates/rune-update/src/feed/github.rs#L142-L204
[github]: https://github.com/anomalyco/rune/blob/02e5210e07af16fcc6493628802a7a64d0794a0d/crates/rune-update/src/feed/github.rs#L41-L70
[arch]: https://github.com/anomalyco/rune/blob/02e5210e07af16fcc6493628802a7a64d0794a0d/crates/rune-update/src/model.rs#L105-L117
[signer]: https://github.com/anomalyco/rune/blob/02e5210e07af16fcc6493628802a7a64d0794a0d/crates/rune-update/src/bin/rune_update_sign.rs#L48-L74
[policy]: https://github.com/anomalyco/rune/blob/02e5210e07af16fcc6493628802a7a64d0794a0d/crates/rune-update/src/trust.rs#L495-L532
[free]: https://developer.apple.com/support/compare-memberships/
[membership]: https://developer.apple.com/programs/enroll/
[notary]: https://developer.apple.com/documentation/security/notarizing-macos-software-before-distribution
[staple]: https://developer.apple.com/documentation/security/customizing-the-notarization-workflow#Staple-the-ticket-to-your-distribution
