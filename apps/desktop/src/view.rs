mod activity;
mod brand;
mod icons;
pub mod theme;

use crate::{BoxApp, Feedback, Page};
pub use activity::rejection;
use box_core::base64::{Direction, Error};
use rune::edit::TextSubstitutions;
use rune::{
    Color, ColorScheme, Cx, El, FocusGroupAxis, GridTrack, Icon, LiveRegion, ScrollSpec, Shadow,
    Spring, Tx, col, el, icon, row, text, text_input,
};
use rune_kit::{Kit, ScrollBar};
use theme::{FOCUS, PAGE_TITLE, TITLE};

const RAIL: f32 = 76.;
const SIDEBAR: f32 = 248.;
const EXPAND_AT: f32 = 1000.;
const DRAWER: f32 = 200.;
pub const DOCK_AT: f32 = 640.;
pub const HEADER: f32 = 64.;

fn button(k: &Kit, key: &str, label: impl Into<String>) -> El {
    let control = row()
        .key(key)
        .role("button")
        .label(label)
        .focusable(true)
        .press_on_return()
        .tab_always(true)
        .no_window_drag()
        .radius(100.)
        .center();
    k.focus_ring(k.interactive(control), FOCUS.width, FOCUS.offset)
}

fn primary(k: &Kit, control: El) -> El {
    let c = &k.c;
    k.interactive_with(
        tactile_press(control).fill(c.bg_accent),
        c.contrast_hover,
        c.contrast_pressed,
    )
}

fn tactile_press(control: El) -> El {
    control
        .press_scale(0.97)
        .press_motion(Spring::new(0.14, 0.), Spring::new(0.22, 0.))
}

fn option(k: &Kit, key: &'static str, label: &'static str, selected: bool) -> El {
    let item = button(k, key, label)
        .role("option")
        .radius(k.radius.md)
        .focus_selected(selected);
    if selected {
        item.fill(k.c.surface_weak).child(
            el().pin(Some(0.), Some(10.), None, None)
                .size(3., 16.)
                .radius(2.)
                .fill(k.c.icon_accent)
                .a11y_hidden(),
        )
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
    let dark = match app.appearance.choice {
        ColorScheme::System => cx.system_dark(),
        ColorScheme::Light => false,
        ColorScheme::Dark => true,
    };
    let k = theme::kit(dark, cx.system_increased_contrast());
    let c = &k.c;
    let width = cx.window_width();
    let top = cx.full_screen_top_inset();
    let expanded = width >= EXPAND_AT;
    let sidebar = if expanded { SIDEBAR } else { RAIL };
    let inset = (cx.titlebar_inset() - sidebar).max(0.);
    let docked = app.page == Page::Base64 && width >= DOCK_AT && !app.drawer_collapsed;
    let separate = docked && !expanded;
    let mut window = row()
        .key("window")
        .w_full()
        .h_full()
        .pt(top)
        .instant_changes()
        .fill(c.bg_base)
        .on_key_preview(BoxApp::shortcut)
        .child(rail(app, k, expanded, docked).modal_exempt(true));
    if separate {
        window = window.child(drawer(app, k, inset).focus_return("drawer-base64"));
    }
    window = window.child(el().w(1.).h_full().fill(c.border_muted));
    let (title, content) = match app.page {
        Page::Home => return window.child(el().key("home-page").grow(1.).h(HEADER).window_drag()),
        Page::Base64 => ("Base64", editor(app, k).key("editor")),
        Page::Activity => ("Agent activity", activity::page(&app.activity, k, cx)),
    };
    let mut overlays = Vec::new();
    let compact = width < DOCK_AT || (separate && width < DOCK_AT + DRAWER);
    window = window.child(
        col()
            .key("page")
            .grow(1.)
            .min_w(0.)
            .h_full()
            .child(header(app, k, title, compact, docked, inset, &mut overlays))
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

fn rail(app: &BoxApp, k: &Kit, expanded: bool, docked: bool) -> El {
    let c = &k.c;
    let nav = |key, name, glyph: &'static Icon, page| {
        let selected = app.page == page;
        let item = option(k, key, name, selected).h(36.).help(name).child(
            icon(glyph, 18.)
                .color(if selected { c.icon_base } else { c.icon_muted })
                .a11y_hidden(),
        );
        if expanded {
            item.w_full().px(12.).gap(10.).child(
                text(name)
                    .grow(1.)
                    .font(k.ty.text_small_medium)
                    .color(if selected { c.text_base } else { c.text_muted })
                    .a11y_hidden(),
            )
        } else {
            item.w(44.)
        }
    };
    let brand = row()
        .w_full()
        .h(HEADER)
        .center_y()
        .window_drag()
        .child(brand::mark(k.dark));
    let brand = if expanded {
        brand
            .px(12.)
            .gap(10.)
            .child(text(crate::APP.0).font(PAGE_TITLE).color(c.text_base))
    } else {
        brand.center()
    };
    let rail = col()
        .w(if expanded { SIDEBAR } else { RAIL })
        .h_full()
        .items_center()
        .fill(c.page)
        .px(12.)
        .pb(16.)
        .child(el().w_full().h(HEADER).window_drag())
        .child(brand)
        .child(
            col()
                .w_full()
                .items_center()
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
                .gap(2.)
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
        .children((expanded && docked).then(|| {
            col()
                .key("drawer")
                .focus_return("drawer-base64")
                .w_full()
                .pt(16.)
                .gap(16.)
                .child(el().w_full().h(1.).fill(c.border_muted))
                .child(tools(app, k))
        }))
        .child(el().grow(1.));
    rail.children(update_slot(app, k, expanded)).child(
        text(env!("CARGO_PKG_VERSION"))
            .font(k.ty.small)
            .color(c.text_muted),
    )
}

/// Above the version: the staged release's restart, else the installer link, else the one-time
/// rollback notice. Labels wrap inside the rail, so the drawer never hides or widens them.
fn update_slot(app: &BoxApp, k: &Kit, expanded: bool) -> Option<El> {
    let width = if expanded { SIDEBAR - 24. } else { 64. };
    let c = &k.c;
    let updates = app.updates.as_ref()?;
    let action = |key, label: String, color| {
        button(k, key, &label)
            .w(width)
            .radius(k.radius.md)
            .py(6.)
            .mb(8.)
            .help(&label)
            .child(
                text(label)
                    .w(width - 4.)
                    .wrap_anywhere()
                    .align(rune::Align::Center)
                    .font(k.ty.small_medium)
                    .color(color)
                    .a11y_hidden(),
            )
    };
    if let Some((version, busy)) = updates.ready() {
        let label = format!("Box {version} is ready — Restart to update");
        let restart = primary(k, action("restart", label, c.submit_fg))
            .disabled(busy)
            .on_press(BoxApp::restart);
        return Some(k.disabled_dim(restart, busy));
    }
    if let Some(version) = updates.download() {
        let label = format!("Download Box {version}");
        return Some(
            action("download", label, c.text_base)
                .fill(c.bg_button_neutral)
                .on_press(BoxApp::download_installer),
        );
    }
    let notice = text(updates.notice()?)
        .key("update-notice")
        .w(width - 4.)
        .mb(8.)
        .wrap_anywhere()
        .align(rune::Align::Center)
        .font(k.ty.small)
        .color(c.text_muted)
        .live_region(LiveRegion::Polite);
    Some(notice)
}

fn tools(app: &BoxApp, k: &Kit) -> El {
    let c = &k.c;
    let tool = option(k, "drawer-base64", "Base64", true)
        .w_full()
        .h(36.)
        .px(12.)
        .gap(10.)
        .on_press(BoxApp::open_base64)
        .child(icon(&icons::BINARY, 18.).color(c.icon_base).a11y_hidden())
        .child(
            text("Base64")
                .font(k.ty.text_small_medium)
                .color(c.text_base)
                .a11y_hidden()
                .grow(1.),
        );
    col()
        .w_full()
        .role("listbox")
        .label("Tools")
        .focus_group()
        .child(with_status(tool, app, k))
}

fn drawer(app: &BoxApp, k: &Kit, inset: f32) -> El {
    let c = &k.c;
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
        .child(tools(app, k))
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
    title: &'static str,
    compact: bool,
    docked: bool,
    inset: f32,
    overlays: &mut Vec<El>,
) -> El {
    let c = &k.c;
    let padding = if compact { 12. } else { 24. };
    let bar = row()
        .w_full()
        .h(HEADER - 1.)
        .pl(padding + if docked { 0. } else { inset })
        .pr(padding)
        .center_y()
        .gap(if compact { 6. } else { 8. })
        .window_drag()
        .children((app.page == Page::Base64).then(|| {
            tactile_press(button(k, "toggle-drawer", "Toggle Tools drawer"))
                .size(32., 32.)
                .expanded(docked || app.overlay_return.is_some())
                .help("Toggle Tools drawer (⌘B)")
                .child(icon(&icons::PANEL, 16.).color(c.text_base))
                .on_press(|app: &mut BoxApp, tx: &mut Tx| app.toggle_drawer(tx, tx.focus_visible()))
        }))
        .child(
            text(title)
                .font(if compact { TITLE } else { PAGE_TITLE })
                .color(c.text_base)
                .role("heading"),
        )
        .child(el().grow(1.));
    if app.page == Page::Activity
        && matches!(&app.activity.screen, crate::activity::Screen::Connected(connection) if !connection.manage)
    {
        return bar
            .child(activity::switch(app.activity.view, k))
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
                .size(
                    if compact { 32. } else { 76. },
                    if compact { 32. } else { 36. },
                )
                .gap(6.)
                .help("Clear")
                .child(icon(&icons::X, 16.).color(c.text_base))
                .children((!compact).then(|| {
                    text("Clear")
                        .font(k.ty.text_small_medium)
                        .color(c.text_muted)
                        .a11y_hidden()
                }))
                .on_press(|app: &mut BoxApp, tx: &mut Tx| {
                    app.reset_session(tx);
                    tx.focus("input", false);
                }),
        )
        .child(
            k.disabled_dim(primary(k, button(k, "copy", "Copy result")), empty)
                .size(
                    if compact { 32. } else { 124. },
                    if compact { 32. } else { 36. },
                )
                .gap(6.)
                .help("Copy result (⌘↩)")
                .keyboard_focus_only()
                .preserve_focus_on_press(true)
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
                .children((!compact).then(|| {
                    caption
                        .font(k.ty.text_small_medium)
                        .color(c.submit_fg)
                        .a11y_hidden()
                }))
                .on_press(BoxApp::copy),
        )
}

fn direction(app: &BoxApp, k: &Kit) -> El {
    let choice = |key, label, help, direction| {
        let control = button(k, key, label)
            .help(help)
            .on_press(move |app: &mut BoxApp, tx: &mut Tx| app.set_direction(direction, tx));
        (label, app.direction == direction, control)
    };
    segments(
        k,
        "Direction",
        [
            choice("encode", "Encode", "Encode (⌘E)", Direction::Encode),
            choice("decode", "Decode", "Decode (⌘D)", Direction::Decode),
        ],
    )
}

fn segments<const N: usize>(
    k: &Kit,
    label: &'static str,
    choices: [(&'static str, bool, El); N],
) -> El {
    let c = &k.c;
    let tracks = choices.each_ref().map(|(name, _, _)| {
        let width = rune::text::measure(name, &[], k.ty.small_medium, None)
            .0
            .ceil();
        GridTrack::new(width + 24., 1.)
    });
    let mut group = row()
        .key(label)
        .role("radiogroup")
        .label(label)
        .focus_group()
        .focus_group_axis(FocusGroupAxis::Horizontal)
        .grid_columns(&tracks)
        .padding(3.)
        .gap(2.)
        .radius(100.)
        .border(1., c.border_muted)
        .fill(c.surface_weak);
    if let Some(index) = choices.iter().position(|(_, selected, _)| *selected) {
        group = group.child(
            selection(k)
                .key(format!("{label}-pill"))
                .grid_place(index, 1, 0, 1),
        );
    }
    group.children(
        choices
            .into_iter()
            .enumerate()
            .map(|(i, (name, selected, control))| {
                control
                    .grid_place(i, 1, 0, 1)
                    .role("radio")
                    .checked(selected)
                    .focus_selected(selected)
                    .keyboard_focus_only()
                    .preserve_focus_on_press(true)
                    .on_key_preview(|_: &mut BoxApp, _: &rune::KeyEvent, tx: &mut Tx| {
                        tx.instant();
                        false
                    })
                    .h(28.)
                    .hover(Color::TRANSPARENT)
                    .hover_group()
                    .child(
                        text(name)
                            .font(k.ty.small_medium)
                            .color(if selected { c.text_base } else { c.text_faint })
                            .group_color(c.text_base)
                            .a11y_hidden(),
                    )
            }),
    )
}

fn selection(k: &Kit) -> El {
    const LEAD: Spring = Spring::new(0.11, 0.);
    const TRAIL: Spring = Spring::new(0.28, 0.);
    let (contact, lift) = if k.dark { (0.36, 0.20) } else { (0.08, 0.06) };
    el().h(28.)
        .radius(100.)
        .fill(if k.dark {
            Color::WHITE.alpha(0.14)
        } else {
            k.c.bg_button_neutral
        })
        .border_gradient(0.5, k.c.border_strong, k.c.border_base)
        .box_shadow(Shadow {
            y: 2.,
            blur: 5.,
            color: Color::BLACK.alpha(lift),
            ..Shadow::default()
        })
        .box_shadow(Shadow {
            y: 1.,
            blur: 1.5,
            color: Color::BLACK.alpha(contact),
            ..Shadow::default()
        })
        .a11y_hidden()
        .animated_changes()
        .motion(LEAD)
        .lead(LEAD, TRAIL)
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
        (c.surface_base, c.border_muted)
    } else {
        (c.bg_base, c.border_base)
    };
    if let Some(message) = error {
        input = input.invalid(true).description_static(message);
        border = c.danger.border;
    } else if focused {
        border = c.border_focus;
    }
    let bar = theme::scroll_bar(k);
    // Keep the focus or hover ring inside the border, even when the field is invalid.
    let mut viewport = col()
        .w_full()
        .grow(1.)
        .min_h(0.)
        .padding(10.)
        .pr(bar.strip())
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
                .caret(c.border_focus, c.icon_accent.alpha(0.25))
                .color(c.text_base),
        );
    if focused {
        let ring = if error.is_some() {
            c.danger.border.alpha(0.16)
        } else {
            c.icon_accent.alpha(0.32)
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
        .gap(8.)
        .child(text(label).font(k.ty.text_small_medium).color(c.text_muted))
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
                .child(
                    viewport
                        .scroll_bar_styled(bar)
                        .preserve_focus_on_press(true),
                ),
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
