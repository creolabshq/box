mod thread;

use super::{button, icons, segment, segments, theme::TITLE};
use crate::{
    BoxApp,
    activity::{Activity, Connection, Screen, Server, View, entry_key},
};
use box_core::activity::{Card, Column, Inactive, Lane, MainThread, State, Status, list};
use rune::{
    Cx, El, FocusGroupAxis, Key, KeyEvent, LiveRegion, LocalTime, Mods, ScrollSpec, Tx, col, el,
    icon, row, text,
};
use rune_kit::{Kit, Placement, Popover, TextInput};

pub fn switch(view: View, k: &Kit) -> El {
    segments(k, "View")
        .a11y_value(view.label())
        .on_key_preview(|_: &mut BoxApp, event: &KeyEvent, tx: &mut Tx| {
            if event.mods == Mods::NONE && matches!(event.key, Key::Down | Key::Enter) {
                tx.focus_next_in("main-threads", true);
                return true;
            }
            false
        })
        .children([View::Kanban, View::List].map(|choice| {
            segment(k, choice.key(), choice.label(), choice == view)
                .on_press(move |app: &mut BoxApp, tx: &mut Tx| app.activity.set_view(choice, tx))
        }))
}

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
                    "Box covers all projects on this Mac and its linked machines. Box saves each machine’s last complete check on this Mac, including thread titles that can contain prompt text."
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
            .child(alert(k, "Unlock Keychain and make sure Box can update its files in Application Support. Retry before quitting or saved access and activity may return.").key("cleanup-warning"))
            .child(action(k, "retry", "Retry", true).on_press(BoxApp::retry_connection)),
        Screen::Locked => body
            .child(heading("Keychain access needed"))
            .child(paragraph(
                "Box needs Keychain access to check your T3 Code connection. When you retry, macOS may ask for permission.",
            ))
            .child(action(k, "retry", "Retry", true).on_press(BoxApp::retry_connection)),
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
    if let Screen::Connected(connection) = &activity.screen
        && let Some(warning) = connection.storage_warning
    {
        notices.push(alert(k, warning).key("storage-warning"));
    }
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

pub fn inactive_settings(activity: &Activity, k: &Kit, overlays: &mut Vec<El>) -> El {
    const LABEL: &str = "Inactive main threads";
    let setting = &activity.inactive;
    let trigger = button(k, "inactive", LABEL)
        .size(32., 32.)
        .help(LABEL)
        .child(icon(&icons::SETTINGS, 16.).color(k.c.text_base))
        .on_press(BoxApp::edit_inactive)
        .on_unmount(BoxApp::close_inactive);
    let popover = Popover::new("inactive-settings").trigger(trigger);
    let Some(choice) = setting.editing else {
        return popover.build_trigger(k);
    };
    let show_for = match setting.filter {
        Inactive::ShowFor(_) => setting.filter,
        _ => Inactive::default(),
    };
    let option = |key, name, value| {
        segment(k, key, name, value == choice).grow(1.).on_press(
            move |app: &mut BoxApp, _: &mut Tx| {
                app.activity.inactive.editing = Some(value);
                app.activity.inactive.invalid = false;
            },
        )
    };
    let choices = segments(k, LABEL)
        .w_full()
        .child(option("hide", "Hide", Inactive::Hide))
        .child(option("show-for", "Show for", show_for))
        .child(option("always", "Always show", Inactive::AlwaysShow));
    let error = "Enter a whole number of days starting at 1.";
    let mut controls = row().w_full().center_y().gap(8.);
    if choice == show_for {
        let input = TextInput::new(&setting.days)
            .width(Some(96.))
            .text_style(k.ty.body.lh(24.))
            .label("Days")
            .invalid(setting.invalid)
            .description(if setting.invalid { error } else { "" })
            .on_edit(|app: &mut BoxApp| &mut app.activity.inactive.days)
            .on_change(|app: &mut BoxApp, _| app.activity.inactive.invalid = false)
            .on_submit(BoxApp::save_inactive)
            .build(k);
        let unit = if setting.days.text == "1" {
            "day"
        } else {
            "days"
        };
        controls = controls.child(input).child(
            text(unit)
                .font(k.ty.body)
                .color(k.c.text_base)
                .a11y_hidden(),
        );
    }
    let controls = controls
        .child(el().grow(1.))
        .child(action(k, "save-inactive", "Done", true).on_press(BoxApp::save_inactive));
    popover
        .open(true)
        .placement(Placement::BottomEnd)
        .width(340.)
        .surface_fill(k.c.bg_base)
        .title(LABEL)
        .close_on_escape(true)
        .on_close_tx(BoxApp::close_inactive)
        .child(
            col()
                .w_full()
                .gap(16.)
                .child(choices)
                .child(controls)
                .children(setting.invalid.then(|| alert(k, error))),
        )
        .build(k, overlays)
}

fn overview(activity: &Activity, connection: &Connection, k: &Kit, cx: &Cx<BoxApp>) -> El {
    let c = &k.c;
    let now = cx.unix_ms();
    let machines = connection.machines().map(|machine| {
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
                text(&machine.name)
                    .font(k.ty.body_medium)
                    .color(c.text_base)
                    .wrap_anywhere(),
            )
            .child(text(checked).font(k.ty.text_small).color(c.text_muted))
    });
    let mut notices = notices(activity, k);
    if activity.inactive.unsaved {
        notices.push(alert(k, "Box couldn’t save the inactive main thread setting. Your choice applies until you quit Box."));
    }
    let sources = row()
        .w_full()
        .flex_wrap()
        .px(16.)
        .py(10.)
        .gap(12.)
        .center_y()
        .children(machines)
        .children(connection.links_unavailable.then(|| {
            text("Linked machines unavailable")
                .font(k.ty.text_small)
                .color(c.text_muted)
        }))
        .child(el().grow(1.))
        .child(action(k, "manage", "Manage connection", false).on_press(BoxApp::manage_connection));
    let columns = connection.columns(activity.view, now, activity.inactive.filter);
    let empty = (columns.iter().all(|column| column.cards.is_empty())
        && !connection.links_unavailable
        && connection
            .machines()
            .all(|machine| matches!(machine.state(now), State::Checked(_) | State::LinkExpired)))
    .then(|| {
        text("No matching activity")
            .font(k.ty.body)
            .color(c.text_muted)
    });
    let content = col()
        .w_full()
        .children(empty.map(|notice| notice.px(16.).pt(12.)))
        .children((!columns.is_empty()).then(|| {
            let entries = match activity.view {
                View::Kanban => kanban(&columns, connection, k, cx),
                View::List => entries(
                    col().gap(2.),
                    &list(&columns),
                    connection,
                    k,
                    View::List,
                    now,
                ),
            };
            entries
                .key("main-threads")
                .w_full()
                .padding(14.)
                .role("group")
                .label("Main threads")
                .focus_group()
                .focus_group_axis(FocusGroupAxis::Vertical)
                .focus_group_wrap(false)
                .focus_group_active(connection.remembered.as_deref().unwrap_or_default())
                .on_key(|app: &mut BoxApp, event: &KeyEvent, tx: &mut Tx| {
                    if event.mods == Mods::NONE && event.key == Key::Escape {
                        if !app.dismiss_rejection(tx) {
                            tx.focus(app.activity.view.key(), true);
                        }
                        return true;
                    }
                    false
                })
        }));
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
        .child(sources)
        .children(activity.view_unsaved.then(|| {
            alert(
                k,
                "Box couldn’t save the view. Your choice applies until you quit Box.",
            )
            .px(16.)
        }));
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

fn kanban(columns: &[Column], connection: &Connection, k: &Kit, cx: &Cx<BoxApp>) -> El {
    let lanes: Vec<_> = columns
        .iter()
        .filter(|column| !column.cards.is_empty())
        .map(|column| {
            let top = cx.layout_with(column.lane.label(), |rect| rect[1]);
            let keys: Vec<_> = column
                .cards
                .iter()
                .map(|card| entry_key(card.thread))
                .collect();
            (top, keys)
        })
        .collect();
    el().auto_fit_columns(238.)
        .gap(10.)
        .children(
            columns
                .iter()
                .map(|column| lane(column, connection, k, cx.unix_ms())),
        )
        .on_key_preview(move |_: &mut BoxApp, event: &KeyEvent, tx: &mut Tx| {
            let step = match (&event.key, event.mods) {
                (Key::Left, Mods::NONE) => -1,
                (Key::Right, Mods::NONE) => 1,
                _ => return false,
            };
            for (index, (top, keys)) in lanes.iter().enumerate() {
                if let Some(place) = keys
                    .iter()
                    .position(|key| Some(key.as_str()) == tx.focused())
                    && let Some(adjacent) = index.checked_add_signed(step)
                    && let Some((other_top, cards)) = lanes.get(adjacent)
                    && top == other_top
                {
                    tx.focus(&cards[place.min(cards.len() - 1)], true);
                    break;
                }
            }
            true
        })
}

fn lane(column: &Column, connection: &Connection, k: &Kit, now: i64) -> El {
    let c = &k.c;
    let status = column.lane.label();
    let current = column.current;
    let symbol = match column.lane {
        Lane::Status(Status::InProgress) => Some((&icons::PENDING, c.info.fg)),
        Lane::Snoozed => Some((&icons::CLOCK, c.warning.fg)),
        Lane::Settled => Some((&icons::DONE, c.success.fg)),
        _ => None,
    };
    let heading = row()
        .w_full()
        .pt(12.)
        .pb(6.)
        .px(3.)
        .gap(6.)
        .center_y()
        .children(symbol.map(|(glyph, color)| icon(glyph, 15.).color(color)))
        .child(text(status).font(TITLE).color(c.text_base))
        .child(el().grow(1.))
        .child(
            text(current.to_string())
                .font(k.ty.small_medium)
                .color(c.text_muted),
        )
        .a11y_hidden();
    let lane = col()
        .key(status)
        .role("group")
        .label(format!("{status}, {current} current"))
        .w_full()
        .px(8.)
        .pb(8.)
        .gap(2.)
        .radius(k.radius.lg)
        .fill(c.bg_button_neutral)
        .child(heading);
    entries(lane, &column.cards, connection, k, View::Kanban, now)
}

fn entries(
    mut group: El,
    cards: &[Card],
    connection: &Connection,
    k: &Kit,
    view: View,
    now: i64,
) -> El {
    let mut divided = false;
    for rows in cards.chunk_by(|a, b| a.group_key().is_some() && a.group_key() == b.group_key()) {
        if rows[0].last_known.is_some() && !divided {
            divided = true;
            group = group.child(
                text("Last known")
                    .key(format!("last-known-{}", entry_key(rows[0].thread)))
                    .px(3.)
                    .pt(6.)
                    .font(k.ty.small_medium)
                    .color(k.c.text_muted),
            );
        }
        if let Some(section) = &rows[0].thread.group {
            group = group.child(thread::heading(&section.name, rows, k));
        }
        for (index, card) in rows.iter().enumerate() {
            let last = index + 1 == rows.len();
            group = group.child(thread::entry(card, connection, k, view, now, last));
            let thread = card.thread;
            if connection
                .rejected
                .as_ref()
                .is_some_and(|(machine, id)| *machine == thread.machine && *id == thread.id)
            {
                group = group.child(
                    text(rejection(card.machine_name, thread))
                        .key(format!("rejected-{}", entry_key(thread)))
                        .w_full()
                        .wrap()
                        .px(3.)
                        .font(k.ty.small)
                        .color(k.c.danger.fg),
                );
            }
        }
    }
    group
}

pub fn rejection(machine: &str, thread: &MainThread) -> String {
    format!(
        "macOS couldn’t open this main thread. Select it again to retry, or find it in T3 Code under {machine} → {} → {}.",
        project(thread),
        thread.title
    )
}

fn project(thread: &MainThread) -> &str {
    thread
        .project
        .as_ref()
        .map_or("Unknown project", |p| &p.title)
}

fn when(at: i64) -> String {
    let t = LocalTime::at(at);
    format!(
        "{}-{:02}-{:02} {:02}:{:02}",
        t.year, t.month, t.day, t.hour, t.minute
    )
}
