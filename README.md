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

Box opens on Home. Base64 needs no account, extra permissions or other
software. **Box › About Box** and the bottom of the left rail show the
installed version. You can also open Box directly from the disk image.

## Connect to T3 Code

1. In T3 Code on this Mac, open **Settings → Sharing & access** and copy the MCP URL.
2. In Box, open **Agent activity** from the left rail. Choose
   **T3 Code** and **Paste MCP URL**. Check that the server belongs to this Mac.
3. Select **Continue in T3 Code** and approve access in your browser.
   **Read only** is sufficient. You can keep using Base64 during approval.

Open **Manage connection** to see the server and expiry date or to
**Disconnect**. Access lasts up to 30 days. Box and Box Dev store separate
grants in the local Keychain. If Box cannot confirm revocation, revoke that
edition’s entry in T3 Code under **Settings → Sharing & access**.

Box restores access silently at launch. If Keychain needs permission,
open **Agent activity** and select **Retry**. If macOS asks, choose
**Always Allow** to remember this app for the saved connection. Until
you grant access, Box leaves the connection in Keychain and pauses
activity checks. You still need to renew an expired T3 Code grant.

## See main threads across machines

After you connect, **Agent activity** shows the main threads of all
projects on this Mac and the machines linked directly to it in T3 Code.
Choose **Kanban** to group them by status or **List** to see them in rows.
Box starts in Kanban. Box and Box Dev each remember your last choice.

With the view switch in focus, use Left and Right to change views. Press
Down or Return to reach the last thread you focused in this session, or
the first available thread. Use Up and Down to move through threads and
Left and Right to move between populated columns. Escape dismisses a
launch error or returns focus to the switch.

Kanban keeps the columns in one row. Scroll horizontally to see more
columns or vertically to see more threads. Use a trackpad or mouse wheel,
or drag the scroll bars at the bottom and right. Each bar stays visible
while its content overflows.

**Awaiting response** comes first. Each row shows the project above the
thread title and the machine below it. The last line also shows the agent
provider, active subagent count and linked pull requests when available.
For more than two pull requests, **+N** shows the total.

List keeps threads in the same T3 Code group together under a shared
heading. Kanban does this within each status column. Grouped threads use
the project icon beside the title. Hover over a thread for the full title,
project, status, exact activity time and pull request details.

Kanban keeps **Working**, **Snoozed** and **Settled** visible even when
empty. Working shows queued and running threads. Snoozed shows the wake
time when available. When the snooze ends, Box moves the thread to its
current status or filters it out, even offline. Settled contains inactive
threads marked as settled in T3 Code. List omits snoozed and settled
threads. Requests, work in progress and waits take priority over settlement
and age. Both views exclude subagents.

Use **Inactive main threads** beside **Refresh** to choose **Hide**,
**Show for** or **Always show** for inactive threads in both views,
including Settled. The filter leaves Snoozed visible until the wake time.
For **Show for**, enter a whole number of days starting at 1. The default
is 7 days. Each day is 24 hours from the main thread’s last activity, even
offline. Threads with an **Unknown** time stay visible under this limit.
Select **Done** to save your choice. Box and Box Dev remember it separately.

Box checks every 30 seconds, even with the window closed. Select **Refresh**
to check now. Each machine shows the date and time of its last complete
check. If a check fails or 60 seconds pass without a complete check, Box
moves that machine’s entries to **Last known** and excludes them from the
counts. These entries appear at the end of their column or at the end of
List. If Box can identify this Mac but cannot read the list of linked
machines, it keeps checking this Mac and marks earlier remote results
**Last known**. If a link expires or is removed, Box clears that machine’s activity.
Box only lists machines, projects and threads. It does not read messages.

Box saves the last complete check for each machine on this Mac. The saved
details include project, group and thread titles, which can contain prompt text.
Box and Box Dev keep separate results. When you reopen Box, each machine
starts at **Last known** until its first complete check, even if you just
quit. You can still open its threads while the grant and any machine link
remain valid.

When access expires or T3 Code rejects it, Box clears the saved results
and token. Choose **Reconnect** to approve access again. You can paste a
different address first. **Disconnect** also removes the address, even
offline. Box can detect a revocation only when it reaches T3 Code.

If you see **Finish removing access**, choose **Retry** to let Box remove
the saved token from Keychain on this Mac. Activity checks stay paused.

If Box warns that cleanup failed, removed activity may return after you
quit. Unlock Keychain or restore write access to Application Support as
the warning directs. Choose **Retry** or **Refresh** before quitting.

Click a card or row, press Return or use VoiceOver to open that main
thread in T3 Code. Last known entries open the same way. Box builds the
link only from the machine and thread IDs. If T3 Code is not the app that
opens `t3code` links on this Mac, entries show **Direct link unavailable**
and open nothing. Box verifies this at each check and again on activation.
If macOS cannot open the link, Box shows the machine, project and title
below the entry so you can find the thread in T3 Code. Select it again to
retry or press Escape to close the message.

## Check for updates

Box checks GitHub Releases in the background. To check now, choose
**Box › Check for Updates…**. Box downloads and verifies newer releases
without sending any text or conversion results to GitHub.

When an update is ready, **Box X.Y.Z is ready — Restart to update** shows
above the installed version. Click it to install the update and reopen Box.
If you keep working, Box installs the update when you quit. Closing the
window does not install it. Restarting, quitting and closing the window clear
the text in Box without a warning.

If the new version does not open after a restart, Box reopens the previous
version and tells you once above the installed version. Automatic checks then
skip that release. **Check for Updates…** can still offer it. If no version
opens, see [Reinstall an earlier version](#reinstall-an-earlier-version).

If the download fails, two installs of the same update fail or you run Box
from the disk image, click **Download Box X.Y.Z** above the installed version
to download the installer in your browser.
You can keep working offline.

### Reinstall an earlier version

If Box still opens, disconnect T3 Code and finish any cleanup before
installing a version that predates offline activity. Older versions
cannot erase the results saved by newer ones.

Box does not check that an update installed on quit opens, and it cannot undo
that update. Reinstall Box from a disk image if

- Box does not open after an update installed on quit,
- Box is missing from Applications, or
- an update stopped and Box in Applications does not open.

1. Open [Box releases](https://github.com/creolabshq/box/releases) and find
   the last version that worked for you.
2. Under **Assets**, download `Box-mac-arm64.dmg`. The link for version X.Y.Z is
   `https://github.com/creolabshq/box/releases/download/vX.Y.Z/Box-mac-arm64.dmg`.
3. Open the disk image and drag **Box** onto **Applications**. If macOS asks,
   click **Replace**.

Box can offer the same update again. Click **Restart to update** before you
quit: if the update does not open, Box reopens the earlier version and stops
offering that release automatically. If you quit first, Box installs the
update again without that check.

## Repository layout

The [Cargo workspace](Cargo.toml) builds the macOS app and the shared Rust
library. Keep each tool's rules in the library so [native clients](docs/adr/0002-native-clients.md)
can use the same implementation.

| Path | Contents |
| --- | --- |
| [`crates/core`](crates/core) | `box-core` runs Base64 conversions and their tests without a window or a macOS SDK. |
| [`apps/desktop`](apps/desktop) | `box-desktop` owns the Rune UI, clipboard, preferences and macOS updates. |
| [`apps/ios`](apps/ios) | Xcode asset catalog for the native iOS client. |
| [`apps/android`](apps/android) | Android launcher and startup resources for the native Android client. |
| [`apps/cli`](apps/cli) | Reserved for a possible command-line client. |
| [`resources/brand`](resources/brand) | Shared artwork, colors and [mobile previews](resources/brand/mobile). |

Only the macOS app runs today. The mobile directories contain resources for
the future clients. Their PNGs link to the same files in the repository.

To test the portable code alone, run `cargo test --locked -p box-core`.
To build it for ARM64 phones, run

```sh
rustup target add aarch64-apple-ios aarch64-linux-android
cargo build --locked -p box-core --target aarch64-apple-ios --target aarch64-linux-android
```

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
The resulting app needs only macOS. Its bundle ID is `com.joancaron.box.dev`,
separate from Box (`com.joancaron.box`).

Local builds use an ad hoc signature by default. To let Keychain recognize
Box Dev across rebuilds, run `security find-identity -v -p codesigning`.
Copy the 40-character fingerprint of your **Apple Development** certificate
into `.box-dev-identity` at the repository root. Git ignores this file.
Both `scripts/bundle` and `scripts/dev` use the selected identity and stop
if it is unavailable. The first launch with this signature may need your
approval in **Agent activity**.

For hot reload, put the Rune CLI from the revision in `Cargo.lock` and
`dioxus-cli` 0.7.10 (`dx`) on your PATH, then run `scripts/dev`.

Click **Tools** in the left rail to open Base64. Type or paste into **Text**.
Use **Copy result** or ⌘↩ to copy the full result. You can also select
text in either field and press ⌘C. To decode, choose **Decode** or press
⌘D, then paste the Base64. The input stays when you change direction.
Decode ignores spaces, tabs and line breaks. **Clear** discards the session
and its undo history. It leaves the clipboard unchanged. Home keeps the
session in memory until you close the window or quit.

Press ⌘B on Base64 to show or hide the Tools drawer. At 1,000 pt and above
the sidebar shows navigation labels and includes the drawer. In smaller
windows, the navigation collapses to icons and the drawer docks beside
them. Below 640 pt it overlays the editor. Close this overlay with Escape
or by clicking the dimmed area. In either navigation list, use ↑ and ↓
to select a page. Press Return on Tools or Base64 to focus the input.

Choose **View › Appearance** to follow macOS or keep Box in Light or Dark
mode. Box and Box Dev save this preference separately. Both follow the
macOS **Increase contrast** and **Reduce motion** settings.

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
cargo clippy --locked --workspace --all-targets -- -D warnings
cargo test --locked --workspace --release --target aarch64-apple-darwin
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
