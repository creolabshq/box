use super::{button, theme::TITLE};
use crate::{
    BoxApp,
    activity::{Activity, Screen, Server},
};
use rune::{El, LiveRegion, ScrollSpec, Tx, col, text};
use rune_kit::Kit;

pub fn page(activity: &Activity, k: &Kit) -> El {
    let c = &k.c;
    let heading = |title: &str| text(title).font(TITLE).color(c.text_base);
    let paragraph = |body: &str| {
        text(body)
            .w_full()
            .wrap()
            .font(k.ty.body)
            .color(c.text_base)
    };
    let action = |key, label: &'static str, primary| {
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
    };
    let address = |server: &Server| {
        text(server.address())
            .w_full()
            .wrap_anywhere()
            .font(k.ty.mono)
            .color(c.text_base)
    };
    let alert = |message: &str| {
        paragraph(message)
            .color(c.danger.fg)
            .live_region(LiveRegion::Assertive)
    };
    let body = col()
        .w_full()
        .max_w(560.)
        .self_center()
        .px(24.)
        .py(28.)
        .gap(14.)
        .items_start()
        .children(activity.unconfirmed.then(|| {
            alert(&format!(
                "An earlier approval may still be valid. On the T3 Code server you approved, revoke the matching {} entry under Settings → Sharing & access.",
                activity.name()
            )).key("revocation-warning")
        }))
        .children(activity.unconfirmed.then(|| {
            action("dismiss-revocation", "Dismiss warning", false).on_press(BoxApp::dismiss_revocation)
        }))
        .children(activity.warning_error.map(alert))
        .children(activity.warning_error.map(|_| {
            action("retry-warning", "Retry saving settings", false).on_press(BoxApp::retry_warning)
        }));
    let body = match &activity.screen {
        Screen::Picker => body.child(heading("Choose a connection")).child(
            action("t3", "T3 Code", false).on_press(|app: &mut BoxApp, tx: &mut Tx| {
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
            let paste = action("paste-mcp", "Paste MCP URL", false)
                .on_press(|_: &mut BoxApp, tx: &mut Tx| Activity::paste(tx));
            let body = body
                .child(heading(title))
                .child(paragraph(
                    "Copy this Mac’s MCP URL from T3 Code → Settings → Sharing & access.",
                ))
                .child(paste)
                .children(activity.error.map(alert))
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
                    action("continue", "Continue in T3 Code", true).on_press(BoxApp::authorize)
                }))
        }
        Screen::Waiting(_) => body
            .child(heading("Waiting for T3 Code"))
            .child(paragraph(
                "Choose a permission level and approve access in your browser.",
            ))
            .child(action("cancel", "Cancel", false).on_press(BoxApp::cancel_approval)),
        Screen::Busy => body.child(paragraph("Checking access…")),
        Screen::CleanupFailed => body
            .child(heading("Couldn’t finish removing access"))
            .child(alert("Unlock Keychain and make sure Box can save settings. Retry before quitting or the saved connection may return.").key("cleanup-warning"))
            .child(action("retry", "Retry", true).on_press(BoxApp::restore_connection)),
        Screen::Locked => body
            .child(heading("Keychain unavailable"))
            .child(paragraph(
                "Unlock or set up your local Keychain, then try again.",
            ))
            .child(action("retry", "Retry", true).on_press(BoxApp::restore_connection)),
        Screen::Connected(connection) => {
            let grant = &connection.grant;
            let title = if connection.manage {
                "Manage connection"
            } else {
                "Connected to T3 Code"
            };
            let body =
                body.child(heading(title))
                    .children(connection.offline.then(|| {
                        paragraph("Can’t reach T3 Code. Box will try again.").key("offline")
                    }))
                    .child(address(&grant.server))
                    .child(paragraph(&grant.expiry()));
            if connection.manage {
                body.child(action("disconnect", "Disconnect", false).on_press(BoxApp::disconnect))
                    .child(action("done", "Done", true).on_press(BoxApp::manage_connection))
            } else {
                body.child(
                    action("manage", "Manage connection", false)
                        .on_press(BoxApp::manage_connection),
                )
            }
        }
    };
    col()
        .key("activity-page")
        .grow(1.)
        .min_h(0.)
        .w_full()
        .scroll(ScrollSpec::default())
        .child(body)
}
