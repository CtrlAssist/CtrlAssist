//! The page's own script, written in Rust: `own.js` and what of
//! `pad.js` opens a card's socket, again, for a page that has no script
//! of ours. The service still makes the page; this takes each one it
//! sends and has Idiomorph change only what differs, sends what is
//! picked, comes back by itself when the service does, and paints each
//! pad's card.

use std::cell::RefCell;

use wasm_bindgen::prelude::*;
use web_spike_card::{State, handler, host};
use web_sys::{
    Element, Event, HtmlCanvasElement, HtmlElement, HtmlFormElement, HtmlInputElement,
    HtmlSelectElement, MessageEvent, MutationObserver, MutationObserverInit, WebSocket,
};

#[wasm_bindgen]
extern "C" {
    /// The one library the page carries, called from here.
    #[wasm_bindgen(js_namespace = Idiomorph)]
    fn morph(old: &Element, new: &str, options: &JsValue);
}

thread_local! {
    /// The page's channel, replaced each time it is opened again.
    static LIVE: RefCell<Option<WebSocket>> = const { RefCell::new(None) };
    /// Each card on the page with the socket that feeds it.
    static CARDS: RefCell<Vec<(HtmlCanvasElement, WebSocket)>> = const { RefCell::new(Vec::new()) };
}

fn element(id: &str) -> Option<HtmlElement> {
    web_sys::window()?
        .document()?
        .get_element_by_id(id)?
        .dyn_into()
        .ok()
}

#[wasm_bindgen(start)]
fn start() {
    let Some(page) = element("page") else { return };
    connect();
    listen(&page);
    feed_cards();
}

/// Opens the page's channel, and opens it again when it closes.
fn connect() {
    let (Some(page), Some(gone)) = (element("page"), element("gone")) else {
        return;
    };
    let name = page.get_attribute("data-page").unwrap_or_default();
    let Ok(live) = WebSocket::new(&format!("ws://{}/live/{name}", host())) else {
        return;
    };
    let here = gone.clone();
    live.set_onopen(Some(&handler(move |_: Event| here.set_hidden(true))));
    live.set_onmessage(Some(&handler(move |event: MessageEvent| {
        let Some(body) = event.data().as_string() else {
            return;
        };
        let options = js_sys::Object::new();
        // Setting a key of a plain object can't fail.
        let _ = js_sys::Reflect::set(&options, &"morphStyle".into(), &"innerHTML".into());
        let _ = js_sys::Reflect::set(&options, &"ignoreActiveValue".into(), &true.into());
        morph(&page, &body, &options);
    })));
    live.set_onclose(Some(&handler(move |_: Event| {
        gone.set_hidden(false);
        // The one wait in the page: there is no event for a service
        // that has come back but to try it.
        if let Some(window) = web_sys::window() {
            let again = handler(|_: JsValue| connect());
            let _ = window.set_timeout_with_callback_and_timeout_and_arguments_0(&again, 1000);
        }
    })));
    LIVE.set(Some(live));
}

/// Sends what an element asks, with whatever its kind adds.
fn ask(element: &Element, more: (&str, String)) {
    let of = |name: &str| element.get_attribute(name).unwrap_or_default();
    let mut asked = serde_json::json!({
        "ask": of("data-ask"),
        "name": of("data-name"),
        "key": of("data-key"),
    });
    asked[more.0] = more.1.into();
    LIVE.with_borrow(|live| {
        if let Some(live) = live {
            // A closed channel sends nothing; the page says it is gone.
            let _ = live.send_with_str(&asked.to_string());
        }
    });
}

/// What was picked, wherever in the page it is: the page's elements
/// come and go, so the page itself listens.
fn listen(page: &HtmlElement) {
    let near = |event: &Event, selector: &str| {
        event
            .target()?
            .dyn_into::<Element>()
            .ok()?
            .closest(selector)
            .ok()?
    };
    let on = |kind: &str, run: js_sys::Function| {
        // Listening fails only for a callback that isn't a function.
        let _ = page.add_event_listener_with_callback(kind, &run);
    };
    on(
        "click",
        handler(move |event: Event| {
            if let Some(button) = near(&event, "button[data-ask]") {
                ask(&button, ("to", String::new()));
            }
        }),
    );
    on(
        "change",
        handler(move |event: Event| {
            if let Some(select) = near(&event, "select[data-ask]") {
                let value = select.unchecked_ref::<HtmlSelectElement>().value();
                ask(&select, ("value", value));
            }
        }),
    );
    on(
        "submit",
        handler(move |event: Event| {
            let Some(form) = near(&event, "form[data-ask]") else {
                return;
            };
            event.prevent_default();
            let to = form
                .unchecked_ref::<HtmlFormElement>()
                .get_with_name("to")
                .and_then(|field| field.dyn_into::<HtmlInputElement>().ok())
                .map(|field| field.value())
                .unwrap_or_default();
            ask(&form, ("to", to));
        }),
    );
}

/// A socket for each card, opened when the card comes into the page and
/// closed when it goes, however it came or went.
fn feed_cards() {
    let Some(body) = web_sys::window()
        .and_then(|window| window.document())
        .and_then(|document| document.body())
    else {
        return;
    };
    let look = handler(|_: JsValue| look());
    if let Ok(observer) = MutationObserver::new(&look) {
        let all = MutationObserverInit::new();
        all.set_child_list(true);
        all.set_subtree(true);
        // Observing fails only for options that ask for nothing.
        let _ = observer.observe_with_options(&body, &all);
        // The page keeps it for as long as it is open.
        std::mem::forget(observer);
    }
    self::look();
}

fn look() {
    let Some(document) = web_sys::window().and_then(|window| window.document()) else {
        return;
    };
    let Ok(found) = document.query_selector_all("canvas.pad[data-pad]") else {
        return;
    };
    CARDS.with_borrow_mut(|cards| {
        for index in 0..found.length() {
            let Some(canvas) = found
                .get(index)
                .and_then(|node| node.dyn_into::<HtmlCanvasElement>().ok())
            else {
                continue;
            };
            if cards.iter().any(|(known, _)| *known == canvas) {
                continue;
            }
            let pad = canvas.get_attribute("data-pad").unwrap_or_default();
            let Ok(socket) = WebSocket::new(&format!("ws://{}/pad/{pad}", host())) else {
                continue;
            };
            let onto = canvas.clone();
            socket.set_onmessage(Some(&handler(move |event: MessageEvent| {
                let state = event.data().as_string();
                if let Some(state) =
                    state.and_then(|state| serde_json::from_str::<State>(&state).ok())
                {
                    web_spike_card::draw(&onto, &state);
                }
            })));
            cards.push((canvas, socket));
        }
        cards.retain(|(canvas, socket)| {
            if !canvas.is_connected() {
                // Closing fails only for a bad code, and none is given.
                let _ = socket.close();
            }
            canvas.is_connected()
        });
    });
}
