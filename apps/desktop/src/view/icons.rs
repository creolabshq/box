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
glyph!(
    LOCK,
    r#"<rect x="4" y="10" width="16" height="11" rx="3"/><path d="M7.5 10V7a4.5 4.5 0 0 1 9 0v3M12 14v3"/>"#
);
glyph!(PULSE, r#"<path d="M2 12H7L10 3L14 21L17 12H22"/>"#);
glyph!(
    PANEL,
    r#"<rect width="18" height="18" x="3" y="3" rx="2"/><path d="M9 3v18"/>"#
);
glyph!(X, r#"<path d="M18 6 6 18"/><path d="m6 6 12 12"/>"#);
glyph!(CHECK, r#"<path d="m5 12 4 4L19 6"/>"#);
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
glyph!(
    LAPTOP,
    r#"<rect x="4" y="4" width="16" height="12" rx="2"/><path d="M4 16l-2 4h20l-2-4"/>"#
);
glyph!(
    SERVER,
    r#"<rect x="2" y="3" width="20" height="7" rx="2"/><rect x="2" y="14" width="20" height="7" rx="2"/><path d="M6 6.5h.01M6 17.5h.01"/>"#
);
glyph!(
    FOLDER,
    r#"<path d="M7 4H4a2 2 0 0 0-2 2v2m8-3 2 2h3m3 0h2a2 2 0 0 1 2 2v1m0 3v3m-1 3a2 2 0 0 1-1 1h-3m-3 0h-4m-3 0H4a2 2 0 0 1-2-2m0-3v-4"/>"#
);
glyph!(
    THREADS,
    r#"<path d="M5 4v12q0 3 3 3h3M5 8h6"/><circle cx="15" cy="8" r="3"/><circle cx="15" cy="19" r="3"/>"#
);
glyph!(
    BOT,
    r#"<rect x="4" y="7" width="16" height="13" rx="3"/><path d="M12 7V3H9m0 9v3m6-3v3M2 12h2m16 0h2"/>"#
);
glyph!(
    PULL_REQUEST,
    r#"<circle cx="6" cy="6" r="3"/><circle cx="6" cy="18" r="3"/><circle cx="18" cy="18" r="3"/><path d="M6 9v6m12 0v-5a4 4 0 0 0-4-4h-2m3-3-3 3 3 3"/>"#
);
glyph!(
    MERGED,
    r#"<circle cx="6" cy="6" r="3"/><circle cx="6" cy="18" r="3"/><circle cx="18" cy="12" r="3"/><path d="M6 9v6M6 9q2 3 9 3"/>"#
);
glyph!(
    CLOSED,
    r#"<circle cx="6" cy="6" r="3"/><circle cx="6" cy="18" r="3"/><circle cx="18" cy="18" r="3"/><path d="M6 9v6m9-12 6 6m0-6-6 6"/>"#
);
glyph!(
    DONE,
    r#"<circle cx="12" cy="12" r="10"/><path d="m8 12 3 3 5-6"/>"#
);
glyph!(
    PENDING,
    r#"<path d="M12 3h.01M6 5h.01M3 10h.01M4 16h.01M9 20h.01M15 20h.01M20 16h.01M21 10h.01M18 5h.01" stroke-width="3"/>"#
);
glyph!(
    REPLY,
    r#"<path d="M12 5H4v15h15v-8M10 14l1-4 8-8 3 3-8 8-4 1Z"/>"#
);
glyph!(
    CLOCK,
    r#"<circle cx="12" cy="12" r="10"/><path d="M12 6v6l4 2"/>"#
);
glyph!(
    CLAUDE,
    r#"<path d="m2 10 20 4M2 14l20-4M4 18 20 6M8 21 16 3m-4 19V2m4 19L8 3m12 15L4 6" stroke-width="2.5"/>"#
);
glyph!(
    CODEX,
    r#"<path d="M8 14V7l6-3.5a5 5 0 0 1 7 6M12 16l-6-3.5v-7a5 5 0 0 1 9-2M16 14l-6 3.5L4 14a5 5 0 0 1 2-9M16 10v7l-6 3.5a5 5 0 0 1-7-6M12 8l6 3.5v7a5 5 0 0 1-9 2M8 10l6-3.5 6 3.5a5 5 0 0 1-2 9" stroke-width="1.6"/>"#
);
