//! Lucide artwork from variant D. See resources/Lucide-LICENSE.txt.
use rune::Icon;

macro_rules! glyph {
    ($name:ident, $body:literal) => {
        pub static $name: Icon = Icon::svg(stringify!($name), concat!(
            r#"<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.9" stroke-linecap="round" stroke-linejoin="round">"#,
            $body, "</svg>"
        ));
    };
}

glyph!(
    HOME,
    r#"<path d="M15 21v-8a1 1 0 0 0-1-1h-4a1 1 0 0 0-1 1v8"/><path d="M3 10a2 2 0 0 1 .709-1.528l7-5.999a2 2 0 0 1 2.582 0l7 5.999A2 2 0 0 1 21 10v9a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2z"/>"#
);
glyph!(
    WRENCH,
    r#"<path d="M14.7 6.3a1 1 0 0 0 0 1.4l1.6 1.6a1 1 0 0 0 1.4 0l3.77-3.77a6 6 0 0 1-7.94 7.94l-6.91 6.91a2.12 2.12 0 0 1-3-3l6.91-6.91a6 6 0 0 1 7.94-7.94l-3.76 3.76z"/>"#
);
glyph!(
    BINARY,
    r#"<rect x="14" y="14" width="4" height="6" rx="2"/><rect x="6" y="4" width="4" height="6" rx="2"/><path d="M6 20h4"/><path d="M14 10h4"/><path d="M6 14h2v6"/><path d="M14 4h2v6"/>"#
);
glyph!(PULSE, r#"<path d="M2 12H7L10 3L14 21L17 12H22"/>"#);
glyph!(ARROW, r#"<path d="m9 18 6-6-6-6"/>"#);
glyph!(
    PANEL,
    r#"<rect width="18" height="18" x="3" y="3" rx="2"/><path d="M9 3v18"/>"#
);
glyph!(X, r#"<path d="M18 6 6 18"/><path d="m6 6 12 12"/>"#);
glyph!(CHECK, r#"<path d="m5 12 4 4L19 6"/>"#);
glyph!(
    COMMAND,
    r#"<path d="M15 6v12a3 3 0 1 0 3-3H6a3 3 0 1 0 3 3V6a3 3 0 1 0-3 3h12a3 3 0 1 0-3-3"/>"#
);
glyph!(
    RETURN,
    r#"<path d="m9 10-5 5 5 5"/><path d="M20 4v7a4 4 0 0 1-4 4H4"/>"#
);
glyph!(
    ALERT,
    r#"<circle cx="12" cy="12" r="10"/><path d="M12 8v4m0 4h.01"/>"#
);
glyph!(
    COPY,
    r#"<rect width="14" height="14" x="8" y="8" rx="2" ry="2"/><path d="M4 16c-1.1 0-2-.9-2-2V4c0-1.1.9-2 2-2h10c1.1 0 2 .9 2 2"/>"#
);
glyph!(
    REFRESH,
    r#"<path d="M21 12a9 9 0 1 1-9-9c2.52 0 4.93 1 6.74 2.74L21 8"/><path d="M21 3v5h-5"/>"#
);
glyph!(
    SETTINGS,
    r#"<path d="M3 7h4m5 0h9M3 17h9m5 0h4"/><circle cx="9.5" cy="7" r="2.5"/><circle cx="14.5" cy="17" r="2.5"/>"#
);
