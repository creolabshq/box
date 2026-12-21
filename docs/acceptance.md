# Accept Box Dev updates

This procedure proves installation, updates and recovery on a Mac without developer
tools. It uses Box Dev from `creolabshq/box-release-test` and its test key. Box releases,
the release key and installed copies of Box take no part. Record each result in
[Observed results](#observed-results).

Only the acceptance edition of Box Dev, which the test repository's workflow builds, reads
the two test switches below. `scripts/check-bundle` fails if `Box.app` contains either.

| Switch | Effect |
| --- | --- |
| `BOX_EXIT_BEFORE_FRAME=X.Y.Z` | Box Dev X.Y.Z exits after it starts and before it shows a window. Other versions ignore it. |
| `RUNE_UPDATE_FAULT_PLAN=<file>` | Rune's update helper reads fault rules from the JSON file. |

## Prepare

1. Make sure the test repository has the release `v0.0.1` and no higher tags. Delete a
   higher release with `gh release delete vX.Y.Z --cleanup-tag -R creolabshq/box-release-test`.
2. Push the commit to accept, as in [Rehearse with Box Dev](releasing.md#rehearse-with-box-dev).
3. Publish **A = 0.0.2**: run the workflow with `patch` and approve the `release`
   environment. Do not publish B yet.
4. Prepare a clean Apple Silicon VM with macOS 15 or 26, no developer tools and no Box
   Dev. Save it as a snapshot. Start each case below from this snapshot. With Tart, clone
   `ghcr.io/cirruslabs/macos-tahoe-vanilla`. That image turns off Gatekeeper and turns on
   full keyboard navigation. Before you save it, restore the macOS defaults in it with
   `sudo spctl --global-enable` and `defaults delete -g AppleKeyboardUIMode`.

To install A in a case, open this link in Safari, open the downloaded DMG, drag **Box Dev**
onto **Applications**, then open Box Dev from Applications:
`https://github.com/creolabshq/box-release-test/releases/download/v0.0.2/Box-mac-arm64.dmg`

Some cases open Box Dev from Terminal with a switch. Quit Box Dev first, then run, for
example:

```sh
BOX_EXIT_BEFORE_FRAME=0.0.3 "/Applications/Box Dev.app/Contents/MacOS/Box Dev"
```

These commands show the installed version and every other copy of Box Dev on the VM. Rune
keeps the replaced copy beside the installed one under a hidden name until the update ends:

```sh
defaults read "/Applications/Box Dev.app/Contents/Info" CFBundleShortVersionString
find /Applications -maxdepth 1 -name '.Box Dev.app.*'
find ~/Library/Application\ Support/com.joancaron.box.dev -name 'Box Dev.app'
```

To see the version of another copy, run `defaults read "<copy>/Contents/Info"
CFBundleShortVersionString`. Box Dev deletes copies that a stopped update left behind when
it checks for updates, ten seconds after it opens. Look for them before you open Box Dev.

When a case tells you to turn off the network and you reach the VM through Screen Sharing,
turning off its network also ends the session. Block the internet and keep the local
network of Tart's default NAT mode, where Screen Sharing reaches the VM over IPv4, instead.
This also drops connections that are already open. `sudo pfctl -d` turns the internet back
on:

```sh
printf 'block drop out quick inet to ! 192.168.64.0/24\nblock drop out quick inet6 all\n' | sudo pfctl -q -e -F states -f -
```

## 1. Install A

1. Install A. Expect only the standard macOS confirmation for an app downloaded from the
   internet. Home opens. **Box Dev › About Box Dev** and the bottom of the rail show 0.0.2.
2. Turn off the network. Run the seven examples of the
   [specification](https://github.com/creolabshq/box/issues/14) in Base64, and compare the
   exact clipboard bytes, including the combining mark, CRLF and `A\0B`. Turn off the
   shared clipboard of Screen Sharing. Put an input on the clipboard with `printf`, for
   example `printf 'e\xcc\x81\r\n\xf0\x9f\x99\x82\r\n' | pbcopy`. Paste it in Encode, copy
   the result and check the Base64 with `pbpaste`. Then clear the input, choose Decode,
   paste, copy the result and run `pbpaste | xxd -p`. It must show the input bytes, here
   `65cc810d0af09f99820d0a`. For `A\0B`, decode `QQBC` and expect `410042`.
3. Do the checks in *Packaged app on Apple Silicon* of the specification. Check
   the [desktop theme](../resources/brand/README.md) in both appearances with
   and without Increase Contrast. Check the empty Home page, logo, orange selection
   markers and focus rings, and red errors. Resize across 1,000 pt and check
   that the sidebar labels change without losing keyboard focus.
   The Dock icon follows the app appearance. Finder uses the light icon. Check the drawer
   at 639 and 640 pt, keyboard navigation, VoiceOver, repeated copies, error timing, privacy
   and appearance after a relaunch. If a Box release is available, install Box beside Box Dev
   and check that their preferences and updates stay separate.
4. Quit Box Dev and open the copy in the DMG window. It opens too.

Then publish **B = 0.0.3** with `patch`. All remaining cases use A and B.

## 2. Update

| Case | Steps | Expect |
| --- | --- | --- |
| 2a. Ready action | Install A. Type text in Base64. Wait up to ten minutes. | **Box 0.0.3 is ready — Restart to update** shows above 0.0.2. The full label stays in the 76 pt rail at 639 and 640 pt, with the drawer open and closed (⌘B). VoiceOver reads the full label as a button. |
| 2b. Restart from the rail | Continue 2a. Click the ready action. | Box Dev closes without a warning. Within seconds 0.0.3 opens on Home with Base64 empty. The rail shows 0.0.3 and no action. Example 1 works offline. No other copy is found. |
| 2c. Restart from the alert | Install A. Choose **Check for Updates…** at once. | The menu item is off while Box checks. The alert says “Box 0.0.3 is ready.” with **Restart** and **Later**. **Restart** gives the result of 2b. |
| 2d. Later, close, then quit | Install A. Check manually and choose **Later**. Type text in Base64. Close the window with ⌘W. Click Box Dev in the Dock. Quit with ⌘Q. Open Box Dev. | After **Later** the ready action stays. After ⌘W Box Dev keeps running and 0.0.2 stays installed. The Dock opens Home with Base64 empty. After ⌘Q nothing opens, 0.0.3 is installed and no other copy is found. Box Dev opens 0.0.3. |

## 3. Fallbacks and rejections

Use a development Mac for `gh` and `rune-update-sign`, never the VM. Get the test seed
from 1Password (**Box update signing seed (test)**) and delete it afterwards. Before
you change B, keep its assets, and put them back after each case:

```sh
repo=creolabshq/box-release-test
gh release download v0.0.3 -R "$repo" -D original
# Put back:
gh release upload v0.0.3 original/Box-mac-arm64.zip original/latest.json --clobber -R "$repo"
```

To sign a changed manifest for B, run this with the changes the case names:

```sh
url=https://github.com/$repo/releases/download/v0.0.3
rune-update-sign manifest --app box --artifact desktop --channel stable \
  --version 0.0.3 --sequence 3 \
  --target "darwin-aarch64=original/Box-mac-arm64.zip@$url/Box-mac-arm64.zip" \
  --target "macos-arm64-dmg=original/Box-mac-arm64.dmg@$url/Box-mac-arm64.dmg" \
  --key-file test.seed --out latest.json
gh release upload v0.0.3 latest.json --clobber -R "$repo"
```

In each case A must still convert text afterwards.

| Case | Steps | Expect |
| --- | --- | --- |
| 3a. Offline | Install A. Turn off the network. Check manually. | “Box couldn't check for updates.” No action in the rail. |
| 3b. Failed ZIP download | Delete the ZIP: `gh release delete-asset v0.0.3 Box-mac-arm64.zip -R "$repo"`. Install A and check manually. | “Box couldn’t stage version 0.0.3.” The rail shows **Download Box 0.0.3**, which opens the 0.0.3 DMG in Safari. |
| 3c. Read-only copy | Open A from its DMG without installing it. Check manually. | As 3b. |
| 3d. Older latest | Before you install A, run `gh release edit v0.0.1 --latest -R "$repo"`. Install A and check manually. Then run `gh release edit v0.0.3 --latest -R "$repo"`. | “Box 0.0.2 is the latest version.” |
| 3e. Lower sequence | Install A and check manually, so A has seen B. Choose **Later**. Mark v0.0.1 latest as in 3d and check again. Mark v0.0.3 latest again. | “Box couldn't verify the update.” |
| 3f. Altered ZIP | Append one byte to a copy of the ZIP and upload it with `--clobber`. Install A and check manually. | “Box couldn't verify the update.” |
| 3g. Wrong key | Sign with a new key from `rune-update-sign keygen --out other.seed` in place of `test.seed`. Install A and check manually. | As 3f. |
| 3h. Wrong identity or target | Sign with `--app other`. Separately, sign with `darwin-x86_64=` in place of `darwin-aarch64=`. Install A and check manually each time. | As 3f. |
| 3i. Staged app changed | Install A. Check manually and choose **Later**. Append a byte to `Contents/Resources/Geist.LICENSE.txt` in the staged copy that `find` shows. Click the ready action. Then quit. | “Box couldn't install the update.” with “Box 0.0.2 keeps running.” After the quit, 0.0.2 is still installed. |
| 3j. Same sequence, new bytes | Do this case last. Install A and check manually. Republish B as in [Rehearse with Box Dev](releasing.md#rehearse-with-box-dev), step 3. Check again. | As 3f. |

For changed bundle IDs, teams and versions, run the `stage_box_dev_release` test in
[Check a signed update on a development Mac](releasing.md#check-a-signed-update-on-a-development-mac).

## 4. Recovery

Write the fault rules for a case to `~/plan.json` on the VM, for example:

```sh
cat > ~/plan.json <<'EOF'
{"rules":[{"site":"before_swap","action":{"fail":"acceptance"}}]}
EOF
RUNE_UPDATE_FAULT_PLAN="$HOME/plan.json" "/Applications/Box Dev.app/Contents/MacOS/Box Dev"
```

Quitting a Box Dev that has staged B installs B. So for the first launch from Finder,
download the DMG, then turn off the network, install A, open it, quit it and turn the
network on. Rune reopens a restored copy without the switches. To repeat a fault, stop
that copy with `pkill -KILL -x "Box Dev"` and start it from Terminal again.

| Case | Steps | Expect |
| --- | --- | --- |
| 4a. No first frame | Install A offline and quit it. Start it with `BOX_EXIT_BEFORE_FRAME=0.0.3`. Wait for the ready action and click it. Quit and open Box Dev. Leave it open for ten minutes. Then check manually and choose **Later**. Quit. | 0.0.2 reopens within five seconds. The rail shows “Box couldn't start 0.0.3, so it reopened 0.0.2.” once: it is gone after the next launch. Automatic checks offer nothing. The manual check offers 0.0.3 again. Quitting leaves 0.0.2 installed. |
| 4b. Two failed swaps | Install A offline and quit it. Start it with the `before_swap` rule above. Click the ready action. Repeat once from Terminal. Check manually. | After each failure 0.0.2 reopens. After the second, the rail shows **Download Box 0.0.3** and the manual check says “Box couldn’t stage version 0.0.3.” 0.0.2 keeps working. |
| 4c. Failed rollback | Install A offline and quit it. Use the rule `{"site":"rollback_fail","action":{"fail":"acceptance"}}` and start A with both switches. Click the ready action. | Nothing reopens. 0.0.3 is installed and the hidden copy in /Applications is a complete 0.0.2. Box Dev from Applications opens 0.0.3. |
| 4d. Interruption | Install A. Wait for the ready action. In Terminal, run the commands below, then click the ready action. If 0.0.3 opens, the helper finished first: start the case again. | Nothing reopens. 0.0.3 is installed and the hidden copy in /Applications is a complete 0.0.2. Box Dev from Applications opens 0.0.3. |
| 4e. Update on quit does not open | Install A. Wait for the ready action. Quit. Start Box Dev with `BOX_EXIT_BEFORE_FRAME=0.0.3`. Then follow [Reinstall an earlier version](../README.md#reinstall-an-earlier-version) with 0.0.2. | After the quit, 0.0.3 is installed and no other copy is found. Box Dev exits without a window. After the reinstall, 0.0.2 opens and offers 0.0.3 again. |

Rune's fault hooks on macOS can only make a step fail. So 4d waits until the helper has
swapped the apps and started 0.0.3, then stops the helper and kills both:

```sh
until helper=$(pgrep -f -- --apply-update); do :; done
until pgrep -P "$helper" -x "Box Dev" >/dev/null; do :; done
kill -STOP "$helper"; pkill -KILL -P "$helper" -x "Box Dev"; kill -KILL "$helper"
```

After 4c and 4d, also reinstall A from its DMG. It must open.

## Observed results

Record the date, the macOS version and the Box Dev commit. Write *Pass* or what you saw.

Run of 2026-12-20: macOS 26.6.2 (25G83) in a Tart VM, Box Dev `24fb61b`, A from release
run 50597205389. The owner stopped after case 1 and accepted cases 2 to 4 on the automated
tests.

| Case | Observed |
| --- | --- |
| 1. Install A | Steps 1 and 2: Pass. Step 3: Pass, except two checks that did not run: Box beside Box Dev (no Box release yet) and no announcement after a failed clipboard write (it cannot be caused by hand). Step 4: not run. |
| 2a. Ready action | Not run. Accepted on the automated tests. |
| 2b. Restart from the rail | Not run. Accepted on the automated tests. |
| 2c. Restart from the alert | Not run. Accepted on the automated tests. |
| 2d. Later, close, then quit | Not run. Accepted on the automated tests. |
| 3a. Offline | Not run. Accepted on the automated tests. |
| 3b. Failed ZIP download | Not run. Accepted on the automated tests. |
| 3c. Read-only copy | Not run. Accepted on the automated tests. |
| 3d. Older latest | Not run. Accepted on the automated tests. |
| 3e. Lower sequence | Not run. Accepted on the automated tests. |
| 3f. Altered ZIP | Not run. Accepted on the automated tests. |
| 3g. Wrong key | Not run. Accepted on the automated tests. |
| 3h. Wrong identity or target | Not run. Accepted on the automated tests. |
| 3i. Staged app changed | Not run. Accepted on the automated tests. |
| 3j. Same sequence, new bytes | Not run. Accepted on the automated tests. |
| 4a. No first frame | Not run. Accepted on the automated tests. |
| 4b. Two failed swaps | Not run. Accepted on the automated tests. |
| 4c. Failed rollback | Not run. Accepted on the automated tests. |
| 4d. Interruption | Not run. Accepted on the automated tests. |
| 4e. Update on quit does not open | Not run. Accepted on the automated tests. |
