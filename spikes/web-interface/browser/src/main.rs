//! What the two pages that are programs in the browser are served by.
//!
//! At `/`, the Leptos application (`wasm/app`): this sends it no HTML
//! but an empty page to start in, and then the screen's values as JSON
//! over a WebSocket at each change; the application makes the page from
//! them, in the browser, and sends what is picked back as the other
//! programs' pages do.
//!
//! At `/slint`, the settings window's own Slint (`wasm/pane`), fed the
//! same JSON, and its icons: a browser has no icon themes to look in,
//! so this looks in the desktop's as the window does and sends the file.

use axum::Router;
use axum::extract::ws::{Message, WebSocket, WebSocketUpgrade};
use axum::extract::{Path, State};
use axum::middleware;
use axum::response::{Html, Response};
use axum::routing::get;
use futures_util::{SinkExt, StreamExt};
use maud::{DOCTYPE, html};
use web_spike_common::{ADDRESS, Asked, Hub};

#[tokio::main(flavor = "multi_thread")]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    let app = Router::new()
        .route("/", get(async || shell("web_spike_app", false)))
        .route("/slint", get(async || shell("web_spike_pane", true)))
        .route("/asking", get(async || shell("web_spike_asking", false)))
        .route("/live", get(live))
        .route("/pad/{slug}", get(pad))
        .route("/icon/{form}/{names}", get(web_spike_common::icon))
        .route("/assets/{name}", get(web_spike_common::asset))
        .route("/wasm/{package}/{file}", get(web_spike_common::built))
        .layer(middleware::from_fn(web_spike_common::only_this_origin))
        .with_state(Hub::connect()?);
    let listener = tokio::net::TcpListener::bind(ADDRESS).await?;
    axum::serve(listener, app).await?;
    Ok(())
}

/// The page a program in the browser starts in: nothing but what loads
/// it, and for Slint the canvas it paints on.
fn shell(program: &str, on_canvas: bool) -> Html<String> {
    Html(
        html! {
            (DOCTYPE)
            html lang="en" {
                meta charset="utf-8";
                meta name="viewport" content="width=device-width, initial-scale=1";
                title { "CtrlAssist" }
                link rel="stylesheet" href="/assets/style.css";
                @if on_canvas {
                    body.canvas { canvas #canvas {} }
                } @else {
                    body {}
                }
                script type="module" src={ "/assets/load.js?" (program) } {}
            }
        }
        .into_string(),
    )
}

/// The application's channel: the screen's values each time they
/// change, and what its picks ask.
async fn live(State(hub): State<Hub>, upgrade: WebSocketUpgrade) -> Response {
    upgrade.on_upgrade(move |socket| channel(socket, hub))
}

async fn channel(socket: WebSocket, hub: Hub) {
    let (mut to_browser, mut from_browser) = socket.split();
    let mut changes = hub.changes();
    changes.mark_changed();
    loop {
        tokio::select! {
            changed = changes.changed() => {
                if changed.is_err() {
                    return;
                }
                let Ok(screen) = serde_json::to_string(&hub.screen()) else { return };
                if to_browser.send(Message::Text(screen.into())).await.is_err() {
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
