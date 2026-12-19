# Box

Box encodes text as standard Base64 and decodes it back on an Apple
Silicon Mac running macOS 15 or later. Conversion stays on the Mac. Box
saves no conversion history.

## Install Box

**[Download for Mac](https://github.com/creolabshq/box/releases/latest/download/Box-mac-arm64.dmg)**

1. Open the downloaded `Box-mac-arm64.dmg`.
2. Drag **Box** onto **Applications**.
3. Open Box from Applications. macOS asks you to confirm that you want to
   open an app downloaded from the internet. Click **Open**.

Box opens on Home. It needs no account, no extra permissions and no other
software. **Box › About Box** and the bottom of the left rail show the
installed version. You can also open Box directly from the disk image.

## Check for updates

Box checks GitHub Releases in the background. To check now, choose
**Box › Check for Updates…**. Box downloads and verifies newer releases
without sending any text or conversion results to GitHub.

If the download fails or you run Box from the disk image, click
**Download Box X.Y.Z** above the installed version to download the installer
in your browser.
You can keep working offline.

## Build and open Box Dev

Box Dev runs beside Box under its own identity. The default build below
makes no update requests. Only [acceptance builds](docs/releasing.md#rehearse-with-box-dev)
check the Box Dev test feed.

Install the Xcode Command Line Tools and [rustup](https://rustup.rs/).
From the repository root, run

```sh
scripts/bundle
open "target/Box Dev.app"
```

The first build downloads the Rust toolchain and the locked dependencies.
The resulting app needs only macOS. It uses a local ad hoc signature and the
bundle ID `com.joancaron.box.dev`, separate from Box (`com.joancaron.box`).

On Home, choose **Base64** or click **Tools**. Type or paste into **Text**.
Use **Copy result** or ⌘↩ to copy the full result. You can also select
text in either field and press ⌘C. To decode, choose **Decode** or press
⌘D, then paste the Base64. The input stays when you change direction.
Decode ignores spaces, tabs and line breaks. **Clear** discards the session
and its undo history. It leaves the clipboard unchanged. Home keeps the
session in memory until you close the window or quit.

Press ⌘B on Base64 to show or hide the Tools drawer. Below 640 pt, the
drawer overlays the editor. You can also close this overlay with Escape
or by clicking the dimmed area. In either navigation list, use ↑ and ↓
to select a page. Press Return on Tools or Base64 to focus the input.

Choose **View › Appearance** to follow macOS or keep Box in Light or Dark
mode. Box and Box Dev save this preference separately.

If another app replaces the clipboard during a paste, Box may add or miss
a leading U+FEFF (byte order mark). Copy the original text again and paste
it while the clipboard is stable.

Rune keeps the last word or line deleted with shortcuts such as ⌥⌫ or ⌃K
in a separate buffer in memory. Clear cannot erase that buffer, so Box
blocks the macOS command that restores its contents (⌃Y). Quit Box Dev
to discard the buffer.

## Check the build

```sh
cargo fmt --all -- --check
cargo clippy --locked --all-targets -- -D warnings
cargo test --locked --release
scripts/test-next-version
scripts/bundle
scripts/check-bundle
```

To exercise the packaged app offline, quit Box Dev and run this command.
It denies network access to this process only.

```sh
sandbox-exec -p '(version 1) (allow default) (deny network*)' \
  "target/Box Dev.app/Contents/MacOS/Box Dev"
```

To check a failed write, quit Box Dev and run it with pasteboard access
blocked. Type a letter and click **Copy result**. The app should keep the
result and explain how to copy a selection with ⌘C.

```sh
sandbox-exec -p '(version 1) (allow default) (deny network*) (deny mach-lookup (global-name "com.apple.pasteboard.1"))' \
  "target/Box Dev.app/Contents/MacOS/Box Dev"
```

## Release Box

The release owner publishes Box with the Release workflow. See
[Release Box](docs/releasing.md).
