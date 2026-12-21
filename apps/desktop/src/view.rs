mod activity;
mod brand;
mod icons;
pub mod theme;

use crate::{BoxApp, Feedback, Page};
pub use activity::rejection;
use box_core::base64::{Direction, Error};
use rune::edit::TextSubstitutions;
use rune::{
    Color, ColorScheme, Cx, El, FocusGroupAxis, Icon, LiveRegion, ScrollSpec, Shadow, TextStyle,
    Tx, col, el, icon, row, text, text_input,
};
use rune_kit::Kit;
use theme::{FOCUS, TITLE};

const RAIL: f32 = 76.;
const DRAWER: f32 = 200.;
pub const DOCK_AT: f32 = 640.;
pub const HEADER: f32 = 52.;

fn button(k: &Kit, key: &'static str, label: impl Into<String>) -> El {
    let control = row()
        .key(key)
        .role("button")
        .label(label)
        .focusable(true)
        .press_on_return()
        .tab_always(true)
        .no_window_drag()
        .radius(k.radius.md)
        .center();
    k.focus_ring(k.interactive(control), FOCUS.width, FOCUS.offset)
}

fn option(k: &Kit, key: &'static str, label: &'static str, selected: bool) -> El {
    let item = button(k, key, label)
        .role("option")
        .focus_selected(selected);
    if selected {
        item.fill(k.c.surface_weak)
    } else {
        item
    }
}

/// What a conversion error tells the user, without quoting the input.
pub fn explain(error: Error) -> &'static str {
    match error {
        Error::InvalidCharacter => {
            "This is not standard Base64. Use only A–Z, a–z, 0–9, + and /. Box ignores spaces, tabs and line breaks, but not other space characters or URL-safe - and _."
        }
        Error::InvalidLength => {
            "The Base64 has the wrong length. Characters are missing or there are too many."
        }
        Error::InvalidPadding => {
            "The = padding is missing or wrong. The Base64 can end with = or ==, and nothing can follow."
        }
        Error::UnusedBits => {
            "The last character before the padding is not valid. The Base64 may be changed or cut."
        }
        Error::InvalidUtf8 => "This is valid Base64, but the decoded bytes are not UTF-8 text.",
        Error::OutOfMemory => "Not enough memory to convert this text.",
    }
}

fn shown_error(app: &BoxApp) -> Option<Error> {
    match app.feedback {
        Feedback::Failed { error, .. } => Some(error),
        _ => None,
    }
}

pub fn window(app: &BoxApp, cx: &mut Cx<BoxApp>) -> El {
    let k = theme::kit(match app.appearance.choice {
        ColorScheme::System => cx.system_dark(),
        ColorScheme::Light => false,
        ColorScheme::Dark => true,
    });
    let c = &k.c;
    let width = cx.window_width();
    let top = cx.full_screen_top_inset();
    let inset = (cx.titlebar_inset() - RAIL).max(0.);
    let docked = app.page == Page::Base64 && width >= DOCK_AT && !app.drawer_collapsed;
    // Leave room for both direction segments when the drawer takes part of the header.
    let compact = width < DOCK_AT || (docked && width < DOCK_AT + DRAWER);
    let content = match app.page {
        Page::Home => home(app, k).key("home-page"),
        Page::Base64 => editor(app, k).key("editor"),
        Page::Activity => activity::page(&app.activity, k, cx),
    };
    let mut overlays = Vec::new();
    let mut window = row()
        .key("window")
        .w_full()
        .h_full()
        .pt(top)
        .instant_changes()
        .fill(c.bg_base)
        .on_key_preview(BoxApp::shortcut)
        .child(rail(app, k).modal_exempt(true));
    if docked {
        window = window.child(drawer(app, k, inset));
    }
    window = window
        .child(el().w(1.).h_full().fill(c.border_muted))
        .child(
            col()
                .key("page")
                .grow(1.)
                .min_w(0.)
                .h_full()
                .child(header(app, k, compact, docked, inset, &mut overlays))
                .child(el().h(1.).w_full().fill(c.border_muted))
                .child(content),
        );
    if width < DOCK_AT
        && let Some(trigger) = &app.overlay_return
    {
        let panel = drawer(app, k, inset)
            .role("dialog")
            .label("Tools")
            .on_key_preview(BoxApp::shortcut)
            .modal_tx(true, BoxApp::dismiss_overlay)
            .focus_return(trigger)
            .box_shadow(Shadow {
                y: 12.,
                blur: 32.,
                color: c.scrim,
                ..Shadow::default()
            });
        window = window.child(
            el().key("scrim")
                .pin(Some(RAIL), Some(top), Some(0.), Some(0.))
                .fill(c.scrim)
                .clip_soft(0.)
                // Resizing across the breakpoint also closes the overlay.
                .on_unmount(BoxApp::dismiss_overlay)
                .child(panel),
        );
    }
    window.children(overlays)
}

fn rail(app: &BoxApp, k: &Kit) -> El {
    let c = &k.c;
    let nav = |key, name, glyph: &'static Icon, page| {
        let selected = app.page == page;
        option(k, key, name, selected)
            .size(44., 40.)
            .help(name)
            .child(icon(glyph, 18.).color(if selected {
                c.icon_accent
            } else {
                c.text_muted
            }))
    };
    let rail = col()
        .w(RAIL)
        .h_full()
        .items_center()
        .fill(c.page)
        .pb(14.)
        .child(el().w_full().h(HEADER).window_drag())
        .child(el().h(56.).pb(12.).center().child(brand::mark(k.dark)))
        .child(
            col()
                .role("listbox")
                .label("Main")
                .focus_group()
                .on_focus_group_move(|app: &mut BoxApp, item, tx| {
                    app.select(
                        match item.index {
                            0 => Page::Home,
                            1 => Page::Base64,
                            _ => Page::Activity,
                        },
                        tx,
                    );
                })
                .gap(6.)
                .child(
                    nav("home", "Home", &icons::HOME, Page::Home)
                        .on_press(|app: &mut BoxApp, tx: &mut Tx| app.select(Page::Home, tx)),
                )
                .child(
                    nav("tools", "Tools", &icons::WRENCH, Page::Base64)
                        .on_press(BoxApp::open_base64),
                )
                .child(
                    nav("activity", "Agent activity", &icons::PULSE, Page::Activity)
                        .on_press(BoxApp::open_activity),
                ),
        )
        .child(el().grow(1.));
    rail.children(update_slot(app, k)).child(
        text(env!("CARGO_PKG_VERSION"))
            .font(k.ty.small)
            .color(c.text_muted),
    )
}

/// Above the version: the staged release's restart, else the installer link, else the one-time
/// rollback notice. Labels wrap inside the rail, so the drawer never hides or widens them.
fn update_slot(app: &BoxApp, k: &Kit) -> Option<El> {
    let c = &k.c;
    let updates = app.updates.as_ref()?;
    let action = |key, label: String, fill, color| {
        button(k, key, &label)
            .w(64.)
            .py(6.)
            .mb(8.)
            .fill(fill)
            .help(&label)
            .child(
                text(label)
                    .w(60.)
                    .wrap_anywhere()
                    .align(rune::Align::Center)
                    .font(k.ty.small_medium)
                    .color(color)
                    .a11y_hidden(),
            )
    };
    if let Some((version, busy)) = updates.ready() {
        let label = format!("Box {version} is ready — Restart to update");
        let restart = action("restart", label, c.bg_accent, c.submit_fg)
            .disabled(busy)
            .on_press(BoxApp::restart);
        return Some(k.disabled_dim(restart, busy));
    }
    if let Some(version) = updates.download() {
        let label = format!("Download Box {version}");
        return Some(
            action("download", label, c.bg_button_neutral, c.text_base)
                .on_press(BoxApp::download_installer),
        );
    }
    let notice = text(updates.notice()?)
        .key("update-notice")
        .w(60.)
        .mb(8.)
        .wrap_anywhere()
        .align(rune::Align::Center)
        .font(k.ty.small)
        .color(c.text_muted)
        .live_region(LiveRegion::Polite);
    Some(notice)
}

fn drawer(app: &BoxApp, k: &Kit, inset: f32) -> El {
    let c = &k.c;
    let tool = option(k, "drawer-base64", "Base64", true)
        .w_full()
        .h(32.)
        .px(8.)
        .gap(8.)
        .on_press(BoxApp::open_base64)
        .child(icon(&icons::BINARY, 16.).color(c.icon_accent))
        .child(
            text("Base64")
                .font(k.ty.body_medium)
                .color(c.text_accent)
                .grow(1.),
        );
    col()
        .key("drawer")
        .w(DRAWER)
        .h_full()
        .fill(c.page)
        .border_sides([0., 0., 0., 1.], c.border_muted)
        .px(10.)
        .child(
            row()
                .w_full()
                .h(HEADER)
                .pl(8. + inset)
                .center_y()
                .window_drag()
                .child(text("Tools").font(TITLE).color(c.text_base)),
        )
        .child(
            col()
                .w_full()
                .role("listbox")
                .label("Tools")
                .focus_group()
                .child(with_status(tool, app, k)),
        )
}

fn with_status(row: El, app: &BoxApp, k: &Kit) -> El {
    let c = &k.c;
    if app.input.text.is_empty() {
        return row;
    }
    let (description, color) = match shown_error(app) {
        Some(_) => ("Contains input with an error", c.danger.fg),
        None => ("Contains input", c.text_muted),
    };
    row.description_static(description)
        .child(el().size(6., 6.).radius(3.).fill(color).a11y_hidden())
}

fn header(
    app: &BoxApp,
    k: &Kit,
    compact: bool,
    docked: bool,
    inset: f32,
    overlays: &mut Vec<El>,
) -> El {
    let c = &k.c;
    let title = match app.page {
        Page::Home => "Home",
        Page::Base64 => "Base64",
        Page::Activity => "Agent activity",
    };
    let bar = row()
        .w_full()
        .h(HEADER - 1.)
        .pl(12. + if docked { 0. } else { inset })
        .pr(12.)
        .center_y()
        .gap(8.)
        .window_drag()
        .children((app.page == Page::Base64).then(|| {
            button(k, "toggle-drawer", "Toggle Tools drawer")
                .size(32., 32.)
                .expanded(docked || app.overlay_return.is_some())
                .help("Toggle Tools drawer (⌘B)")
                .child(icon(&icons::PANEL, 16.).color(c.text_base))
                .on_press(|app: &mut BoxApp, tx: &mut Tx| app.toggle_drawer(tx, tx.focus_visible()))
        }))
        .child(text(title).font(TITLE).color(c.text_base))
        .child(el().grow(1.));
    if app.page == Page::Activity
        && matches!(&app.activity.screen, crate::activity::Screen::Connected(connection) if !connection.manage)
    {
        return bar
            .child(
                button(k, "refresh", "Refresh")
                    .size(32., 32.)
                    .help("Refresh")
                    .child(icon(&icons::REFRESH, 16.).color(c.text_base))
                    .on_press(BoxApp::refresh),
            )
            .child(activity::inactive_settings(&app.activity, k, overlays));
    }
    if app.page != Page::Base64 {
        return bar;
    }
    let empty = app.result.text.is_empty();
    let copied = matches!(app.feedback, Feedback::Copied { .. });
    let caption = if copied {
        text("Copied").key("copied")
    } else {
        text("Copy result")
    };
    bar.child(direction(app, k))
        .child(
            button(k, "clear", "Clear")
                .size(if compact { 32. } else { 80. }, 32.)
                .gap(6.)
                .help("Clear")
                .child(icon(&icons::X, 16.).color(c.text_base))
                .children(
                    (!compact).then(|| text("Clear").font(k.ty.body_medium).color(c.text_base)),
                )
                .on_press(|app: &mut BoxApp, tx: &mut Tx| {
                    app.reset_session(tx);
                    tx.focus("input", false);
                }),
        )
        .child(
            k.disabled_dim(button(k, "copy", "Copy result"), empty)
                .size(if compact { 32. } else { 124. }, 32.)
                .gap(6.)
                .help("Copy result (⌘↩)")
                .keyboard_focus_only()
                .preserve_focus_on_press(true)
                .fill(c.bg_accent)
                .disabled(empty)
                .child(
                    icon(
                        if compact && copied {
                            &icons::CHECK
                        } else {
                            &icons::COPY
                        },
                        16.,
                    )
                    .color(c.submit_fg),
                )
                .children((!compact).then(|| caption.font(k.ty.body_medium).color(c.submit_fg)))
                .on_press(BoxApp::copy),
        )
}

fn segments(k: &Kit, label: &'static str) -> El {
    row()
        .role("radiogroup")
        .label(label)
        .focus_group()
        .focus_group_axis(FocusGroupAxis::Horizontal)
        .padding(2.)
        .gap(2.)
        .radius(k.radius.md)
        .fill(k.c.bg_button_neutral)
}

fn segment(k: &Kit, key: &'static str, name: &'static str, selected: bool) -> El {
    let c = &k.c;
    let segment = button(k, key, name)
        .role("radio")
        .checked(selected)
        .focus_selected(selected)
        .h(28.)
        .px(12.)
        .radius(8.)
        .child(text(name).font(k.ty.body_medium).color(if selected {
            c.text_base
        } else {
            c.text_muted
        }));
    if !selected {
        return segment;
    }
    let fill = if k.dark {
        c.text_base.alpha(0.16)
    } else {
        c.bg_base
    };
    segment.fill(fill).box_shadow(Shadow {
        y: 1.,
        blur: 2.,
        color: Color::BLACK.alpha(0.14),
        ..Shadow::default()
    })
}

fn direction(app: &BoxApp, k: &Kit) -> El {
    let choice = |direction| {
        let (key, name, help) = match direction {
            Direction::Encode => ("encode", "Encode", "Encode (⌘E)"),
            Direction::Decode => ("decode", "Decode", "Decode (⌘D)"),
        };
        segment(k, key, name, app.direction == direction)
            .keyboard_focus_only()
            .preserve_focus_on_press(true)
            .help(help)
            .on_press(move |app: &mut BoxApp, tx: &mut Tx| app.set_direction(direction, tx))
    };
    segments(k, "Direction")
        .child(choice(Direction::Encode))
        .child(choice(Direction::Decode))
}

fn home(app: &BoxApp, k: &Kit) -> El {
    let c = &k.c;
    let launch = |key, title: &'static str, subtitle: &'static str, glyph: &'static Icon| {
        button(k, key, title)
            .w_full()
            .radius(k.radius.lg)
            .px(12.)
            .py(10.)
            .border(1., c.border_muted)
            .gap(12.)
            .child(
                el().size(32., 32.)
                    .center()
                    .fill(c.surface_weak)
                    .radius(k.radius.md)
                    .child(icon(glyph, 16.).color(c.icon_accent)),
            )
            .child(
                col()
                    .grow(1.)
                    .child(
                        text(title)
                            .font(TextStyle::new(14., 700.).lh(20.))
                            .color(c.text_base),
                    )
                    .child(text(subtitle).wrap().font(k.ty.small).color(c.text_muted)),
            )
    };
    let tool = launch(
        "base64",
        "Base64",
        "Convert text to Base64 and back",
        &icons::BINARY,
    )
    .on_press(BoxApp::open_base64);
    let activity = launch(
        "open-activity",
        "Agent activity",
        "Connect to T3 Code",
        &icons::PULSE,
    )
    .on_press(BoxApp::open_activity);
    let arrow = || icon(&icons::ARROW, 16.).color(c.text_muted);
    let section = |name| {
        text(name)
            .font(k.ty.small_medium)
            .color(c.text_muted)
            .pt(14.)
            .pb(2.)
    };
    let command = || icon(&icons::COMMAND, 13.).color(c.text_base);
    let key = |name| text(name).font(k.ty.text_small_medium).color(c.text_base);
    let shortcut = |name, keys: El, action| {
        row()
            .gap(16.)
            .child(
                row()
                    .w(64.)
                    .center_y()
                    .gap(2.)
                    .role("text")
                    .label(name)
                    .child(command())
                    .child(keys.a11y_hidden()),
            )
            .child(text(action).font(k.ty.text_small).color(c.text_muted))
    };
    let intro = col()
        .w_full()
        .max_w(520.)
        .px(24.)
        .gap(8.)
        .child(brand::wordmark(k.dark))
        .child(
            text("Everyday tools, one click away.")
                .font(k.ty.body)
                .color(c.text_muted),
        )
        .child(section("Overview"))
        .child(activity.child(arrow()))
        .child(section("Tools"))
        .child(with_status(tool, app, k).child(arrow()))
        .child(section("Shortcuts"))
        .child(
            col()
                .gap(4.)
                .child(shortcut(
                    "Command B",
                    key("B"),
                    "Show or hide the Tools drawer",
                ))
                .child(shortcut(
                    "Command E or Command D",
                    row()
                        .center_y()
                        .gap(2.)
                        .child(key("E /"))
                        .child(command())
                        .child(key("D")),
                    "Encode or decode",
                ))
                .child(shortcut(
                    "Command Return",
                    icon(&icons::RETURN, 13.).color(c.text_base),
                    "Copy the result",
                )),
        );
    col()
        .grow(1.)
        .min_h(0.)
        .w_full()
        .scroll(ScrollSpec::default())
        .child(col().w_full().min_h_frac(1.).py(20.).center().child(intro))
}

fn editor(app: &BoxApp, k: &Kit) -> El {
    let c = &k.c;
    // Labels follow the direction, and only the Base64 field uses the code font.
    let (from, to, input_font, result_font) = match app.direction {
        Direction::Encode => ("Text", "Base64", k.ty.body, k.ty.mono),
        Direction::Decode => ("Base64", "Text", k.ty.mono, k.ty.body),
    };
    let input = text_input(&app.input, input_font)
        .key("input")
        .on_edit(|s: &mut BoxApp| &mut s.input)
        .return_inserts_newline(true)
        .autocorrect(false)
        .text_substitutions(TextSubstitutions::NONE)
        .on_input_paste(BoxApp::paste)
        .on_input_change(BoxApp::edited);
    let result = text_input(&app.result, result_font)
        .key("result")
        .on_edit(|s: &mut BoxApp| &mut s.result);
    let body = col()
        .grow(1.)
        .min_h(0.)
        .w_full()
        .max_w(860.)
        .self_center()
        .px(24.)
        .pt(20.)
        .pb(24.)
        .gap(16.)
        .child(field(
            k,
            from,
            input,
            app.input.focused,
            false,
            shown_error(app).map(explain),
        ))
        .child(field(k, to, result, app.result.focused, true, None));
    let message = match app.feedback {
        Feedback::CopyFailed => {
            text("Copy failed. Select the result and press ⌘C.").key("copy-error")
        }
        Feedback::WorkerUnavailable => text("Couldn’t start the conversion. Try again."),
        _ => return body,
    };
    body.child(
        message
            .font(k.ty.body)
            .color(c.danger.fg)
            .wrap()
            .live_region(LiveRegion::Assertive),
    )
}

/// A labeled field. An error keeps its border through focus and shows below the field.
fn field(
    k: &Kit,
    label: &'static str,
    mut input: El,
    focused: bool,
    read_only: bool,
    error: Option<&'static str>,
) -> El {
    let c = &k.c;
    let (fill, mut border) = if read_only {
        (c.page, c.border_muted)
    } else {
        (c.bg_base, c.border_base)
    };
    if let Some(message) = error {
        input = input.invalid(true).description_static(message);
        border = c.danger.border;
    } else if focused {
        border = c.border_focus;
    }
    // Keep the focus or hover ring inside the border, even when the field is invalid.
    let mut viewport = col()
        .w_full()
        .grow(1.)
        .min_h(0.)
        .padding(7.)
        .radius(k.radius.md - 1.)
        .scroll(ScrollSpec::default())
        .child(
            input
                .label(label)
                .read_only(read_only)
                .no_focus_ring()
                .w_full()
                .min_h_frac(1.)
                .wrap_anywhere()
                .caret(c.border_focus, c.bg_accent.alpha(0.30))
                .color(c.text_base),
        );
    if focused {
        let ring = if error.is_some() {
            c.danger.border.alpha(0.16)
        } else {
            c.surface_weak
        };
        viewport = viewport.border(2., ring);
    } else {
        viewport = viewport
            .border(2., Color::TRANSPARENT)
            .group_border(c.border_base.alpha(0.3));
    }
    col()
        .w_full()
        .grow(1.)
        .min_h(0.)
        .gap(6.)
        .child(text(label).font(k.ty.body_medium).color(c.text_base))
        .child(
            col()
                .w_full()
                .grow(1.)
                .min_h(0.)
                .padding(1.)
                .radius(k.radius.md)
                .fill(fill)
                .border(1., border)
                .hover_group_pointer()
                .child(viewport),
        )
        .children(error.map(|message| {
            row()
                .key("error")
                .w_full()
                .items_start()
                .gap(6.)
                .child(
                    el().pt(3.)
                        .child(icon(&icons::ALERT, 14.).color(c.danger.icon))
                        .a11y_hidden(),
                )
                .child(
                    text(message)
                        .grow(1.)
                        .min_w(0.)
                        .wrap()
                        .font(k.ty.small)
                        .color(c.danger.fg),
                )
        }))
}
