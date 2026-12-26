//! The page made by maud, kept by htmx 4 and its WebSocket extension.
//!
//! The service sends the whole of a page's `<main>` over a WebSocket at
//! each change, as the program with our own script does; htmx morphs it
//! in, and sends what is picked back over the same socket, by what the
//! attributes on `<main>`, the buttons, the forms and the lists say. The
//! only script of ours is the few lines at the foot of the page, for
//! the line that says the service is gone, and the pad's card, which is
//! a WebSocket of its own that htmx has no part in.

use axum::Router;
use axum::extract::ws::{Message, WebSocket, WebSocketUpgrade};
use axum::extract::{Path, State};
use axum::middleware;
use axum::response::{Html, Response};
use axum::routing::get;
use futures_util::{SinkExt, StreamExt};
use maud::{DOCTYPE, Html as Markup, html};
use serde_json::json;
use web_spike_common::{ADDRESS, Asked, Hub, Page, ProfileRow, Screen};

#[tokio::main(flavor = "multi_thread")]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    let app = Router::new()
        .route(
            "/",
            get(async |State(hub): State<Hub>| whole(&hub, Page::Profiles)),
        )
        .route(
            "/pads",
            get(async |State(hub): State<Hub>| whole(&hub, Page::Pads)),
        )
        .route("/live/{page}", get(live))
        .route("/pad/{slug}", get(pad))
        .route("/assets/{name}", get(web_spike_common::asset))
        .layer(middleware::from_fn(web_spike_common::only_this_origin))
        .with_state(Hub::connect()?);
    let listener = tokio::net::TcpListener::bind(ADDRESS).await?;
    axum::serve(listener, app).await?;
    Ok(())
}

/// A whole page, as a browser first asks for it.
fn whole(hub: &Hub, page: Page) -> Html<String> {
    let name = match page {
        Page::Profiles => "profiles",
        Page::Pads => "pads",
    };
    Html(
        html! {
            (DOCTYPE)
            html lang="en" {
                meta charset="utf-8";
                meta name="viewport" content="width=device-width, initial-scale=1";
                title { "CtrlAssist" }
                link rel="stylesheet" href="/assets/style.css";
                h1 { "CtrlAssist " small { "maud, htmx 4" } }
                nav {
                    a href="/" aria-current=[(page == Page::Profiles).then_some("page")] { "Profiles" }
                    a href="/pads" aria-current=[(page == Page::Pads).then_some("page")] { "Pads" }
                }
                p #gone hidden { "The connection to CtrlAssist was lost. Trying again…" }
                main #page hx-ws:connect={ "/live/" (name) } hx-swap="innerMorph" { (body(&hub.screen(), page)) }
                script src="/assets/htmx.min.js" {}
                script src="/assets/hx-ws.min.js" {}
                script src="/assets/pad.js" {}
                script src="/assets/beside-htmx.js" {}
            }
        }
        .into_string(),
    )
}

/// What is inside a page's `<main>`, and what is sent at each change.
fn body(screen: &Screen, page: Page) -> Markup {
    html! {
        p.daemon { "Daemon: " (screen.health) }
        @if let Some(said) = &screen.said {
            p.said role="status" { (said) }
        }
        @match page {
            Page::Profiles => ul { @for profile in &screen.profiles { (row(profile)) } },
            Page::Pads => ul {
                @for pad in &screen.pads {
                    li #{ "pad-" (pad.slug) } {
                        h2 { (pad.label) }
                        @if let Some(setup) = &pad.setup {
                            p { "In " (setup) }
                            canvas.pad #{ "card-" (pad.slug) } data-pad=(pad.slug) width="320" height="170" {}
                        }
                    }
                }
            },
        }
    }
}

/// One profile: its name to change, its status, its line, what is
/// amiss, a pad to choose for each of its parts, and Start or Stop.
fn row(profile: &ProfileRow) -> Markup {
    let ask = if profile.running { "stop" } else { "start" };
    // What each sends besides its own field: made as JSON, and escaped
    // into the attribute as any value is.
    let vals = |ask: &str| json!({ "ask": ask, "name": profile.name }).to_string();
    html! {
        li #{ "profile-" (profile.slug) } {
            form hx-ws:send hx-vals=(vals("rename")) {
                input #{ "name-" (profile.slug) } name="to" value=(profile.name) aria-label="Name";
                button #{ "rename-" (profile.slug) } { "Rename" }
            }
            button.act #{ "act-" (profile.slug) } hx-ws:send hx-vals=(vals(ask))
                disabled[!profile.can] {
                @if profile.running { "Stop" } @else { "Start" }
            }
            span class={ "status " (profile.tone) } { (profile.status) }
            p { (profile.line) }
            @for amiss in &profile.amiss { p.amiss { (amiss) } }
            @for part in &profile.parts {
                label {
                    (part.label)
                    select #{ "part-" (profile.slug) "-" (part.key) } name="value" hx-ws:send
                        hx-vals=(json!({ "ask": "pick", "name": profile.name, "key": part.key }).to_string()) {
                        @for choice in &part.choices {
                            option value=(choice.value) selected[choice.chosen] { (choice.label) }
                        }
                    }
                }
            }
        }
    }
}

/// A browser's live channel for one page: its `<main>` each time it
/// changes, and what the browser's picks ask.
async fn live(
    State(hub): State<Hub>,
    Path(page): Path<Page>,
    upgrade: WebSocketUpgrade,
) -> Response {
    upgrade.on_upgrade(move |socket| channel(socket, hub, page))
}

async fn channel(socket: WebSocket, hub: Hub, page: Page) {
    let (mut to_browser, mut from_browser) = socket.split();
    let mut changes = hub.changes();
    changes.mark_changed();
    loop {
        tokio::select! {
            changed = changes.changed() => {
                if changed.is_err() {
                    return;
                }
                let body = body(&hub.screen(), page).into_string();
                if to_browser.send(Message::Text(body.into())).await.is_err() {
                    return;
                }
            }
            message = from_browser.next() => {
                let Some(Ok(message)) = message else { return };
                let Message::Text(text) = message else { continue };
                if let Ok(asked) = serde_json::from_str::<Asked>(&text) {
                    hub.ask(asked);
                }
            }
        }
    }
}

/// A pad's state, for its card, for as long as the browser listens.
async fn pad(
    State(hub): State<Hub>,
    Path(slug): Path<String>,
    upgrade: WebSocketUpgrade,
) -> Response {
    upgrade.on_upgrade(move |mut socket| async move {
        let Some(pad) = hub.pad_of(&slug) else { return };
        let mut mirror = hub.mirror(&pad);
        loop {
            tokio::select! {
                () = mirror.wait_changed() => {
                    let Some(state) = mirror.latest() else { continue };
                    let Ok(state) = serde_json::to_string(&state) else { continue };
                    if socket.send(Message::Text(state.into())).await.is_err() {
                        return;
                    }
                }
                // The browser sends nothing; this ends when it goes.
                message = socket.recv() => if !matches!(message, Some(Ok(_))) { return },
            }
        }
    })
}
