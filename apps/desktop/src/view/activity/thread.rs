use super::{BoxApp, Connection, Screen, View, button, entry_key, icons, project, when};
use crate::view::theme::FOCUS;
use box_core::activity::{Card, Lane, MainThread, Project, PullState, Status};
use rune::{Color, El, TextStyle, Tx, col, el, icon, row, text};
use rune_kit::Kit;

const OPEN: &str = "Open in T3 Code";
const UNAVAILABLE: &str = "Direct link unavailable";

fn age(minutes: Option<i64>) -> String {
    let Some(minutes) = minutes else {
        return "Unknown".to_owned();
    };
    match minutes {
        ..=0 => "now".to_owned(),
        m @ 1..60 => format!("{m}m"),
        m @ 60..1440 => format!("{}h", m / 60),
        m => format!("{}d", m / 1440),
    }
}

fn initials(title: &str) -> String {
    let name = title.rsplit('/').next().unwrap_or(title);
    let mut parts = name
        .split(|c: char| !c.is_alphanumeric())
        .filter(|s| !s.is_empty());
    let first = parts.next().unwrap_or("?");
    let mut chars = first.chars();
    let initial = chars.next();
    let second = parts
        .next()
        .and_then(|part| part.chars().next())
        .or_else(|| chars.next_back());
    initial
        .into_iter()
        .chain(second)
        .flat_map(char::to_uppercase)
        .take(2)
        .collect()
}

fn badge(project: Option<&Project>, k: &Kit) -> El {
    let Some(p) = project.filter(|p| p.title != "No project") else {
        return icon(&icons::FOLDER, 16.).color(k.c.text_muted);
    };
    let palette = [
        (0xa32246, 0xff8aa6),
        (0x92400e, 0xfdb975),
        (0x066746, 0x74e5b7),
        (0x026880, 0x64d8f0),
        (0x2257a5, 0x85baff),
        (0x6d38a2, 0xc8a5ff),
    ];
    let index = match p.color.as_deref() {
        Some("gray") => return mark(p, k.c.text_muted),
        Some("red" | "rose" | "pink") => 0,
        Some("orange" | "amber" | "yellow") => 1,
        Some("lime" | "green" | "emerald") => 2,
        Some("teal" | "cyan" | "sky") => 3,
        Some("blue" | "indigo") => 4,
        Some("violet" | "purple" | "fuchsia") => 5,
        _ => p
            .title
            .bytes()
            .fold(0, |h, b| (h * 31 + b as usize) % palette.len()),
    };
    let (light, dark) = palette[index];
    mark(p, Color::srgb(if k.dark { dark } else { light }))
}

fn mark(p: &Project, ink: Color) -> El {
    let mark = p.mark.clone().unwrap_or_else(|| initials(&p.title));
    el().size(18., 18.)
        .radius(4.)
        .center()
        .fill(ink.alpha(0.10))
        .child(
            text(mark)
                .truncate()
                .font(TextStyle::new(9., 600.).lh(12.))
                .color(ink),
        )
}

pub(super) fn heading(name: &str, cards: &[Card], k: &Kit) -> El {
    let prs: usize = cards
        .iter()
        .map(|card| card.thread.pull_requests.len())
        .sum();
    let muted = k.c.text_muted;
    row()
        .key(format!("group-{}", entry_key(cards[0].thread)))
        .role("heading")
        .label(format!(
            "{name}. Threads: {}. Pull requests: {prs}",
            cards.len()
        ))
        .w_full()
        .center_y()
        .gap(8.)
        .px(6.)
        .pt(4.)
        .pb(2.)
        .child(icon(&icons::THREADS, 14.).color(muted))
        .child(
            text(name)
                .truncate()
                .grow(1.)
                .font(k.ty.text_small_medium)
                .color(k.c.text_base)
                .a11y_hidden()
                .help(name),
        )
        .children((prs > 0).then(|| {
            row()
                .center_y()
                .a11y_hidden()
                .gap(2.)
                .child(icon(&icons::PULL_REQUEST, 12.).color(muted))
                .child(text(prs.to_string()).font(k.ty.small).color(muted))
        }))
        .child(
            text(cards.len().to_string())
                .font(k.ty.small)
                .color(muted)
                .a11y_hidden(),
        )
}

fn status(thread: &MainThread, view: View, k: &Kit, now: i64, selected: bool) -> El {
    let c = &k.c;
    let compact = thread.group.is_some();
    let minutes = thread.updated.map(|at| now.saturating_sub(at) / 60_000);
    let time = || text(age(minutes)).font(k.ty.small).color(c.text_faint);
    let show_done =
        thread.status == Status::Completed && (selected || minutes.is_some_and(|m| m <= 0));
    if view == View::Kanban
        || thread.status == Status::Idle
        || (thread.status == Status::Completed && !show_done)
    {
        return if compact { el() } else { time() };
    }
    let (glyph, color) = match thread.status {
        Status::AwaitingResponse => (Some(&icons::REPLY), c.warning.fg),
        Status::InProgress => (Some(&icons::PENDING), c.info.fg),
        Status::Waiting => (Some(&icons::CLOCK), c.warning.fg),
        Status::Failed => (Some(&icons::ALERT), c.danger.fg),
        Status::Completed => (Some(&icons::DONE), c.success.fg),
        Status::Cancelled | Status::Interrupted | Status::RolledBack => {
            (Some(&icons::X), c.text_muted)
        }
        Status::Idle | Status::Unknown => (None, c.text_muted),
    };
    let label = if show_done {
        "Done"
    } else {
        thread.status.label()
    };
    row()
        .center_y()
        .gap(4.)
        .children(glyph.map(|glyph| icon(glyph, 13.).color(color)))
        .children((!compact).then(|| text(label).font(k.ty.small_medium).color(color)))
        .children((!compact && !show_done).then(time))
}

fn details(card: &Card, k: &Kit, name: &mut Vec<String>) -> El {
    let c = &k.c;
    let thread = card.thread;
    let small = k.ty.small;
    let device = if card.local {
        &icons::LAPTOP
    } else {
        &icons::SERVER
    };
    let mut line = row()
        .w_full()
        .center_y()
        .gap(6.)
        .child(icon(device, 14.).color(c.icon_muted))
        .child(
            text(card.machine_name)
                .truncate()
                .grow(1.)
                .font(small)
                .color(c.text_faint),
        );
    let metric = |glyph, value: String, color| {
        row()
            .center_y()
            .gap(2.)
            .child(icon(glyph, 13.).color(color))
            .child(text(value).font(small).color(color))
    };
    if thread.subagents != 0 {
        name.push(format!("Subagents: {}", thread.subagents));
        line = line.child(metric(
            &icons::BOT,
            thread.subagents.to_string(),
            c.text_muted,
        ));
    }
    let prs = &thread.pull_requests;
    if prs.len() > 2 {
        let color = if prs.iter().all(|pr| pr.state == PullState::Open) {
            c.success.fg
        } else {
            c.text_muted
        };
        line = line.child(metric(
            &icons::PULL_REQUEST,
            format!("+{}", prs.len()),
            color,
        ));
    }
    for pr in prs {
        let (glyph, color, state) = match pr.state {
            PullState::Open => (&icons::PULL_REQUEST, c.success.fg, "open"),
            PullState::Merged => (
                &icons::MERGED,
                Color::srgb(if k.dark { 0xc4afff } else { 0x6f42c1 }),
                "merged",
            ),
            PullState::Closed => (&icons::CLOSED, c.danger.fg, "closed"),
            PullState::Unknown => (&icons::PULL_REQUEST, c.text_muted, "status unknown"),
        };
        name.push(format!("PR {} {state}", pr.number));
        if prs.len() <= 2 {
            line = line.child(metric(glyph, pr.number.to_string(), color));
        }
    }
    if let Some(provider) = thread.provider {
        let (title, mark) = match provider {
            "codex" => ("Codex", icon(&icons::CODEX, 14.).color(c.text_muted)),
            "claudeAgent" => ("Claude", icon(&icons::CLAUDE, 14.).color(c.icon_accent)),
            "gemini" => ("Gemini", text("✦").font(k.ty.body.lh(16.)).color(c.info.fg)),
            _ => ("OpenCode", text("OC").font(small).color(c.text_muted)),
        };
        name.push(title.to_owned());
        line = line.child(mark);
    }
    line
}

pub(super) fn entry(
    card: &Card,
    connection: &Connection,
    k: &Kit,
    view: View,
    now: i64,
    last: bool,
) -> El {
    let c = &k.c;
    let thread = card.thread;
    let project = project(thread);
    let mut name = Vec::new();
    name.extend(card.last_known.map(|at| format!("Last known {}", when(at))));
    name.push(thread.title.clone());
    let wake = thread
        .snoozed_until
        .filter(|&until| card.lane == Lane::Snoozed && until < i64::MAX)
        .map(when);
    match card.lane {
        Lane::Snoozed => name.push(
            wake.as_ref()
                .map_or_else(|| "Snoozed".into(), |at| format!("Snoozed until {at}")),
        ),
        Lane::Settled => name.push("Settled".into()),
        Lane::Status(_) => {}
    }
    name.push(thread.status.label().to_owned());
    name.extend(thread.wait.map(|wait| wait.label().to_owned()));
    name.push(format!("{project}, {}", card.machine_name));
    name.extend(thread.group.as_ref().map(|group| group.name.clone()));
    name.push(format!(
        "Last activity {}",
        thread.updated.map_or("Unknown".to_owned(), when)
    ));
    let details = details(card, k, &mut name);
    name.push(
        if connection.direct_link {
            OPEN
        } else {
            UNAVAILABLE
        }
        .to_owned(),
    );
    let name = name.join(". ");

    let key = entry_key(thread);
    let selected = connection.remembered.as_ref() == Some(&key);
    let title = text(&thread.title)
        .truncate()
        .font(if selected || view == View::Kanban {
            k.ty.body_medium
        } else {
            k.ty.body
        })
        .color(c.text_base);
    let small = |label: &str| text(label).font(k.ty.small).color(c.text_faint);
    let top = row()
        .w_full()
        .center_y()
        .gap(6.)
        .child(badge(thread.project.as_ref(), k));
    let status = status(thread, view, k, now, selected);
    let content = if thread.group.is_some() {
        col().child(top.child(title.grow(1.)).child(status))
    } else {
        col()
            .child(top.child(small(project).truncate().grow(1.)).child(status))
            .child(title.w_full())
    };
    let content = content
        .w_full()
        .min_w(0.)
        .gap(4.)
        .child(details)
        .children(wake.map(|at| small(&format!("Until {at}")).w_full().truncate()))
        .children(thread.wait.map(|wait| small(wait.label()).w_full().wrap()))
        .children((!connection.direct_link).then(|| small(UNAVAILABLE).w_full().wrap()));
    let (machine, id) = (thread.machine.clone(), thread.id.clone());
    let entry = button(k, &key, &name)
        .focus_ring(FOCUS.width, -FOCUS.width, c.border_focus)
        .help(&name)
        .on_press(move |app: &mut BoxApp, tx: &mut Tx| {
            tx.focus(&key, tx.focus_visible());
            app.open_thread(&machine, &id, tx);
        })
        .on_focus_change(|app: &mut BoxApp, focused, tx: &mut Tx| {
            if focused && let Screen::Connected(connection) = &mut app.activity.screen {
                connection.remembered = tx.focused().map(str::to_owned);
            }
        })
        .w_full()
        .min_w(0.)
        .px(10.)
        .py(10.)
        .radius(k.radius.md)
        .border(
            1.,
            if selected {
                c.border_strong
            } else if view == View::Kanban {
                c.border_base
            } else {
                Color::TRANSPARENT
            },
        )
        .fill(if selected {
            c.surface_weak
        } else if card.last_known.is_some() {
            c.surface_base
        } else if view == View::Kanban {
            c.surface_raised
        } else {
            c.bg_base
        })
        .child(content.a11y_hidden());
    if thread.group.is_none() {
        return entry;
    }
    let line = || el().fill(c.border_base).a11y_hidden();
    let gap = if view == View::Kanban { 8. } else { 2. };
    let joint = 20.;
    let stem = line()
        .w(1.)
        .pin(Some(12.), Some(-gap), None, (!last).then_some(0.));
    col()
        .key(format!("branch-{}", entry_key(thread)))
        .w_full()
        .pl(22.)
        .child(if last { stem.h(gap + joint) } else { stem })
        .child(line().pin(Some(12.), Some(joint), None, None).size(8., 1.))
        .child(entry)
}
