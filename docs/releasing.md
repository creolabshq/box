# Release Box

The [Release workflow](../.github/workflows/release.yml) publishes one version of Box from
`main`. It makes the installer and the update from the same signed app. In `creolabshq/box`
it releases **Box**. In `creolabshq/box-release-test` it builds **Box Dev** for acceptance
tests. Both builds embed the repository's `UPDATE_PUBLIC_KEY` and `APPLE_TEAM_ID` and
check only that repository's stable feed. The workflow in other repositories and the
default local command `scripts/bundle` produce **Box Dev** with updates off.

## What the workflow does

1. **Build.** A GitHub-hosted Apple Silicon runner without secrets finds the highest
   `vX.Y.Z` tag and applies the bump. It writes X.Y.Z into [the desktop manifest](../apps/desktop/Cargo.toml)
   so the bundle, About Box and the rail show it. It builds the app, Rune's signing tool and the
   `verify-manifest` example, then records the SHA-256 digest of the archive.
2. **Sign.** This job runs only after you approve the `release` environment. It checks the
   digest and imports the Developer ID certificate into a temporary keychain. It signs the
   app with Hardened Runtime, a secure timestamp and no entitlements, then notarizes and
   staples it. That exact app goes into `Box-mac-arm64.zip` and, beside an Applications
   shortcut, into `Box-mac-arm64.dmg`. The job signs, notarizes and staples the DMG. It
   signs `latest.json` with the update key and writes `SHA256SUMS`.
3. **Check.** On macOS 15 and macOS 26, [`scripts/check-release`](../scripts/check-release)
   checks the checksums, the manifest signature and contents, the notarized DMG, and the
   identical stapled app in the DMG and the ZIP. It also checks the app's signature,
   linkage, entitlements and Gatekeeper approval.
4. **Publish.** This job can only write repository contents. It stops if the tag or a
   release of this version exists. It creates a draft `vX.Y.Z` with your notes and uploads
   the four assets. It compares GitHub's size and SHA-256 of each asset with the signed
   files. It then publishes the release without making it latest, downloads the public
   assets and checks them again. Only then does it mark the release latest. It confirms
   that the installer and manifest links under `releases/latest/download/` lead to it.

The manifest signs app `box`, artifact `desktop`, channel `stable`, the version, the
sequence and, for each target, its size and SHA-256. Its URLs point into the release's own
tag.

| Asset | Purpose | Manifest target |
| --- | --- | --- |
| `Box-mac-arm64.dmg` | First installation and manual recovery | `macos-arm64-dmg` |
| `Box-mac-arm64.zip` | The stapled app for updates | `darwin-aarch64` |
| `latest.json` | The signed update manifest | — |
| `SHA256SUMS` | Manual checks of the other three files | — |

### Versions

The first release is 0.0.1, 0.1.0 or 1.0.0. The update sequence is
major × 1,000,000 + minor × 1,000 + patch, so the workflow refuses a minor or patch
of 1000 or more. To get past 999, bump the next component instead.

## Set up a repository

Do these steps once in `creolabshq/box` and once in `creolabshq/box-release-test`.

1. In **Settings › Environments**, create `release`. Add yourself as a required reviewer.
   Under **Deployment branches and tags**, allow only `main`.
2. Add these secrets to the `release` environment, not to the repository.

   | Secret | Value |
   | --- | --- |
   | `DEVELOPER_ID_CERTIFICATE` | Base64 of a `.p12` export of the Developer ID Application certificate and its private key |
   | `DEVELOPER_ID_CERTIFICATE_PASSWORD` | The password of that `.p12` file |
   | `APP_STORE_CONNECT_KEY` | The contents of the App Store Connect API key (`AuthKey_….p8`) |
   | `APP_STORE_CONNECT_KEY_ID` | The ID of that key |
   | `APP_STORE_CONNECT_ISSUER_ID` | The issuer ID of that key |
   | `UPDATE_SIGNING_SEED` | The Ed25519 update signing seed of this repository (see below) |

3. Add two repository variables: `APPLE_TEAM_ID` (the 10-character Team ID of the
   certificate) and `UPDATE_PUBLIC_KEY` (the public key of this repository's seed).
4. In `creolabshq/box`, enable **Settings › General › Releases › Enable release
   immutability**. Keep `creolabshq/box-release-test` mutable, so that a rejection test can
   publish the same version again with different bytes.

For example, from a folder outside the repository:

```sh
base64 -i DeveloperID.p12 | gh secret set DEVELOPER_ID_CERTIFICATE --env release -R creolabshq/box
gh secret set APP_STORE_CONNECT_KEY --env release -R creolabshq/box < AuthKey_ABC123.p8
gh variable set APPLE_TEAM_ID -R creolabshq/box --body ABCDE12345
```

Both repositories use the same Apple Developer ID, because notarization needs it. Each
repository has its own update signing seed.

### Create an update signing key

Box Dev trusts the test key and Box trusts the release key. Never put the release seed in
the test repository or on a test machine.

From the repository root, build Rune's signing tool from the Rune revision the app uses:

```sh
cargo install --locked --git https://github.com/anomalyco/rune \
  --rev "$(grep -o 'anomalyco/rune?rev=[0-9a-f]*' Cargo.lock | sort -u | cut -d = -f 2)" \
  rune-update --no-default-features --features manifest-sign --bin rune-update-sign
```

Then create the key in a folder outside the repository:

1. Run `rune-update-sign keygen --out box-update.seed`. Keep the printed
   `public_key_base64`.
2. Save the seed file in 1Password as **Box update signing seed (release)**, or
   **(test)** for the test key.
3. Run `gh secret set UPDATE_SIGNING_SEED --env release -R <repository> < box-update.seed`.
4. Run `gh variable set UPDATE_PUBLIC_KEY -R <repository> --body <public_key_base64>`.
5. Delete `box-update.seed`.

Installed copies of Box accept only updates signed with the release key. If the seed is
lost, no update can reach them. Every user must then reinstall Box from a DMG that trusts
a new key. Keep the 1Password backup.

## Publish a release

1. In **Actions › Release**, click **Run workflow** on `main`. Choose `patch`, `minor` or
   `major` and enter the release notes. For notes on several lines, use the command line:

   ```sh
   gh workflow run release.yml -R creolabshq/box -f bump=patch -f notes="$(cat notes.md)"
   ```

2. When the sign job waits for review, approve the `release` deployment.
3. When the workflow finishes, the release is latest and the
   [Download for Mac](https://github.com/creolabshq/box/releases/latest/download/Box-mac-arm64.dmg)
   link in the README installs it.

### If a release stops

| Where it stops | Result | Next step |
| --- | --- | --- |
| Build, sign or check | Nothing is published. | Fix the cause and run the workflow again. |
| Upload | A draft without a tag can remain. The previous latest release is unchanged. | Delete the draft (`gh release delete vX.Y.Z`), then run again. |
| Check of the published downloads | The release is public but not latest. The previous latest release is unchanged. | Release a higher version with the fix. |
| Confirmation of the latest links | The release is latest, but a link does not lead to it yet. | Open the links. If one still fails, release a higher version. |

Box releases are immutable, so you cannot replace a bad release. Fix it by publishing a
higher version.

## Rehearse with Box Dev

Rehearse in `creolabshq/box-release-test`, a public, mutable copy of this repository with
its own `release` environment and test key. Only Box Dev, its test feed and its test key
take part. Box releases and installed copies of Box stay unchanged.

1. Push the commit to rehearse to the test repository's `main`:
   `git push git@github.com:creolabshq/box-release-test.git HEAD:main`.
   If Git refuses it because an earlier rehearsal or a squash merge left a different
   history, make sure no rehearsal is running there. Then replace that history, but only if
   it has not changed since you fetched it:

   ```sh
   test=git@github.com:creolabshq/box-release-test.git
   git fetch "$test" main
   git push --force-with-lease=main:"$(git rev-parse FETCH_HEAD)" "$test" HEAD:main
   ```

2. Run the workflow in the test repository. It builds **Box Dev**, and its manifest URLs
   point into the test repository.
3. To republish a version for a rejection test, delete the release and its tag:
   `gh release delete v0.0.3 --cleanup-tag -R creolabshq/box-release-test`.
   After republishing, choose **Check for Updates…** again. The installer button
   opens a versioned link in the browser. Box cannot check the bytes the browser
   downloads, and the same link can now point to a different DMG.

### Check a signed update on a development Mac

To build the acceptance edition locally, set `UPDATE_PUBLIC_KEY` and `APPLE_TEAM_ID`
from the test repository and run `scripts/bundle acceptance`. This replaces the local
`target/Box Dev.app` with a build that checks the test feed. Run `scripts/bundle`
again to return to the default build.

Once a signed test release is available, run this from the repository root on Apple Silicon.
The test uses a temporary Box Dev bundle with version 0.0.0. It checks that Box offers
the installer if the bundle is read-only or the staging receipt cannot be saved.
It stages the latest test release, verifies it with Gatekeeper, reuses it and checks
that changing the trusted team prevents reuse. Neither app runs during the test.

```sh
repo=creolabshq/box-release-test
UPDATE_PUBLIC_KEY="$(gh variable get UPDATE_PUBLIC_KEY -R "$repo")" \
APPLE_TEAM_ID="$(gh variable get APPLE_TEAM_ID -R "$repo")" \
  cargo test --locked -p box-desktop --release --features acceptance stage_box_dev_release -- --ignored
```

### Accept installation, updates and recovery

Follow [Accept Box Dev updates](acceptance.md) on a clean Apple Silicon virtual machine
without developer tools. It installs 0.0.2 from Safari, updates it to 0.0.3 and checks
each fallback and recovery case.
