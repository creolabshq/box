//! Astryx Neutral at 6319853, in logical points. See docs/research/rune-window.md.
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

pub fn neutral(dark: bool) -> &'static Kit {
    static LIGHT: LazyLock<Kit> = LazyLock::new(|| palette(false));
    static DARK: LazyLock<Kit> = LazyLock::new(|| palette(true));
    if dark { &DARK } else { &LIGHT }
}

fn palette(dark: bool) -> Kit {
    let mut k = Kit::neutral(dark);
    let color = |light, night| Color::srgb(if dark { night } else { light });
    let c = &mut k.c;
    c.page = color(0xf1f1f1, 0x1b1b1b);
    c.bg_base = color(0xffffff, 0x262626);
    c.text_base = color(0x000000, 0xffffff);
    c.text_muted = color(0x474747, 0x9e9e9e);
    c.bg_accent = color(0x1b1b1b, 0xf1f1f1);
    c.submit_fg = color(0xffffff, 0x111111);
    c.border_focus = c.bg_accent;
    c.border_base = color(0xd4d4d4, 0x525252);
    c.border_muted = Color::srgba(if dark { 0xffffff1a } else { 0x00000014 });
    // Accent-muted is shared by selection and the inset field ring.
    c.surface_weak = Color::srgba(if dark { 0xffffff0c } else { 0x0000000e });
    c.bg_button_neutral = Color::srgba(if dark { 0xffffff1a } else { 0x0000000f });
    c.hover = c.text_base.alpha(13. / 255.);
    c.pressed = c.text_base.alpha(26. / 255.);
    c.scrim = Color::BLACK.alpha(0.25);
    c.danger.fg = color(0xc0262c, 0xffaea7);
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
