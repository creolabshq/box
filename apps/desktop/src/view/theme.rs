use rune::{Color, TextStyle};
use rune_kit::{FocusRingMetrics, Kit, ScrollBarStyle};
use std::sync::LazyLock;

pub const FONTS: &[&[u8]] = &[
    resource!("fonts/Geist.woff2"),
    resource!("fonts/GeistMono.woff2"),
];

pub const FAMILIES: (&str, &str) = (
    "Geist, -apple-system, BlinkMacSystemFont, Segoe UI, Roboto, Helvetica, Arial, sans-serif",
    "Geist Mono, ui-monospace, SF Mono, Monaco, Consolas, Liberation Mono, Courier New, monospace",
);

pub const PAGE_TITLE: TextStyle = TextStyle::new(20., 500.).lh(28.).tracking(-0.2);
pub const TITLE: TextStyle = TextStyle::new(16., 500.).lh(24.).tracking(-0.2);
pub const FOCUS: FocusRingMetrics = FocusRingMetrics {
    width: 3.,
    offset: 0.,
};

pub fn scroll_bar(k: &Kit) -> ScrollBarStyle {
    ScrollBarStyle::from_kit(k)
        .always_visible()
        .thumb(k.c.icon_muted)
        .thumb_hover(k.c.text_muted)
        .thumb_press(k.c.text_base)
}

pub fn kit(dark: bool, contrast: bool) -> &'static Kit {
    static LIGHT: LazyLock<Kit> = LazyLock::new(|| palette(false));
    static DARK: LazyLock<Kit> = LazyLock::new(|| palette(true));
    static LIGHT_CONTRAST: LazyLock<Kit> =
        LazyLock::new(|| LIGHT.increased_contrast().legible_text());
    static DARK_CONTRAST: LazyLock<Kit> =
        LazyLock::new(|| DARK.increased_contrast().legible_text());
    match (dark, contrast) {
        (false, false) => &LIGHT,
        (true, false) => &DARK,
        (false, true) => &LIGHT_CONTRAST,
        (true, true) => &DARK_CONTRAST,
    }
}

fn palette(dark: bool) -> Kit {
    let mut k = Kit::neutral(dark);
    let color = |light, night| Color::srgb(if dark { night } else { light });
    let c = &mut k.c;
    c.page = color(0xfbfbfb, 0x171717);
    c.bg_base = color(0xffffff, 0x161616);
    c.surface_base = color(0xf7f7f7, 0x1e1e1e);
    c.surface_weak = color(0xf2f2f2, 0x2a2a2a);
    c.surface_raised = color(0xffffff, 0x1e1e1e);
    c.bg_deep = c.page;
    c.layer_01 = c.surface_weak;
    c.text_base = color(0x0a0a0a, 0xf9fbff);
    c.text_muted = color(0x565656, 0xcfcfcf);
    c.text_faint = color(0x606060, 0xababab);
    c.text_accent = color(0x9b3708, 0xfca777);
    c.icon_base = c.text_base;
    c.icon_muted = color(0x696969, 0x919191);
    c.icon_accent = color(0xcd4c0a, 0xfa681d);
    c.bg_accent = c.text_base;
    c.submit_fg = color(0xf9fbff, 0x0a0a0a);
    c.bg_button_neutral = c.surface_raised;
    c.border_focus = c.icon_accent;
    c.border_base = color(0xe3e3e3, 0x323232);
    c.border_muted = color(0xececec, 0x232323);
    c.border_strong = color(0xcfcfcf, 0x3a3a3a);
    c.hover = c.text_base.alpha(0.055);
    c.pressed = c.text_base.alpha(0.09);
    c.contrast_hover = c.submit_fg.alpha(0.075);
    c.contrast_pressed = c.submit_fg.alpha(0.14);
    c.scrim = Color::BLACK.alpha(if dark { 0.64 } else { 0.40 });
    c.danger.fg = color(0xb91c1c, 0xfca5a5);
    c.danger.border = color(0xdc2626, 0xf97373);
    c.danger.icon = c.danger.border;
    c.danger.bg = color(0xfef2f2, 0x3d1d1d);
    c.info.fg = color(0x075985, 0x7dd3fc);
    c.success.fg = color(0x126937, 0x6ee7b7);
    c.warning.fg = color(0x92400e, 0xfcd88a);
    k.ty.body = TextStyle::new(14., 400.).lh(20.);
    k.ty.body_medium = TextStyle::new(14., 500.).lh(20.);
    k.ty.small = TextStyle::new(12., 400.).lh(16.);
    k.ty.small_medium = TextStyle::new(12., 500.).lh(16.);
    k.ty.text_small = TextStyle::new(13., 400.).lh(18.);
    k.ty.text_small_medium = TextStyle::new(13., 500.).lh(18.);
    k.ty.mono = k.ty.small.mono();
    k.radius.md = 8.;
    k.radius.lg = 12.;
    k.metrics.focus_ring = Some(FOCUS);
    k
}
