//! The web service: what a browser on the same machine opens to have
//! the settings window as a page, as from the browser of Steam's
//! overlay.
//!
//! It is a client of the daemon as the tray is, and serves two things on
//! one loopback port: the page's files, and the bridge
//! (`ctrlassist-bridge`) on a WebSocket, by which the page's own client
//! reaches the daemon. It keeps nothing and decides nothing: what a page
//! asks is passed on by its key.
//!
//! Beside those it answers what a page can't know from inside a browser
//! and the window knows by being on the machine: an icon of the
//! desktop's themes by its names, the diagnostic bundle, and its own
//! version, which is the command's.
//!
//! **Who may ask.** A port on loopback is open to every user of the
//! machine and to a script on any page a browser has open, where the
//! daemon's socket is the user's alone. A request is taken only if it
//! names this address as its host and, where it says where it comes
//! from, comes from a page of this address: that keeps another site's
//! script out, and not another user of the machine, which wants a token
//! this has not got yet.

pub mod service;

use std::net::{Ipv4Addr, SocketAddr};
use std::path::{Path, PathBuf};
use std::sync::Arc;

use axum::Router;
use axum::extract::ws::{Message, WebSocket, WebSocketUpgrade};
use axum::extract::{Path as Named, Request, State};
use axum::http::{HeaderMap, StatusCode, header};
use axum::middleware::{self, Next};
use axum::response::{IntoResponse, Response};
use axum::routing::get;
use ctrlassist::DaemonClient;
use ctrlassist_bridge::{FromBridge, FromPage};
use ctrlassist_diagnostic::{Inputs, MadeBy};
use ctrlassist_icons::Variant;
use futures_util::{SinkExt, StreamExt};
use tokio::sync::mpsc;
use tracing::{debug, warn};

/// The port the page is served on: fixed, so that its address can be
/// kept as a bookmark.
pub const PORT: u16 = 7878;

/// What the service is made of.
#[derive(Clone, Debug)]
struct Served {
    daemon: DaemonClient,
    /// Where the page's files are.
    page: Arc<PathBuf>,
    /// The names the page is served under, port and all.
    hosts: Arc<[String; 2]>,
}

/// Serves on loopback at `port`, the page's files from `page`, until
/// the listener fails. Port 0 has the system choose one, which
/// `listening` is told.
///
/// # Errors
///
/// Fails if the port can't be listened on, or the listener ends.
pub async fn serve(
    daemon: DaemonClient,
    page: &Path,
    port: u16,
    listening: impl FnOnce(SocketAddr),
) -> anyhow::Result<()> {
    let listener = tokio::net::TcpListener::bind((Ipv4Addr::LOCALHOST, port)).await?;
    let address = listener.local_addr()?;
    let served = Served {
        daemon,
        page: Arc::new(page.to_path_buf()),
        hosts: Arc::new([
            format!("127.0.0.1:{}", address.port()),
            format!("localhost:{}", address.port()),
        ]),
    };
    let app = Router::new()
        .route("/", get(index))
        .route("/bridge", get(bridge))
        .route("/version", get(version))
        .route("/diagnostics", get(diagnostics))
        .route("/icon/{form}/{names}", get(icon))
        .route("/{file}", get(file))
        .layer(middleware::from_fn_with_state(
            served.clone(),
            only_this_origin,
        ))
        .with_state(served);
    listening(address);
    axum::serve(listener, app).await.map_err(Into::into)
}

/// Refuses a request not made to this address, or made by a page from
/// another origin.
async fn only_this_origin(State(served): State<Served>, request: Request, next: Next) -> Response {
    if is_this_origin(&served.hosts, request.headers()) {
        next.run(request).await
    } else {
        StatusCode::FORBIDDEN.into_response()
    }
}

fn is_this_origin(hosts: &[String; 2], headers: &HeaderMap) -> bool {
    let named = |name: header::HeaderName| headers.get(name).and_then(|value| value.to_str().ok());
    let host = named(header::HOST).is_some_and(|host| hosts.iter().any(|ours| ours == host));
    let origin = named(header::ORIGIN).is_none_or(|origin| {
        hosts
            .iter()
            .any(|host| origin.strip_prefix("http://") == Some(host))
    });
    host && origin
}

async fn index(State(served): State<Served>) -> Response {
    send(&served.page, "index.html").await
}

async fn file(State(served): State<Served>, Named(name): Named<String>) -> Response {
    send(&served.page, &name).await
}

/// Sends one of the page's files, by a plain name: nothing with a
/// directory in it, and nothing hidden. A browser is told to ask again
/// each time before it uses a copy it kept: the page and the service
/// are one version, and a page kept from before an upgrade would speak
/// to the bridge in the older one's frames.
async fn send(page: &Path, name: &str) -> Response {
    let kind = match name.rsplit_once('.') {
        Some((_, "html")) => "text/html; charset=utf-8",
        Some((_, "js")) => "text/javascript",
        Some((_, "wasm")) => "application/wasm",
        Some((_, "css")) => "text/css",
        _ => return StatusCode::NOT_FOUND.into_response(),
    };
    let is_plain = !name.starts_with('.')
        && name
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || b"-_.".contains(&byte));
    if !is_plain {
        return StatusCode::NOT_FOUND.into_response();
    }
    match tokio::fs::read(page.join(name)).await {
        Ok(body) => (
            [
                (header::CONTENT_TYPE, kind),
                (header::CACHE_CONTROL, "no-cache"),
            ],
            body,
        )
            .into_response(),
        Err(_) => StatusCode::NOT_FOUND.into_response(),
    }
}

/// The version of the command that serves the page.
async fn version() -> &'static str {
    env!("CARGO_PKG_VERSION")
}

/// The diagnostic bundle, made here for a page: of this host, and of
/// the daemon through the service's own client.
async fn diagnostics(State(served): State<Served>) -> Response {
    let inputs = Inputs::collect(Some(&served.daemon), MadeBy::Web).await;
    (
        [(header::CONTENT_TYPE, "application/json")],
        ctrlassist_diagnostic::bundle(&inputs),
    )
        .into_response()
}

/// The first of `names`, each an icon's name and a comma between them,
/// that the desktop's icon themes have, in `form` first: the file as
/// the theme has it.
async fn icon(Named((form, names)): Named<(String, String)>) -> Response {
    let prefer = match form.as_str() {
        "symbolic" => Variant::Symbolic,
        "color" => Variant::Color,
        _ => return StatusCode::NOT_FOUND.into_response(),
    };
    // A name is a file's in a theme's folders, so nothing that could
    // lead out of them is looked for.
    let is_name = |name: &&str| {
        !name.is_empty()
            && !name.starts_with('.')
            && name
                .bytes()
                .all(|byte| byte.is_ascii_alphanumeric() || b"-_.+".contains(&byte))
    };
    let names: Vec<&str> = names.split(',').collect();
    if !names.iter().all(is_name) {
        return StatusCode::NOT_FOUND.into_response();
    }
    // The themes are read from the disk, a folder at a time.
    let looked_for: Vec<String> = names.iter().map(ToString::to_string).collect();
    let found = tokio::task::spawn_blocking(move || {
        let names: Vec<&str> = looked_for.iter().map(String::as_str).collect();
        icon_file(&ctrlassist_icons::resolve(&names, prefer)?)
    })
    .await;
    match found {
        Ok(Some((kind, body))) => ([(header::CONTENT_TYPE, kind)], body).into_response(),
        _ => StatusCode::NOT_FOUND.into_response(),
    }
}

/// An icon's file as a page is sent it: what kind it is, by its name,
/// and what it holds. Nothing for a kind a page has no use for.
fn icon_file(path: &Path) -> Option<(&'static str, Vec<u8>)> {
    let kind = match path.extension()?.to_str()? {
        "svg" => "image/svg+xml",
        "png" => "image/png",
        _ => return None,
    };
    Some((kind, std::fs::read(path).ok()?))
}

/// A page's WebSocket: the bridge serves it for as long as it is open.
async fn bridge(State(served): State<Served>, upgrade: WebSocketUpgrade) -> Response {
    upgrade.on_upgrade(move |socket| carry(socket, served.daemon))
}

/// Carries the bridge's frames over `socket`, each a text message of
/// JSON, until the page closes it.
async fn carry(socket: WebSocket, daemon: DaemonClient) {
    let (mut to_page, from_page) = socket.split();
    let asked = from_page.filter_map(|message| async {
        match message {
            Ok(Message::Text(text)) => serde_json::from_str::<FromPage>(&text)
                .inspect_err(|error| warn!(%error, "a page sent what isn't a frame"))
                .ok(),
            _ => None,
        }
    });
    let (say, mut said) = mpsc::unbounded_channel::<FromBridge>();
    // Until the bridge has no more to say, or the page takes no more.
    let sending = async {
        while let Some(frame) = said.recv().await
            && to_page
                .send(Message::Text(text_of(&frame).into()))
                .await
                .is_ok()
        {}
    };
    debug!("a page is on the bridge");
    tokio::select! {
        () = ctrlassist_bridge::serve(&daemon, Box::pin(asked), say) => {}
        () = sending => {}
    }
    debug!("a page left the bridge");
}

fn text_of(frame: &FromBridge) -> String {
    serde_json::to_string(frame).expect("a frame is plain data, which encodes")
}

#[cfg(test)]
mod tests {
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    use tokio_tungstenite::tungstenite::client::IntoClientRequest;

    use super::*;

    /// A service with no daemon to be had, on a port of the system's
    /// choosing, serving a directory with a page in it.
    async fn served() -> (tempfile::TempDir, SocketAddr) {
        let page = tempfile::tempdir().unwrap();
        std::fs::write(page.path().join("index.html"), "<p>the page</p>").unwrap();
        std::fs::write(page.path().join("page_bg.wasm"), [0, 97, 115, 109]).unwrap();
        std::fs::write(page.path().join("page.css"), "p {}").unwrap();
        std::fs::write(page.path().join("secret.toml"), "no").unwrap();
        let (_none, states) = tokio::sync::watch::channel(ctrlassist::seam::State::NoDaemon);
        let daemon = DaemonClient::with_states(states);
        let (at, listening) = tokio::sync::oneshot::channel();
        let directory = page.path().to_path_buf();
        tokio::spawn(async move {
            serve(daemon, &directory, 0, |address| {
                let _ = at.send(address);
            })
            .await
            .unwrap();
        });
        (page, listening.await.unwrap())
    }

    /// Asks for `path` as a browser would, naming `host`, and returns
    /// what comes back, head and body.
    async fn get(address: SocketAddr, path: &str, host: &str, origin: Option<&str>) -> String {
        let mut stream = tokio::net::TcpStream::connect(address).await.unwrap();
        let origin = origin.map_or_else(String::new, |origin| format!("Origin: {origin}\r\n"));
        let request =
            format!("GET {path} HTTP/1.1\r\nHost: {host}\r\n{origin}Connection: close\r\n\r\n");
        stream.write_all(request.as_bytes()).await.unwrap();
        let mut answer = Vec::new();
        stream.read_to_end(&mut answer).await.unwrap();
        String::from_utf8_lossy(&answer).into_owned()
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn the_page_s_files_are_served_to_this_address_and_no_other() {
        let (_page, address) = served().await;
        let host = format!("127.0.0.1:{}", address.port());
        let page = get(address, "/", &host, None).await;
        assert!(page.starts_with("HTTP/1.1 200"), "{page}");
        assert!(page.contains("text/html") && page.ends_with("<p>the page</p>"));
        assert!(page.contains("cache-control: no-cache"), "{page}");
        let module = get(address, "/page_bg.wasm", &host, None).await;
        assert!(module.contains("application/wasm"), "{module}");
        let style = get(address, "/page.css", &host, None).await;
        assert!(style.contains("text/css"), "{style}");
        let own = format!("http://{host}");
        assert!(
            get(address, "/", &host, Some(&own))
                .await
                .starts_with("HTTP/1.1 200")
        );
        let named = format!("localhost:{}", address.port());
        assert!(
            get(address, "/", &named, None)
                .await
                .starts_with("HTTP/1.1 200")
        );

        // Not a kind of file a page has, not there, or not a plain name.
        for path in ["/secret.toml", "/missing.js", "/.hidden.js", "/a%2Fb.js"] {
            let answer = get(address, path, &host, None).await;
            assert!(answer.starts_with("HTTP/1.1 404"), "{path}: {answer}");
        }
        // Another site's name for this address, or another site's page.
        let other = get(address, "/", "evil.example", None).await;
        assert!(other.starts_with("HTTP/1.1 403"), "{other}");
        let cross = get(address, "/", &host, Some("http://evil.example")).await;
        assert!(cross.starts_with("HTTP/1.1 403"), "{cross}");
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn what_a_page_can_t_know_in_a_browser_is_answered() {
        let (_page, address) = served().await;
        let host = format!("127.0.0.1:{}", address.port());
        let version = get(address, "/version", &host, None).await;
        assert!(version.starts_with("HTTP/1.1 200"), "{version}");
        assert!(version.ends_with(env!("CARGO_PKG_VERSION")), "{version}");

        // The bundle is made here, with no daemon to say anything of.
        let bundle = get(address, "/diagnostics", &host, None).await;
        assert!(bundle.starts_with("HTTP/1.1 200"), "{bundle}");
        assert!(bundle.contains("application/json"), "{bundle}");
        let (_, body) = bundle.split_once("\r\n\r\n").unwrap();
        let start = body.find('{').unwrap();
        let end = body.rfind('}').unwrap();
        let bundle: serde_json::Value = serde_json::from_str(&body[start..=end]).unwrap();
        assert_eq!(bundle["made_by"]["client"], "web");

        // An icon no theme has, a form there isn't, and names that
        // aren't an icon's: none is looked for outside the themes.
        for path in [
            "/icon/symbolic/no-theme-has-an-icon-of-this-name",
            "/icon/sideways/edit-copy",
            "/icon/symbolic/edit-copy,",
            "/icon/symbolic/.hidden",
            "/icon/color/a%2F..%2Fb",
        ] {
            let answer = get(address, path, &host, None).await;
            assert!(answer.starts_with("HTTP/1.1 404"), "{path}: {answer}");
        }
        let cross = get(address, "/version", &host, Some("http://evil.example")).await;
        assert!(cross.starts_with("HTTP/1.1 403"), "{cross}");
    }

    #[test]
    fn an_icon_s_file_is_sent_as_the_kind_its_name_says() {
        let dir = tempfile::tempdir().unwrap();
        let write = |name: &str| {
            let path = dir.path().join(name);
            std::fs::write(&path, name).unwrap();
            path
        };
        assert_eq!(
            icon_file(&write("a.svg")),
            Some(("image/svg+xml", b"a.svg".to_vec()))
        );
        assert_eq!(
            icon_file(&write("b.png")),
            Some(("image/png", b"b.png".to_vec()))
        );
        // A kind a page can't load, no kind at all, or no file.
        assert_eq!(icon_file(&write("c.xpm")), None);
        assert_eq!(icon_file(&write("d")), None);
        assert_eq!(icon_file(&dir.path().join("e.svg")), None);
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn a_page_s_socket_is_the_bridge_and_another_site_s_is_refused() {
        let (_page, address) = served().await;
        let url = format!("ws://127.0.0.1:{}/bridge", address.port());
        let (mut socket, _) = tokio_tungstenite::connect_async(&url).await.unwrap();
        // With no daemon, the bridge says so, and refuses what is asked.
        let told = socket.next().await.unwrap().unwrap().into_text().unwrap();
        let told: FromBridge = serde_json::from_str(&told).unwrap();
        assert!(
            matches!(told, FromBridge::NoDaemon | FromBridge::Connecting),
            "{told:?}"
        );
        let ask = FromPage::Token {
            id: 4,
            session: "none".to_string(),
            key: "ctrlassist/alive/x".to_string(),
        };
        // What isn't a frame is passed over, and the socket goes on.
        for text in [
            "not a frame".to_string(),
            serde_json::to_string(&ask).unwrap(),
        ] {
            socket
                .send(tokio_tungstenite::tungstenite::Message::text(text))
                .await
                .unwrap();
        }
        loop {
            let told = socket.next().await.unwrap().unwrap().into_text().unwrap();
            if let FromBridge::Undeclared { id: 4, .. } = serde_json::from_str(&told).unwrap() {
                break;
            }
        }
        socket.close(None).await.unwrap();

        let mut cross = url.into_client_request().unwrap();
        cross
            .headers_mut()
            .insert("Origin", "http://evil.example".parse().unwrap());
        assert!(tokio_tungstenite::connect_async(cross).await.is_err());
    }
}
