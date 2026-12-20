//! Box colors and type, with the layout metrics from variant D.
use rune::{Color, TextStyle};
use rune_kit::{FocusRingMetrics, Kit};
use std::sync::LazyLock;

pub const FONTS: &[&[u8]] = &[
    include_bytes!("../../resources/fonts/figtree-latin-400-normal.woff2"),
    include_bytes!("../../resources/fonts/figtree-latin-ext-400-normal.woff2"),
    include_bytes!("../../resources/fonts/figtree-latin-500-normal.woff2"),
    include_bytes!("../../resources/fonts/figtree-latin-ext-500-normal.woff2"),
    include_bytes!("../../resources/fonts/figtree-latin-600-normal.woff2"),
    include_bytes!("../../resources/fonts/figtree-latin-ext-600-normal.woff2"),
    include_bytes!("../../resources/fonts/figtree-latin-700-normal.woff2"),
    include_bytes!("../../resources/fonts/figtree-latin-ext-700-normal.woff2"),
];

// Rune reads the family name from the font tables, where all four weights use “Light”.
pub const FAMILIES: (&str, &str) = (
    "Figtree Light, -apple-system, BlinkMacSystemFont, Segoe UI, Roboto, Helvetica, Arial, sans-serif",
    "ui-monospace, SF Mono, Monaco, Consolas, Liberation Mono, Courier New, monospace",
);

pub const TITLE: TextStyle = TextStyle::new(14., 600.).lh(20.);
pub const FOCUS: FocusRingMetrics = FocusRingMetrics {
    width: 2.,
    offset: 3.,
};

pub fn kit(dark: bool) -> &'static Kit {
    static LIGHT: LazyLock<Kit> = LazyLock::new(|| palette(false));
    static DARK: LazyLock<Kit> = LazyLock::new(|| palette(true));
    if dark { &DARK } else { &LIGHT }
}

fn palette(dark: bool) -> Kit {
    let mut k = Kit::neutral(dark);
    let color = |light, night| Color::srgb(if dark { night } else { light });
    let c = &mut k.c;
    c.page = color(0xf7f6f1, 0x1b1b1b);
    c.bg_base = color(0xffffff, 0x242424);
    c.text_base = color(0x1b1b1b, 0xf7f6f1);
    c.text_muted = color(0x585751, 0xb5b3ac);
    c.bg_accent = color(0xff5015, 0xff632a);
    // Both oranges need dark lettering. Small foreground accents need more contrast.
    c.submit_fg = Color::srgb(0x1b1b1b);
    c.text_accent = color(0x983400, 0xff9868);
    c.icon_accent = c.text_accent;
    c.border_focus = color(0xd9460b, 0xff632a);
    c.surface_weak = c.bg_accent.alpha(if dark { 0.16 } else { 0.12 });
    c.border_base = color(0xcfcdc6, 0x595853);
    c.border_muted = c.text_base.alpha(if dark { 0.12 } else { 0.10 });
    c.bg_button_neutral = c.text_base.alpha(if dark { 0.10 } else { 0.06 });
    c.hover = c.text_base.alpha(0.05);
    c.pressed = c.text_base.alpha(0.09);
    c.scrim = Color::BLACK.alpha(0.25);
    c.danger.fg = color(0xb51b3d, 0xff93a7);
    c.danger.border = c.danger.fg;
    c.danger.icon = c.danger.fg;
    k.ty.body = TextStyle::new(14., 400.).lh(20.);
    k.ty.body_medium = TextStyle::new(14., 500.).lh(20.);
    k.ty.small = TextStyle::new(12., 400.).lh(20.);
    k.ty.small_medium = TextStyle::new(12., 500.).lh(20.);
    k.ty.text_small = TextStyle::new(13., 400.).lh(20.);
    k.ty.text_small_medium = TextStyle::new(13., 500.).lh(20.);
    k.ty.mono = k.ty.text_small.mono();
    k.radius.md = 10.;
    k.radius.lg = 12.;
    k.metrics.focus_ring = Some(FOCUS);
    k
}
