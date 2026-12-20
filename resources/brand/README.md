# Box

The tray brings work into one inbox. The orange dot marks a decision waiting for you.

Use the mark in the navigation rail ([light](box-mark.svg), [dark](box-mark-dark.svg))
and the full logo on Home ([light](box.svg), [dark](box-dark.svg)). Keep the dot clear
of the tray and let the background show through the gap.

For one-color use, choose the [black mark](box-mark-black.svg) or the
[white mark](box-mark-white.svg). The full logo also comes in
[black](box-black.svg) and [white](box-white.svg).

| Role | Light | Dark |
| --- | --- | --- |
| Rail, drawer and read-only fields | `#F7F6F1` | `#1B1B1B` |
| Workspace | `#FFFFFF` | `#242424` |
| Main text and logo | `#1B1B1B` | `#F7F6F1` |
| Dot and primary buttons | `#FF5015` | `#FF632A` |
| Selected labels and icons | `#983400` | `#FF9868` |
| Keyboard focus | `#D9460B` | `#FF632A` |
| Errors | `#B51B3D` | `#FF93A7` |

Use graphite lettering on orange buttons in both appearances. Tint selected rows
with the accent at 12% in light mode and 16% in dark mode. Pair errors with an
explanation. Use Figtree for the interface and a monospace face for encoded text.
The [desktop theme](../../apps/desktop/src/view/theme.rs) defines the UI colors and type sizes.

The two `box-icon` PNGs are full-bleed exports of the [light](box-icon.svg) and
[dark](box-icon-dark.svg) SVGs. The ICNS files include the macOS margin and
rounded tile at each size. Finder uses `box.icns`. The Dock follows Box’s appearance.

The [mobile artwork](mobile/README.md) includes iOS and Android icons, light and
dark launch images, editable SVGs and store artwork. The native resource files
link to these PNGs so both apps use the same exports.
