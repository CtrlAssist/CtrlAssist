//! The page made by askama, kept by our own script and Idiomorph: the
//! program in `own-maud` again, with its page written as the two files
//! in `templates/` in place of the macro. Everything else is the same.
//!
//! The service sends the whole of a page's `<main>` over a WebSocket at
//! each change; the script has Idiomorph change only what differs, and
//! sends what is picked back over the same socket. A pad's card is a
//! WebSocket of its own.

use askama::Template;
use axum::Router;
use axum::extract::ws::{Message, WebSocket, WebSocketUpgrade};
use axum::extract::{Path, State};
use axum::middleware;
use axum::response::{Html, Response};
use axum::routing::get;
use futures_util::{SinkExt, StreamExt};
use web_spike_common::{ADDRESS, Asked, Hub, Page, Screen};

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

/// A whole page, as a browser first asks for it: `templates/page.html`.
#[derive(Template)]
#[template(path = "page.html")]
struct Whole<'a> {
    screen: &'a Screen,
    on_profiles: bool,
}

/// What is inside a page's `<main>`, and what is sent at each change:
/// `templates/body.html`, which the whole page includes.
#[derive(Template)]
#[template(path = "body.html")]
struct Body<'a> {
    screen: &'a Screen,
    on_profiles: bool,
}

fn whole(hub: &Hub, page: Page) -> Html<String> {
    let whole = Whole {
        screen: &hub.screen(),
        on_profiles: page == Page::Profiles,
    };
    // A template fails to render only if writing to the string does.
    Html(whole.render().unwrap_or_default())
}

fn body(screen: &Screen, page: Page) -> String {
    let body = Body {
        screen,
        on_profiles: page == Page::Profiles,
    };
    body.render().unwrap_or_default()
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
                let body = body(&hub.screen(), page);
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
