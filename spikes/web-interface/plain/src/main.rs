//! The web interface's one screen, rendered by hand: plain strings of
//! HTML made in the service, sent whole over a WebSocket each time the
//! daemon's state changes, and swapped into the page by a few lines of
//! script. No template library, no wasm.
//!
//! Everything shown and asked is the interface model's
//! (`ctrlassist::interface`): the list's order, each profile's status,
//! its line, what is amiss, the requests, the one asking and what is
//! said of each outcome. This file is the page and the plumbing.

use std::fmt::Write as _;

use axum::Router;
use axum::extract::ws::{Message, WebSocket, WebSocketUpgrade};
use axum::extract::{Request as HttpRequest, State};
use axum::http::{HeaderMap, StatusCode, header};
use axum::middleware::{self, Next};
use axum::response::{Html, IntoResponse, Response};
use axum::routing::get;
use ctrlassist::interface::{self, Asking, Outcome, Request, Status, Tone};
use ctrlassist::{DaemonClient, Snapshot, StateWatcher, StateWatcherConfig};
use futures_util::{SinkExt, StreamExt};
use tokio::sync::{mpsc, watch};

/// Loopback, on a port that can be bookmarked.
const ADDRESS: &str = "127.0.0.1:7878";

/// The only names the page is served under: a request for any other
/// host, or from a page of any other origin, is refused, so that a
/// script on some other site can't drive this one.
const HOSTS: [&str; 2] = ["127.0.0.1:7878", "localhost:7878"];

#[derive(Clone)]
struct Service {
    /// The page's body as it is now.
    page: watch::Receiver<String>,
    /// What a browser asks for.
    asked: mpsc::UnboundedSender<Request>,
}

/// What a click sends.
#[derive(serde::Deserialize)]
struct Click {
    ask: String,
    name: String,
}

#[tokio::main(flavor = "multi_thread")]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    let socket = ctrlassist::default_socket_path()?;
    let daemon = DaemonClient::connect(&socket)?;
    let (page, shown) = watch::channel(String::new());
    let (asked, asking) = mpsc::unbounded_channel();
    tokio::spawn(follow(daemon, page, asking));
    let service = Service { page: shown, asked };
    let app = Router::new()
        .route("/", get(index))
        .route("/live", get(live))
        .layer(middleware::from_fn(only_this_origin))
        .with_state(service);
    let listener = tokio::net::TcpListener::bind(ADDRESS).await?;
    axum::serve(listener, app).await?;
    Ok(())
}

/// Refuses a request not made to this address, or made by a page from
/// another origin.
async fn only_this_origin(request: HttpRequest, next: Next) -> Response {
    if is_this_origin(request.headers()) {
        next.run(request).await
    } else {
        StatusCode::FORBIDDEN.into_response()
    }
}

/// Whether a request's headers say it was made to this address, and by
/// no page of another origin. A browser names the origin of the page
/// that opens a WebSocket, and of a script's request to another site.
fn is_this_origin(headers: &HeaderMap) -> bool {
    let named = |name: header::HeaderName| headers.get(name).and_then(|value| value.to_str().ok());
    let host = named(header::HOST).is_some_and(|host| HOSTS.contains(&host));
    let origin = named(header::ORIGIN).is_none_or(|origin| {
        HOSTS
            .iter()
            .any(|host| origin.strip_prefix("http://") == Some(host))
    });
    host && origin
}

/// Follows the daemon and what the browsers ask: the page is made again
/// at each change, and each request is asked in its turn.
async fn follow(
    daemon: DaemonClient,
    page: watch::Sender<String>,
    mut asked: mpsc::UnboundedReceiver<Request>,
) {
    let mut watcher = StateWatcher::new(&daemon, None, StateWatcherConfig::default());
    let mut asking: Asking<(Request, Outcome)> = Asking::new();
    let mut under_way = 0_usize;
    let mut said: Option<String> = None;
    let perform = |request: Request| {
        let daemon = daemon.clone();
        async move {
            let outcome = interface::perform(&daemon, &request).await;
            (request, outcome)
        }
    };
    loop {
        let _ = page.send(body(&daemon, said.as_deref()));
        tokio::select! {
            event = watcher.next() => if event.is_none() { return },
            request = asked.recv() => match request {
                Some(request) => {
                    under_way += 1;
                    asking.ask(request, perform);
                }
                None => return,
            },
            answered = asking.answered(perform), if under_way > 0 => {
                under_way = under_way.saturating_sub(1);
                if let Some(answered) = answered {
                    let (request, outcome) = answered.came;
                    // A start that a stop was sent past is refused, as
                    // the stop asked.
                    said = interface::notice(&request, &outcome)
                        .filter(|_| !answered.stopped)
                        .map(|notice| notice.line());
                }
            }
        }
    }
}

/// The page's body, from what the client mirrors now.
fn body(daemon: &DaemonClient, said: Option<&str>) -> String {
    let health = interface::health(
        interface::Presence::read(daemon.is_presence_known(), daemon.is_available()),
        daemon.service_info().map(|info| info.version).as_deref(),
    );
    let snapshot = daemon.snapshot();
    let mut html = String::new();
    let _ = write!(html, "<p class=daemon>Daemon: {health:?}</p>");
    if let Some(said) = said {
        let _ = write!(html, "<p class=said role=status>{}</p>", escaped(said));
    }
    html.push_str("<ul>");
    for name in interface::listed_profiles(&snapshot.profiles, &snapshot.setups, []) {
        html.push_str(&row(&snapshot, name));
    }
    html.push_str("</ul>");
    html
}

/// One profile: its name, its status, its line, what is amiss, and the
/// one thing to do with it.
fn row(snapshot: &Snapshot, name: &str) -> String {
    let setup = snapshot.setups.iter().find(|setup| setup.name == name);
    let profile = snapshot
        .profiles
        .iter()
        .find(|profile| profile.name == name);
    let status = match (setup, profile) {
        (Some(setup), _) => Status::from_phase(setup.phase),
        (None, Some(profile)) => {
            interface::profile_status(profile, &snapshot.setups, &snapshot.pads)
        }
        (None, None) => Status::Wrong,
    };
    let line = match setup {
        Some(setup) => interface::setup_line(setup),
        None => interface::profile_line(status),
    };
    let tone = match status.tone() {
        Tone::Success => "success",
        Tone::Warn => "warn",
        Tone::Danger => "danger",
        Tone::Info => "info",
        Tone::Neutral => "neutral",
    };
    let audio = snapshot.daemon.as_ref().map(|daemon| &daemon.audio);
    let mut html = String::new();
    let name = escaped(name);
    let _ = write!(
        html,
        "<li><h2>{name}</h2><span class=\"status {tone}\">{}</span><p>{}</p>",
        escaped(&status.word()),
        escaped(&line),
    );
    for amiss in setup
        .map(|setup| interface::amiss(setup, &snapshot.pads, audio))
        .unwrap_or_default()
    {
        let _ = write!(html, "<p class=amiss>{}</p>", escaped(&amiss.line()));
    }
    let (ask, label) = if status.has_setup() {
        ("stop", "Stop")
    } else {
        ("start", "Start")
    };
    let can = status.has_setup() || matches!(status, Status::Ready | Status::Waiting);
    let _ = write!(
        html,
        "<button id=\"{ask}-{name}\" data-ask={ask} data-name=\"{name}\"{}>{label}</button></li>",
        if can { "" } else { " disabled" },
    );
    html
}

/// Text made safe to put in HTML, in an element or an attribute.
fn escaped(text: &str) -> String {
    text.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
}

/// The whole page: its body as it is now, and the script that keeps it.
async fn index(State(service): State<Service>) -> Html<String> {
    let body = service.page.borrow().clone();
    Html(format!(
        "<!doctype html><html lang=en><meta charset=utf-8>\
         <meta name=viewport content=\"width=device-width, initial-scale=1\">\
         <title>CtrlAssist</title><style>{STYLE}</style>\
         <h1>CtrlAssist <small>plain</small></h1><main id=page>{body}</main>\
         <script>{SCRIPT}</script></html>"
    ))
}

/// A browser's live channel: the page's body each time it changes, and
/// what the browser's clicks ask.
async fn live(State(service): State<Service>, upgrade: WebSocketUpgrade) -> Response {
    upgrade.on_upgrade(move |socket| channel(socket, service))
}

async fn channel(socket: WebSocket, mut service: Service) {
    let (mut to_browser, mut from_browser) = socket.split();
    loop {
        tokio::select! {
            changed = service.page.changed() => {
                if changed.is_err() {
                    return;
                }
                let body = service.page.borrow_and_update().clone();
                if to_browser.send(Message::Text(body.into())).await.is_err() {
                    return;
                }
            }
            message = from_browser.next() => {
                let Some(Ok(message)) = message else { return };
                let Message::Text(text) = message else { continue };
                let Ok(click) = serde_json::from_str::<Click>(&text) else { continue };
                let request = match click.ask.as_str() {
                    "start" => Request::Start(click.name),
                    "stop" => Request::Stop(click.name),
                    _ => continue,
                };
                if service.asked.send(request).is_err() {
                    return;
                }
            }
        }
    }
}

/// Swaps in each body the service sends, keeping the focus on the
/// button it was on, and sends each click.
const SCRIPT: &str = r"
const page = document.getElementById('page');
const live = new WebSocket(`ws://${location.host}/live`);
live.onmessage = (event) => {
  const focused = document.activeElement && document.activeElement.id;
  page.innerHTML = event.data;
  if (focused) document.getElementById(focused)?.focus();
};
live.onclose = () => { page.insertAdjacentHTML('afterbegin', '<p class=said>The connection to CtrlAssist was lost. Reload the page.</p>'); };
page.addEventListener('click', (event) => {
  const button = event.target.closest('button[data-ask]');
  if (button) live.send(JSON.stringify({ ask: button.dataset.ask, name: button.dataset.name }));
});
";

const STYLE: &str = "
:root { color-scheme: dark; font: 20px/1.4 system-ui, sans-serif; }
body { margin: 2rem auto; max-width: 44rem; padding: 0 1rem; }
h1 small { font-size: .5em; opacity: .6; }
ul { list-style: none; padding: 0; }
li { border: 1px solid #4446; border-radius: .6rem; margin: .8rem 0; padding: 1rem;
     display: grid; grid-template-columns: 1fr auto; gap: .2rem 1rem; align-items: center; }
h2 { font-size: 1.2rem; margin: 0; }
li p { grid-column: 1; margin: 0; opacity: .8; }
.status { grid-column: 1; }
.success { color: #4ade80; } .warn { color: #facc15; } .danger { color: #f87171; }
.info { color: #60a5fa; } .neutral { opacity: .6; }
.amiss { color: #facc15; }
button { grid-column: 2; grid-row: 1 / span 3; font: inherit; padding: .6rem 1.4rem;
         border-radius: .5rem; border: 2px solid #8886; background: #2228; color: inherit; }
button:focus { outline: 3px solid #a78bfa; }
button:disabled { opacity: .4; }
.said { border-left: 4px solid #facc15; padding-left: .8rem; }
";
