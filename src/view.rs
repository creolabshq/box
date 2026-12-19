mod icons;
pub mod theme;

use crate::{BoxApp, Feedback, Page};
use rune::edit::TextSubstitutions;
use rune::{
    Color, ColorScheme, Cx, El, Icon, LiveRegion, ScrollSpec, Shadow, TextStyle, Tx, col, el, icon,
    row, text, text_input,
};
use rune_kit::Kit;
use theme::{FOCUS, TITLE, neutral};

const RAIL: f32 = 76.;
const DRAWER: f32 = 200.;
pub const DOCK_AT: f32 = 640.;
pub const HEADER: f32 = 52.;

fn button(k: &Kit, key: &'static str, label: &'static str) -> El {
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

fn mark(k: &Kit, size: f32, radius: f32) -> El {
    el().size(size, size)
        .center()
        .radius(radius)
        .fill(k.c.bg_accent)
        .child(icon(&icons::BOX, size * 0.55).color(k.c.submit_fg))
        .a11y_hidden()
}

pub fn window(app: &BoxApp, cx: &mut Cx<BoxApp>) -> El {
    let k = neutral(match app.appearance.choice {
        ColorScheme::System => cx.system_dark(),
        ColorScheme::Light => false,
        ColorScheme::Dark => true,
    });
    let c = &k.c;
    let compact = cx.window_width() < DOCK_AT;
    let top = cx.full_screen_top_inset();
    let inset = (cx.titlebar_inset() - RAIL).max(0.);
    let docked = app.page == Page::Base64 && !compact && !app.drawer_collapsed;
    let content = match app.page {
        Page::Home => home(app, k).key("home-page"),
        Page::Base64 => editor(app, k).key("editor"),
    };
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
                .child(header(app, k, compact, docked, inset))
                .child(el().h(1.).w_full().fill(c.border_muted))
                .child(content),
        );
    if compact && let Some(trigger) = &app.overlay_return {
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
    window
}

fn rail(app: &BoxApp, k: &Kit) -> El {
    let c = &k.c;
    let nav = |key, name, glyph: &'static Icon, page| {
        let selected = app.page == page;
        option(k, key, name, selected)
            .size(44., 40.)
            .help(name)
            .child(icon(glyph, 18.).color(if selected { c.text_base } else { c.text_muted }))
    };
    col()
        .w(RAIL)
        .h_full()
        .items_center()
        .fill(c.page)
        .pb(14.)
        .child(el().w_full().h(HEADER).window_drag())
        .child(el().pt(4.).pb(16.).child(mark(k, 36., k.radius.md)))
        .child(
            col()
                .role("listbox")
                .label("Main")
                .focus_group()
                .on_focus_group_move(|app: &mut BoxApp, item, tx| {
                    app.select(
                        if item.index == 0 {
                            Page::Home
                        } else {
                            Page::Base64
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
                ),
        )
        .child(el().grow(1.))
        .child(
            text(env!("CARGO_PKG_VERSION"))
                .font(k.ty.small)
                .color(c.text_muted),
        )
}

fn drawer(app: &BoxApp, k: &Kit, inset: f32) -> El {
    let c = &k.c;
    let tool = option(k, "drawer-base64", "Base64", true)
        .w_full()
        .h(32.)
        .px(8.)
        .gap(8.)
        .on_press(BoxApp::open_base64)
        .child(icon(&icons::BINARY, 16.).color(c.text_base))
        .child(text("Base64").font(k.ty.body).color(c.text_base).grow(1.));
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

fn input_error(app: &BoxApp) -> Option<&'static str> {
    match app.feedback {
        Feedback::OutOfMemory => Some("Not enough memory to encode this text."),
        Feedback::WorkerUnavailable => Some("Couldn’t start encoding. Try again."),
        _ => None,
    }
}

fn with_status(row: El, app: &BoxApp, k: &Kit) -> El {
    let c = &k.c;
    if app.input.text.is_empty() {
        return row;
    }
    let (description, color) = match input_error(app) {
        Some(message) => (message, c.danger.fg),
        None => ("Contains input", c.text_muted),
    };
    row.description(description)
        .child(el().size(6., 6.).radius(3.).fill(color).a11y_hidden())
}

fn header(app: &BoxApp, k: &Kit, compact: bool, docked: bool, inset: f32) -> El {
    let c = &k.c;
    let title = match app.page {
        Page::Home => "Home",
        Page::Base64 => "Base64",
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
    if app.page == Page::Home {
        return bar;
    }
    let empty = app.result.text.is_empty();
    let copied = matches!(app.feedback, Feedback::Copied { .. });
    let caption = if copied {
        text("Copied").key("copied")
    } else {
        text("Copy result")
    };
    bar.child(
        button(k, "clear", "Clear")
            .size(if compact { 32. } else { 80. }, 32.)
            .gap(6.)
            .help("Clear")
            .child(icon(&icons::X, 16.).color(c.text_base))
            .children((!compact).then(|| text("Clear").font(k.ty.body_medium).color(c.text_base)))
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

fn home(app: &BoxApp, k: &Kit) -> El {
    let c = &k.c;
    let tool = button(k, "base64", "Base64")
        .w_full()
        .radius(k.radius.lg)
        .px(12.)
        .py(10.)
        .border(1., c.border_muted)
        .gap(12.)
        .on_press(BoxApp::open_base64)
        .child(
            el().size(32., 32.)
                .center()
                .fill(c.bg_button_neutral)
                .radius(k.radius.md)
                .child(icon(&icons::BINARY, 16.).color(c.text_base)),
        )
        .child(
            col()
                .grow(1.)
                .child(
                    text("Base64")
                        .font(TextStyle::new(14., 700.).lh(20.))
                        .color(c.text_base),
                )
                .child(
                    text("Encode text to Base64")
                        .font(k.ty.small)
                        .color(c.text_muted),
                ),
        );
    let section = |name| {
        text(name)
            .font(k.ty.small_medium)
            .color(c.text_muted)
            .pt(14.)
            .pb(2.)
    };
    let shortcut = |name, key: El, action| {
        row()
            .gap(16.)
            .child(
                row()
                    .w(28.)
                    .center_y()
                    .gap(2.)
                    .role("text")
                    .label(name)
                    .child(icon(&icons::COMMAND, 13.).color(c.text_base))
                    .child(key.color(c.text_base).a11y_hidden()),
            )
            .child(text(action).font(k.ty.text_small).color(c.text_muted))
    };
    let intro = col()
        .w_full()
        .max_w(520.)
        .px(24.)
        .gap(8.)
        .child(mark(k, 40., k.radius.lg))
        .child(
            text("Box")
                .font(TextStyle::new(20., 600.).lh(28.))
                .color(c.text_base)
                .pt(8.),
        )
        .child(
            text("Everyday tools, one click away.")
                .font(k.ty.body)
                .color(c.text_muted),
        )
        .child(section("Tools"))
        .child(with_status(tool, app, k).child(icon(&icons::ARROW, 16.).color(c.text_muted)))
        .child(section("Shortcuts"))
        .child(
            col()
                .gap(4.)
                .child(shortcut(
                    "Command B",
                    text("B").font(k.ty.text_small_medium),
                    "Show or hide the Tools drawer",
                ))
                .child(shortcut(
                    "Command Return",
                    icon(&icons::RETURN, 13.),
                    "Copy the result",
                )),
        );
    col().grow(1.).w_full().center().child(intro)
}

fn editor(app: &BoxApp, k: &Kit) -> El {
    let c = &k.c;
    let input = text_input(&app.input, k.ty.body)
        .key("input")
        .on_edit(|s: &mut BoxApp| &mut s.input)
        .return_inserts_newline(true)
        .autocorrect(false)
        .text_substitutions(TextSubstitutions::NONE)
        .on_input_paste(BoxApp::paste)
        .on_input_change(BoxApp::edited);
    let result = text_input(&app.result, k.ty.mono)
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
            "Text",
            input,
            app.input.focused,
            false,
            input_error(app),
        ))
        .child(field(k, "Base64", result, app.result.focused, true, None));
    if matches!(app.feedback, Feedback::CopyFailed) {
        body.child(
            text("Copy failed. Select the result and press ⌘C.")
                .key("copy-error")
                .font(k.ty.body)
                .color(c.danger.fg)
                .wrap()
                .live_region(LiveRegion::Assertive),
        )
    } else {
        body
    }
}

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
        input = input.invalid(true).description(message);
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
                .color(c.text_base),
        );
    if focused {
        viewport = viewport.border(2., c.surface_weak);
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
                .key("input-error")
                .gap(6.)
                .child(
                    el().pt(3.)
                        .child(icon(&icons::ALERT, 14.).color(c.danger.icon))
                        .a11y_hidden(),
                )
                .child(
                    text(message)
                        .grow(1.)
                        .wrap()
                        .font(k.ty.small)
                        .color(c.danger.fg)
                        .live_region(LiveRegion::Assertive),
                )
        }))
}
