mod icons;

use crate::{BoxApp, Feedback, Page};
use rune::edit::TextSubstitutions;
use rune::{
    Color, Current, Cx, El, Icon, LiveRegion, ScrollSpec, Shadow, TextStyle, Tx, col, el, icon,
    row, text, text_input,
};

const RAIL: f32 = 76.;
pub const HEADER: f32 = 52.;
const BODY: TextStyle = TextStyle::new(14., 400.).lh(20.);
const LABEL: TextStyle = TextStyle::new(14., 500.).lh(20.);
const TITLE: TextStyle = TextStyle::new(14., 600.).lh(20.);
const SMALL: TextStyle = TextStyle::new(12., 400.).lh(20.);

struct Neutral {
    body: Color,
    surface: Color,
    ink: Color,
    secondary: Color,
    accent: Color,
    on_accent: Color,
    muted: Color,
    line: Color,
    border: Color,
    error: Color,
}

impl Neutral {
    fn new(dark: bool) -> Self {
        let color = |light, night| Color::srgb(if dark { night } else { light });
        let ink = color(0x000000, 0xffffff);
        Self {
            body: color(0xf1f1f1, 0x1b1b1b),
            surface: color(0xffffff, 0x262626),
            ink,
            secondary: color(0x474747, 0x9e9e9e),
            accent: color(0x1b1b1b, 0xf1f1f1),
            on_accent: color(0xffffff, 0x111111),
            muted: ink.alpha(if dark { 0.047 } else { 0.055 }),
            line: ink.alpha(if dark { 0.102 } else { 0.078 }),
            border: color(0xd4d4d4, 0x525252),
            error: color(0xc0262c, 0xffaea7),
        }
    }

    fn button(&self, key: &'static str, label: &'static str) -> El {
        row()
            .key(key)
            .role("button")
            .label(label)
            .focusable(true)
            .radius(10.)
            .center()
            .hover(self.ink.alpha(0.051))
            .press(self.ink.alpha(0.102))
            .focus_ring(2., 3., self.accent)
    }

    fn mark(&self, size: f32, radius: f32) -> El {
        el().size(size, size)
            .center()
            .radius(radius)
            .fill(self.accent)
            .child(icon(&icons::BOX, size * 0.55).color(self.on_accent))
            .a11y_hidden()
    }
}

pub fn window(app: &BoxApp, cx: &mut Cx<BoxApp>) -> El {
    let c = Neutral::new(cx.system_dark());
    let content = match app.page {
        Page::Home => home(app, &c),
        Page::Base64 => editor(app, &c),
    };
    row()
        .w_full()
        .h_full()
        .fill(c.surface)
        .on_key_preview(BoxApp::shortcut)
        .child(rail(app, &c))
        .child(el().w(1.).h_full().fill(c.line))
        .child(
            col()
                .grow(1.)
                .min_w(0.)
                .h_full()
                .child(header(app, &c, cx.titlebar_inset()))
                .child(el().h(1.).w_full().fill(c.line))
                .child(content),
        )
}

fn rail(app: &BoxApp, c: &Neutral) -> El {
    let nav = |key, name, glyph: &'static Icon, page| {
        let mut button = c.button(key, name).size(44., 40.).help(name);
        let color = if app.page == page {
            button = button.fill(c.muted).current(Current::Page);
            c.ink
        } else {
            c.secondary
        };
        button.child(icon(glyph, 18.).color(color))
    };
    col()
        .role("navigation")
        .label("Main")
        .w(RAIL)
        .h_full()
        .items_center()
        .fill(c.body)
        .pb(14.)
        .child(el().w_full().h(HEADER).window_drag())
        .child(el().pt(4.).pb(16.).child(c.mark(36., 10.)))
        .child(
            nav("home", "Home", &icons::HOME, Page::Home)
                .on_press(|s: &mut BoxApp| s.page = Page::Home),
        )
        .child(el().h(6.))
        .child(nav("tools", "Tools", &icons::WRENCH, Page::Base64).on_press(BoxApp::open_base64))
        .child(el().grow(1.))
        .child(
            text(env!("CARGO_PKG_VERSION"))
                .font(SMALL)
                .color(c.secondary),
        )
}

fn header(app: &BoxApp, c: &Neutral, inset: f32) -> El {
    let title = match app.page {
        Page::Home => "Home",
        Page::Base64 => "Base64",
    };
    let bar = row()
        .w_full()
        .h(HEADER - 1.)
        .pl(12. + (inset - RAIL).max(0.))
        .pr(12.)
        .center_y()
        .gap(8.)
        .window_drag()
        .child(text(title).font(TITLE).color(c.ink))
        .child(el().grow(1.));
    if app.page == Page::Home {
        return bar;
    }
    let empty = app.result.text.is_empty();
    let caption = if matches!(app.feedback, Feedback::Copied { .. }) {
        text("Copied").key("copied")
    } else {
        text("Copy result")
    };
    bar.child(
        c.button("clear", "Clear")
            .h(32.)
            .px(12.)
            .gap(6.)
            .child(icon(&icons::X, 16.).color(c.ink))
            .child(text("Clear").font(LABEL).color(c.ink))
            .on_press(|app: &mut BoxApp, tx: &mut Tx| {
                app.reset_session(tx);
                tx.focus("input", false);
            }),
    )
    .child(
        c.button("copy", "Copy result")
            .size(124., 32.)
            .gap(6.)
            .keyboard_focus_only()
            .preserve_focus_on_press(true)
            .fill(if empty { c.accent.alpha(0.5) } else { c.accent })
            .disabled(empty)
            .child(icon(&icons::COPY, 16.).color(c.on_accent))
            .child(caption.font(LABEL).color(c.on_accent))
            .on_press(BoxApp::copy),
    )
}

fn home(app: &BoxApp, c: &Neutral) -> El {
    let mut tool = c
        .button("base64", "Base64")
        .w_full()
        .radius(12.)
        .px(12.)
        .py(10.)
        .border(1., c.line)
        .gap(12.)
        .on_press(BoxApp::open_base64)
        .child(
            el().size(32., 32.)
                .center()
                .fill(c.muted)
                .radius(10.)
                .child(icon(&icons::BINARY, 16.).color(c.ink)),
        )
        .child(
            col()
                .grow(1.)
                .child(text("Base64").font(TITLE).color(c.ink))
                .child(text("Encode text to Base64").font(SMALL).color(c.secondary)),
        );
    if !app.input.text.is_empty() {
        tool = tool
            .description("Contains input")
            .child(el().size(6., 6.).radius(3.).fill(c.secondary));
    }
    let section = |name| text(name).font(SMALL).color(c.secondary).pt(14.).pb(2.);
    let intro = col()
        .w_full()
        .max_w(520.)
        .px(24.)
        .gap(8.)
        .child(c.mark(40., 12.))
        .child(
            text("Box")
                .font(TextStyle::new(20., 600.).lh(28.))
                .color(c.ink)
                .pt(8.),
        )
        .child(
            text("Everyday tools, one click away.")
                .font(BODY)
                .color(c.secondary),
        )
        .child(section("Tools"))
        .child(tool.child(icon(&icons::ARROW, 16.).color(c.secondary)))
        .child(section("Shortcuts"))
        .child(
            row()
                .gap(16.)
                .child(text("⌘↩").font(LABEL).color(c.ink))
                .child(text("Copy the result").font(BODY).color(c.secondary)),
        );
    col().grow(1.).w_full().center().child(intro)
}

fn editor(app: &BoxApp, c: &Neutral) -> El {
    let input = text_input(&app.input, BODY)
        .key("input")
        .label("Text")
        .on_edit(|s: &mut BoxApp| &mut s.input)
        .return_inserts_newline(true)
        .autocorrect(false)
        .text_substitutions(TextSubstitutions::NONE)
        // Rune keeps deleted words and lines outside the editor, across Clear.
        .on_input_key(|_: &mut BoxApp, event, tx| crate::YANK.matches_tx(event, tx))
        .on_input_paste(BoxApp::paste)
        .on_input_change(BoxApp::edited);
    let result = text_input(&app.result, TextStyle::new(13., 400.).lh(20.).mono())
        .key("result")
        .label("Base64")
        .read_only(true)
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
            "Text",
            input,
            app.input.focused,
            c.surface,
            c.border,
            c,
        ))
        .child(field(
            "Base64",
            result,
            app.result.focused,
            c.body,
            c.line,
            c,
        ));
    let message = match app.feedback {
        Feedback::CopyFailed => {
            text("Copy failed. Select the result and press ⌘C.").key("copy-error")
        }
        Feedback::OutOfMemory => text("Not enough memory to encode this text."),
        Feedback::WorkerUnavailable => text("Couldn’t start encoding. Try again."),
        _ => return body,
    };
    body.child(
        message
            .font(BODY)
            .color(c.error)
            .wrap()
            .live_region(LiveRegion::Assertive),
    )
}

fn field(
    label: &'static str,
    input: El,
    focused: bool,
    fill: Color,
    border: Color,
    c: &Neutral,
) -> El {
    let mut viewport = col()
        .w_full()
        .grow(1.)
        .min_h(0.)
        .padding(8.)
        .radius(10.)
        .fill(fill)
        .border(1., if focused { c.accent } else { border })
        .scroll(ScrollSpec::default())
        .child(input.w_full().min_h_frac(1.).wrap_anywhere().color(c.ink));
    if focused {
        viewport = viewport.box_shadow(Shadow {
            spread: 2.,
            color: c.muted,
            inset: true,
            ..Shadow::default()
        });
    }
    col()
        .w_full()
        .grow(1.)
        .min_h(0.)
        .gap(6.)
        .child(text(label).font(LABEL).color(c.ink))
        .child(viewport)
}
