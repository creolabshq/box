use rune::{El, Pixels, SvgRasterOptions, el, svg_rgba_with_options};
use std::sync::LazyLock;

// Each embedded SVG is rasterized once at Retina resolution.
fn raster(svg: &[u8], width: u32) -> Pixels {
    let (w, h, rgba) =
        svg_rgba_with_options(svg, &SvgRasterOptions::new(width * 2)).expect("valid Box artwork");
    Pixels::from_rgba(w, h, rgba)
}

pub fn mark(dark: bool) -> El {
    static LIGHT: LazyLock<Pixels> =
        LazyLock::new(|| raster(include_bytes!("../../resources/brand/box-mark.svg"), 32));
    static DARK: LazyLock<Pixels> = LazyLock::new(|| {
        raster(
            include_bytes!("../../resources/brand/box-mark-dark.svg"),
            32,
        )
    });
    el().w(32.)
        .pixels(if dark { &DARK } else { &LIGHT })
        .a11y_hidden()
}

pub fn wordmark(dark: bool) -> El {
    static LIGHT: LazyLock<Pixels> =
        LazyLock::new(|| raster(include_bytes!("../../resources/brand/box.svg"), 128));
    static DARK: LazyLock<Pixels> =
        LazyLock::new(|| raster(include_bytes!("../../resources/brand/box-dark.svg"), 128));
    el().w(128.)
        .pixels(if dark { &DARK } else { &LIGHT })
        .role("text")
        .label("Box")
}
