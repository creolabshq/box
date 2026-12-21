# Box

The tray brings work into one inbox. The orange dot marks a decision waiting for you.

Use the mark in the navigation rail ([light](box-mark.svg), [dark](box-mark-dark.svg)).
Keep the dot clear of the tray and let the background show through the gap.

For one-color use, choose the [black mark](box-mark-black.svg) or the
[white mark](box-mark-white.svg). The full logo comes in [light](box.svg),
[dark](box-dark.svg), [black](box-black.svg) and [white](box-white.svg).

| Role | Light | Dark |
| --- | --- | --- |
| Sidebar | `#FBFBFB` | `#171717` |
| Workspace | `#FFFFFF` | `#161616` |
| Raised surfaces | `#FFFFFF` | `#1E1E1E` |
| Primary text and buttons | `#0A0A0A` | `#F9FBFF` |
| Secondary text | `#565656` | `#CFCFCF` |
| Selection background | `#F2F2F2` | `#2A2A2A` |
| Selection marker and keyboard focus | `#CD4C0A` | `#FA681D` |
| Error text | `#B91C1C` | `#FCA5A5` |

The desktop interface follows Teera. Use Geist for the interface and
Geist Mono for encoded text. Keep the orange marker on selected navigation
items and a visible focus ring on keyboard controls. Pair errors with an
explanation. The app keeps the Box mark and its original colors.
The [desktop theme](../../apps/desktop/src/view/theme.rs) defines the UI colors and type sizes.

Box adapts Anomaly’s [segmented control](https://github.com/anomalyco/anomaly-rune-ui/blob/c9924b531c52e0276c602822f04209f1bef3c43f/crates/anomaly-rune-ui/src/segmented.rs)
and [button press](https://github.com/anomalyco/anomaly-rune-ui/blob/c9924b531c52e0276c602822f04209f1bef3c43f/crates/anomaly-rune-ui/src/motion.rs)
under the [MIT license](../Rune-LICENSE.txt). The selected segment slides
on click and moves instantly with the keyboard or Reduce Motion.

The two `box-icon` PNGs are full-bleed exports of the [light](box-icon.svg) and
[dark](box-icon-dark.svg) SVGs. The ICNS files include the macOS margin and
rounded tile at each size. Finder uses `box.icns`. The Dock follows Box’s appearance.

The [mobile artwork](mobile/README.md) includes iOS and Android icons, light and
dark launch images, editable SVGs and store artwork. The native resource files
link to these PNGs so both apps use the same exports.
