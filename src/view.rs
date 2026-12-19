mod icons;

use crate::conversion::{Direction, Error};
use crate::{BoxApp, Feedback, Page};
use rune::edit::TextSubstitutions;
use rune::{
    Color, Current, Cx, El, FocusGroupAxis, Icon, LiveRegion, ScrollSpec, Shadow, TextStyle, Tx,
    col, el, icon, row, text, text_input,
};

const RAIL: f32 = 76.;
pub const HEADER: f32 = 52.;
/// Below this window width, header actions show only their icons.
const COMPACT: f32 = 640.;
const BODY: TextStyle = TextStyle::new(14., 400.).lh(20.);
const CODE: TextStyle = TextStyle::new(13., 400.).lh(20.).mono();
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
    neutral: Color,
    segment: Color,
    line: Color,
    border: Color,
    error: Color,
}

impl Neutral {
    fn new(dark: bool) -> Self {
        let color = |light, night| Color::srgb(if dark { night } else { light });
        let ink = color(0x000000, 0xffffff);
        let surface = color(0xffffff, 0x262626);
        Self {
            body: color(0xf1f1f1, 0x1b1b1b),
            surface,
            ink,
            secondary: color(0x474747, 0x9e9e9e),
            accent: color(0x1b1b1b, 0xf1f1f1),
            on_accent: color(0xffffff, 0x111111),
            muted: ink.alpha(if dark { 0.047 } else { 0.055 }),
            neutral: ink.alpha(if dark { 0.102 } else { 0.059 }),
            segment: if dark { ink.alpha(0.16) } else { surface },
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
    let c = Neutral::new(cx.system_dark());
    let compact = cx.window_width() < COMPACT;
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
                .child(header(app, &c, cx.titlebar_inset(), compact))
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
        .child(nav("home", "Home", &icons::HOME, Page::Home).on_press(BoxApp::open_home))
        .child(el().h(6.))
        .child(nav("tools", "Tools", &icons::WRENCH, Page::Base64).on_press(BoxApp::open_base64))
        .child(el().grow(1.))
        .child(
            text(env!("CARGO_PKG_VERSION"))
                .font(SMALL)
                .color(c.secondary),
        )
}

fn header(app: &BoxApp, c: &Neutral, inset: f32, compact: bool) -> El {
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
    let copied = matches!(app.feedback, Feedback::Copied { .. });
    let caption = if copied {
        text("Copied").key("copied")
    } else {
        text("Copy result")
    };
    // Without room for "Copied", a check mark confirms the copy.
    let glyph = if copied && compact {
        &icons::CHECK
    } else {
        &icons::COPY
    };
    let mut clear = c
        .button("clear", "Clear")
        .h(32.)
        .gap(6.)
        .child(icon(&icons::X, 16.).color(c.ink))
        .on_press(|app: &mut BoxApp, tx: &mut Tx| {
            app.reset_session(tx);
            tx.focus("input", false);
        });
    let mut copy = c
        .button("copy", "Copy result")
        .h(32.)
        .gap(6.)
        .keyboard_focus_only()
        .preserve_focus_on_press(true)
        .fill(if empty { c.accent.alpha(0.5) } else { c.accent })
        .disabled(empty)
        .child(icon(glyph, 16.).color(c.on_accent))
        .on_press(BoxApp::copy);
    if compact {
        clear = clear.w(32.).help("Clear");
        copy = copy.w(32.).help("Copy result (⌘↩)");
    } else {
        clear = clear.px(12.).child(text("Clear").font(LABEL).color(c.ink));
        copy = copy.w(124.).child(caption.font(LABEL).color(c.on_accent));
    }
    bar.child(direction(app, c)).child(clear).child(copy)
}

/// The Encode | Decode segments. ← and → move between them, and moving selects.
fn direction(app: &BoxApp, c: &Neutral) -> El {
    let segment = |direction| {
        let (key, name, help) = match direction {
            Direction::Encode => ("encode", "Encode", "Encode (⌘E)"),
            Direction::Decode => ("decode", "Decode", "Decode (⌘D)"),
        };
        let on = app.direction == direction;
        let segment = c
            .button(key, name)
            .role("radio")
            .checked(on)
            .focus_selected(on)
            .keyboard_focus_only()
            .preserve_focus_on_press(true)
            .help(help)
            .h(28.)
            .px(12.)
            .radius(8.)
            .child(
                text(name)
                    .font(LABEL)
                    .color(if on { c.ink } else { c.secondary }),
            )
            .on_press(move |app: &mut BoxApp, tx: &mut Tx| app.set_direction(direction, tx));
        if !on {
            return segment;
        }
        segment.fill(c.segment).box_shadow(Shadow {
            y: 1.,
            blur: 2.,
            color: Color::srgb(0).alpha(0.14),
            ..Shadow::default()
        })
    };
    row()
        .role("radiogroup")
        .label("Direction")
        .focus_group()
        .focus_group_axis(FocusGroupAxis::Horizontal)
        .padding(2.)
        .gap(2.)
        .radius(10.)
        .fill(c.neutral)
        .child(segment(Direction::Encode))
        .child(segment(Direction::Decode))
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
                .child(
                    text("Convert text to Base64 and back")
                        .font(SMALL)
                        .color(c.secondary),
                ),
        );
    // The dot means input remains. It turns red while a decode error shows.
    if !app.input.text.is_empty() {
        let (status, color) = match shown_error(app) {
            Some(_) => ("Contains input with an error", c.error),
            None => ("Contains input", c.secondary),
        };
        tool = tool
            .description_static(status)
            .child(el().size(6., 6.).radius(3.).fill(color));
    }
    let section = |name| text(name).font(SMALL).color(c.secondary).pt(14.).pb(2.);
    let shortcut = |keys, action| {
        row()
            .gap(16.)
            .child(text(keys).font(LABEL).color(c.ink))
            .child(text(action).font(BODY).color(c.secondary))
    };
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
        .child(shortcut("⌘E / ⌘D", "Encode or decode"))
        .child(shortcut("⌘↩", "Copy the result"));
    col().grow(1.).w_full().center().child(intro)
}

fn editor(app: &BoxApp, c: &Neutral) -> El {
    // Labels follow the direction, and only the Base64 field uses the code font.
    let (from, to, input_font, result_font) = match app.direction {
        Direction::Encode => ("Text", "Base64", BODY, CODE),
        Direction::Decode => ("Base64", "Text", CODE, BODY),
    };
    let error = shown_error(app).map(explain);
    let mut input = text_input(&app.input, input_font)
        .key("input")
        .label(from)
        .invalid(error.is_some())
        .on_edit(|s: &mut BoxApp| &mut s.input)
        .return_inserts_newline(true)
        .autocorrect(false)
        .text_substitutions(TextSubstitutions::NONE)
        .on_input_paste(BoxApp::paste)
        .on_input_change(BoxApp::edited);
    if let Some(message) = error {
        // VoiceOver reads the error again whenever the editor regains focus.
        input = input.description_static(message);
    }
    let result = text_input(&app.result, result_font)
        .key("result")
        .label(to)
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
            from,
            input,
            app.input.focused,
            c.surface,
            c.border,
            error,
            c,
        ))
        .child(field(
            to,
            result,
            app.result.focused,
            c.body,
            c.line,
            None,
            c,
        ));
    let message = match app.feedback {
        Feedback::CopyFailed => {
            text("Copy failed. Select the result and press ⌘C.").key("copy-error")
        }
        Feedback::WorkerUnavailable => text("Couldn’t start the conversion. Try again."),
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

/// A labeled field. An error keeps its border through focus and shows below the field.
fn field(
    label: &'static str,
    input: El,
    focused: bool,
    fill: Color,
    border: Color,
    error: Option<&'static str>,
    c: &Neutral,
) -> El {
    let border = match (error, focused) {
        (Some(_), _) => c.error,
        (None, true) => c.accent,
        (None, false) => border,
    };
    let mut viewport = col()
        .w_full()
        .grow(1.)
        .min_h(0.)
        .padding(8.)
        .radius(10.)
        .fill(fill)
        .border(1., border)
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
    let field = col()
        .w_full()
        .grow(1.)
        .min_h(0.)
        .gap(6.)
        .child(text(label).font(LABEL).color(c.ink))
        .child(viewport);
    let Some(message) = error else {
        return field;
    };
    field.child(
        row()
            .key("error")
            .w_full()
            .items_start()
            .gap(6.)
            .child(
                el().h(20.)
                    .center()
                    .a11y_hidden()
                    .child(icon(&icons::ALERT, 14.).color(c.error)),
            )
            .child(
                text(message)
                    .font(SMALL)
                    .color(c.error)
                    .grow(1.)
                    .min_w(0.)
                    .wrap(),
            ),
    )
}
