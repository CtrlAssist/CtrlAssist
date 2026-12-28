//! The page's way to the bridge, in a browser: a WebSocket to where the
//! page came from, opened again each time it closes.

use ctrlassist::seam::State;
use futures_util::stream;
use gloo_timers::future::TimeoutFuture;
use tokio::sync::{mpsc, watch};
use wasm_bindgen::JsCast;
use wasm_bindgen::closure::Closure;
use web_sys::{MessageEvent, WebSocket};

use super::{Carrier, FromBridge, FromPage};

/// How long the page waits before it tries the bridge again, after its
/// socket closes. A wait, where this project has events: a browser says
/// when a socket has closed, and nothing says when what it was to has
/// come back.
const AGAIN_IN_MS: u32 = 1000;

/// Carries a client over a WebSocket to the bridge at `url`, for as
/// long as the page is open, and returns the sessions it says, for
/// `DaemonClient::with_states`. The socket is opened again whenever it
/// closes; the client is left looking for a session meanwhile.
#[must_use]
pub fn connect(url: String) -> watch::Receiver<State> {
    let (carrier, states) = Carrier::new();
    wasm_bindgen_futures::spawn_local(async move {
        loop {
            if let Ok(socket) = WebSocket::new(&url) {
                over(&carrier, &socket).await;
            }
            TimeoutFuture::new(AGAIN_IN_MS).await;
        }
    });
    states
}

/// Carries the client over one life of `socket`, until it closes.
async fn over(carrier: &Carrier, socket: &WebSocket) {
    // A frame, or `None` once the socket has closed: what the bridge
    // tells ends there, though the browser still holds what gives it.
    let (told, mut telling) = mpsc::unbounded_channel::<Option<FromBridge>>();
    let (ask, mut asked) = mpsc::unbounded_channel::<FromPage>();
    let (opened, mut opening) = mpsc::unbounded_channel::<()>();

    let on_open = Closure::<dyn FnMut()>::new(move || {
        let _ = opened.send(());
    });
    let frames = told.clone();
    let on_message = Closure::<dyn FnMut(MessageEvent)>::new(move |event: MessageEvent| {
        // What isn't a frame isn't the bridge's.
        if let Some(frame) = event
            .data()
            .as_string()
            .and_then(|text| serde_json::from_str(&text).ok())
        {
            let _ = frames.send(Some(frame));
        }
    });
    // Closed, by either end or by an error.
    let on_close = Closure::<dyn FnMut()>::new(move || {
        let _ = told.send(None);
    });
    socket.set_onopen(Some(on_open.as_ref().unchecked_ref()));
    socket.set_onmessage(Some(on_message.as_ref().unchecked_ref()));
    socket.set_onclose(Some(on_close.as_ref().unchecked_ref()));

    let sending = async {
        // Nothing is sent on a socket that isn't open yet.
        if opening.recv().await.is_none() {
            return;
        }
        while let Some(frame) = asked.recv().await {
            let text = serde_json::to_string(&frame).expect("a frame is plain data, which encodes");
            if socket.send_with_str(&text).is_err() {
                return;
            }
        }
    };
    let told = stream::poll_fn(move |context| telling.poll_recv(context).map(Option::flatten));
    futures_util::future::select(
        std::pin::pin!(carrier.run(ask, told)),
        std::pin::pin!(sending),
    )
    .await;
    // The browser keeps what it was handed for as long as the socket
    // lives; taken back, they are dropped with this.
    socket.set_onopen(None);
    socket.set_onmessage(None);
    socket.set_onclose(None);
    // Closing fails only for a bad code, and none is given.
    let _ = socket.close();
}
