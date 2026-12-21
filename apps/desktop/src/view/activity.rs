use super::{button, theme::TITLE};
use crate::{
    BoxApp,
    activity::{Activity, Connection, Screen, Server},
};
use box_core::activity::{Card, Column, MainThread, State, board};
use rune::{
    Cx, El, FocusGroupAxis, Key, KeyEvent, LiveRegion, LocalTime, Mods, ScrollSpec, Tx, col, el,
    row, text,
};
use rune_base64::URL_SAFE_NO_PAD;
use rune_kit::Kit;

const OPEN: &str = "Open in T3 Code";
const UNAVAILABLE: &str = "Direct link unavailable";

pub fn page(activity: &Activity, k: &Kit, cx: &Cx<BoxApp>) -> El {
    let c = &k.c;
    let heading = |title: &str| text(title).font(TITLE).color(c.text_base);
    let paragraph = |body: &str| paragraph(k, body);
    let address = |server: &Server| {
        text(server.address())
            .w_full()
            .wrap_anywhere()
            .font(k.ty.mono)
            .color(c.text_base)
    };
    if let Screen::Connected(connection) = &activity.screen
        && !connection.manage
    {
        return overview(activity, connection, k, cx);
    }
    let body = col()
        .w_full()
        .max_w(560.)
        .self_center()
        .px(24.)
        .py(28.)
        .gap(14.)
        .items_start()
        .children(notices(activity, k));
    let body = match &activity.screen {
        Screen::Picker => body.child(heading("Choose a connection")).child(
            action(k, "t3", "T3 Code", false).on_press(|app: &mut BoxApp, tx: &mut Tx| {
                app.activity.screen = Screen::Form;
                tx.focus("paste-mcp", tx.focus_visible());
            }),
        ),
        Screen::Form => {
            let title = if activity.reconnect {
                "Reconnect"
            } else {
                "Connect to T3 Code"
            };
            let paste = action(k, "paste-mcp", "Paste MCP URL", false)
                .on_press(|_: &mut BoxApp, tx: &mut Tx| Activity::paste(tx));
            let body = body
                .child(heading(title))
                .child(paragraph(
                    "Copy this Mac’s MCP URL from T3 Code → Settings → Sharing & access.",
                ))
                .child(paste)
                .children(activity.error.map(|error| alert(k, error)))
                .children(activity.server.as_ref().map(|server| {
                    col()
                        .w_full()
                        .gap(6.)
                        .child(paragraph("Check that this server belongs to this Mac."))
                        .child(address(server))
                }));
            body.child(paragraph(
                    "Box covers all projects on this Mac and its linked machines. Thread titles can contain prompt text."
                ))
                .child(paragraph(
                    "We recommend Auto. Read only is enough and also permits reading messages. Auto adds actions such as starting and stopping threads. You can choose any level."
                ))
                .child(paragraph(
                    "Box only lists machines, projects and threads. It never requests messages or controls agents."
                ))
                .child(paragraph(
                    "Access lasts up to 30 days. Disconnect in Box or revoke access in T3 Code under Settings → Sharing & access."
                ))
                .children(activity.server.as_ref().map(|_| {
                    action(k, "continue", "Continue in T3 Code", true).on_press(BoxApp::authorize)
                }))
        }
        Screen::Waiting(_) => body
            .child(heading("Waiting for T3 Code"))
            .child(paragraph(
                "Choose a permission level and approve access in your browser.",
            ))
            .child(action(k, "cancel", "Cancel", false).on_press(BoxApp::cancel_approval)),
        Screen::Busy => body.child(paragraph("Checking access…")),
        Screen::CleanupFailed => body
            .child(heading("Couldn’t finish removing access"))
            .child(alert(k, "Unlock Keychain and make sure Box can save settings. Retry before quitting or the saved connection may return.").key("cleanup-warning"))
            .child(action(k, "retry", "Retry", true).on_press(BoxApp::restore_connection)),
        Screen::Locked => body
            .child(heading("Keychain unavailable"))
            .child(paragraph(
                "Unlock or set up your local Keychain, then try again.",
            ))
            .child(action(k, "retry", "Retry", true).on_press(BoxApp::restore_connection)),
        Screen::Connected(connection) => body
            .child(heading("Manage connection"))
            .child(address(&connection.grant.server))
            .child(paragraph(&connection.grant.expiry()))
            .child(action(k, "disconnect", "Disconnect", false).on_press(BoxApp::disconnect))
            .child(action(k, "done", "Done", true).on_press(BoxApp::manage_connection)),
    };
    col()
        .key("activity-page")
        .grow(1.)
        .min_h(0.)
        .w_full()
        .scroll(ScrollSpec::default())
        .child(body)
}

fn paragraph(k: &Kit, body: &str) -> El {
    text(body)
        .w_full()
        .wrap()
        .font(k.ty.body)
        .color(k.c.text_base)
}

fn alert(k: &Kit, message: &str) -> El {
    paragraph(k, message)
        .color(k.c.danger.fg)
        .live_region(LiveRegion::Assertive)
}

fn action(k: &Kit, key: &'static str, label: &'static str, primary: bool) -> El {
    let c = &k.c;
    let (bg, fg) = if primary {
        (c.bg_accent, c.submit_fg)
    } else {
        (c.bg_button_neutral, c.text_base)
    };
    button(k, key, label)
        .px(16.)
        .h(36.)
        .fill(bg)
        .child(text(label).font(k.ty.body_medium).color(fg).a11y_hidden())
}

fn notices(activity: &Activity, k: &Kit) -> Vec<El> {
    let mut notices = Vec::new();
    if activity.unconfirmed {
        notices.push(alert(k, &format!(
            "An earlier approval may still be valid. On the T3 Code server you approved, revoke the matching {} entry under Settings → Sharing & access.",
            activity.name()
        )).key("revocation-warning"));
        notices.push(
            action(k, "dismiss-revocation", "Dismiss warning", false)
                .on_press(BoxApp::dismiss_revocation),
        );
    }
    if let Some(error) = activity.warning_error {
        notices.push(alert(k, error));
        notices.push(
            action(k, "retry-warning", "Retry saving settings", false)
                .on_press(BoxApp::retry_warning),
        );
    }
    notices
}

fn overview(activity: &Activity, connection: &Connection, k: &Kit, cx: &Cx<BoxApp>) -> El {
    let c = &k.c;
    let now = cx.unix_ms();
    let notices = notices(activity, k);
    let sources = row()
        .w_full()
        .flex_wrap()
        .px(16.)
        .py(10.)
        .gap(12.)
        .center_y()
        .children(connection.machines().map(|machine| {
            let checked = match machine.state(now) {
                State::Loading => "Loading".to_owned(),
                State::Incomplete => "Incomplete".to_owned(),
                State::Unavailable => "Unavailable".to_owned(),
                State::LinkExpired => "Link expired".to_owned(),
                State::Checked(at) => format!("Checked {}", when(at)),
                State::LastKnown(at) => format!("Last known {}", when(at)),
            };
            col()
                .gap(2.)
                .child(
                    text(&machine.label)
                        .wrap_anywhere()
                        .font(k.ty.body_medium)
                        .color(c.text_base),
                )
                .child(text(checked).font(k.ty.text_small).color(c.text_muted))
        }))
        .child(el().grow(1.))
        .child(action(k, "manage", "Manage connection", false).on_press(BoxApp::manage_connection));
    let columns = board(connection.machines(), now);
    let content = if columns.is_empty() {
        let empty = connection
            .machines()
            .all(|m| matches!(m.state(now), State::Checked(_) | State::LinkExpired))
            .then(|| {
                text("No matching activity")
                    .font(k.ty.body)
                    .color(c.text_muted)
            });
        col().w_full().padding(16.).children(empty)
    } else {
        el().w_full()
            .auto_fit_columns(184.)
            .gap(10.)
            .padding(14.)
            .role("group")
            .label("Main threads")
            .focus_group()
            .focus_group_axis(FocusGroupAxis::Vertical)
            .focus_group_wrap(false)
            .focus_group_memory(true)
            .on_key(board_key)
            .children(columns.iter().map(|column| lane(column, connection, k)))
    };
    let header = col()
        .w_full()
        .max_h_frac(0.5)
        .scroll(ScrollSpec::default())
        .children((!notices.is_empty()).then(|| {
            col()
                .w_full()
                .px(16.)
                .pt(12.)
                .gap(10.)
                .items_start()
                .children(notices)
        }))
        .child(sources);
    col()
        .key("activity-page")
        .grow(1.)
        .min_h(0.)
        .w_full()
        .child(header)
        .child(el().h(1.).w_full().fill(c.border_muted))
        .child(
            col()
                .grow(1.)
                .min_h(0.)
                .w_full()
                .scroll(ScrollSpec::default())
                .child(content),
        )
}

fn lane(column: &Column, connection: &Connection, k: &Kit) -> El {
    let c = &k.c;
    let status = column.status.label();
    let current = column.current;
    let heading = row()
        .w_full()
        .pt(12.)
        .pb(1.)
        .px(3.)
        .gap(6.)
        .center_y()
        .child(text(status).font(TITLE).color(c.text_base))
        .child(el().grow(1.))
        .child(
            text(current.to_string())
                .font(k.ty.small_medium)
                .color(c.text_muted),
        )
        .a11y_hidden();
    let mut lane = col()
        .role("group")
        .label(format!("{status}, {current} current"))
        .w_full()
        .px(8.)
        .pb(8.)
        .gap(8.)
        .radius(k.radius.lg)
        .fill(c.bg_button_neutral)
        .child(heading);
    let mut divided = false;
    for entry in &column.cards {
        if entry.last_known.is_some() && !divided {
            divided = true;
            lane = lane.child(
                text("Last known")
                    .px(3.)
                    .pt(6.)
                    .font(k.ty.small_medium)
                    .color(c.text_muted),
            );
        }
        lane = lane.child(card(entry, connection.direct_link, k));
        let thread = entry.thread;
        if connection
            .rejected
            .as_ref()
            .is_some_and(|(machine, id)| *machine == thread.machine && *id == thread.id)
        {
            lane = lane.child(
                text(rejection(entry.machine_label, thread))
                    .w_full()
                    .wrap()
                    .px(3.)
                    .font(k.ty.small)
                    .color(c.danger.fg),
            );
        }
    }
    lane
}

pub fn rejection(machine: &str, thread: &MainThread) -> String {
    format!(
        "macOS couldn’t open this main thread. Select it again to retry, or find it in T3 Code under {machine} → {} → {}.",
        project(thread),
        thread.title
    )
}

fn project(thread: &MainThread) -> &str {
    thread.project.as_deref().unwrap_or("Unknown project")
}

fn card(card: &Card, direct_link: bool, k: &Kit) -> El {
    let c = &k.c;
    let thread = card.thread;
    let machine = card.machine_label;
    let project = project(thread);
    let action = if direct_link { OPEN } else { UNAVAILABLE };
    let activity = thread.updated.map_or("Unknown".to_owned(), when);
    let mut name = Vec::new();
    name.extend(card.last_known.map(|at| format!("Last known {}", when(at))));
    name.push(thread.title.clone());
    name.push(thread.status.label().to_owned());
    name.extend(thread.wait.map(|wait| wait.label().to_owned()));
    name.push(format!("{project}, {machine}"));
    name.push(format!("Last activity {activity}"));
    name.push(action.to_owned());
    let small = |value: &str| text(value).font(k.ty.small).color(c.text_muted);
    let content = col()
        .w_full()
        .gap(4.)
        .child(small(project).wrap_anywhere().w_full())
        .child(
            text(&thread.title)
                .w_full()
                .wrap_anywhere()
                .font(k.ty.body_medium)
                .color(c.text_base),
        )
        .children(thread.wait.map(|wait| small(wait.label())))
        .child(
            row()
                .w_full()
                .gap(8.)
                .flex_wrap()
                .child(small(machine).wrap_anywhere())
                .child(el().grow(1.))
                .child(small(&activity)),
        )
        .children((!direct_link).then(|| small(UNAVAILABLE)))
        .a11y_hidden();
    let (machine, id) = (thread.machine.clone(), thread.id.clone());
    let entry = col()
        .key(key(thread))
        .role("button")
        .label(name.join(". "))
        .focusable(true)
        .press_on_return()
        .tab_always(true)
        .no_window_drag()
        .w_full()
        .padding(12.)
        .radius(k.radius.md)
        .border(1., c.border_muted)
        .fill(if card.last_known.is_some() {
            c.page
        } else {
            c.bg_base
        })
        .child(content)
        .on_press(move |app: &mut BoxApp, tx: &mut Tx| app.open_thread(&machine, &id, tx));
    k.focus_ring(
        k.interactive(entry),
        super::theme::FOCUS.width,
        super::theme::FOCUS.offset,
    )
}

fn key(thread: &MainThread) -> String {
    let machine = URL_SAFE_NO_PAD.encode(thread.machine.as_bytes());
    let id = URL_SAFE_NO_PAD.encode(thread.id.as_bytes());
    format!("thread-{machine}.{id}")
}

impl Connection {
    pub fn update_board(&mut self, tx: &mut Tx, previous: i64, change: impl FnOnce(&mut Self)) {
        let Some(focused) = tx.focused().filter(|key| key.starts_with("thread-")) else {
            return change(self);
        };
        let now = tx.unix_ms();
        let order = board(self.machines(), previous)
            .into_iter()
            .flat_map(|column| column.cards)
            .map(|card| key(card.thread))
            .collect::<Vec<_>>();
        change(self);
        let Some(index) = order.iter().position(|key| key == focused) else {
            return;
        };
        let visible = self
            .machines()
            .flat_map(|machine| machine.threads(now))
            .filter(|thread| thread.visible(now))
            .map(key)
            .collect::<std::collections::HashSet<_>>();
        if let Some(target) = order[index..]
            .iter()
            .chain(order[..index].iter().rev())
            .find(|key| visible.contains(*key))
        {
            tx.focus(target, tx.focus_visible());
        }
    }
}

fn when(at: i64) -> String {
    let t = LocalTime::at(at);
    format!(
        "{}-{:02}-{:02} {:02}:{:02}",
        t.year, t.month, t.day, t.hour, t.minute
    )
}

fn board_key(app: &mut BoxApp, event: &KeyEvent, tx: &mut Tx) -> bool {
    let side = match event.key {
        Key::Left => -1,
        Key::Right => 1,
        Key::Escape if event.mods == Mods::NONE => return app.dismiss_rejection(tx),
        _ => return false,
    };
    let (Screen::Connected(connection), Some(focused), Mods::NONE) =
        (&app.activity.screen, tx.focused(), event.mods)
    else {
        return false;
    };
    let columns = board(connection.machines(), tx.unix_ms());
    let Some((index, place)) = columns.iter().enumerate().find_map(|(index, column)| {
        let place = column
            .cards
            .iter()
            .position(|card| key(card.thread) == focused)?;
        Some((index, place))
    }) else {
        return false;
    };
    if let Some(next) = index
        .checked_add_signed(side)
        .and_then(|index| columns.get(index))
    {
        let target = next.cards[place.min(next.cards.len() - 1)].thread;
        tx.focus(key(target), true);
    }
    true
}
