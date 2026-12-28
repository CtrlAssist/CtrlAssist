//! The two pages as an application in the browser, in Leptos.
//!
//! The service sends no HTML: it sends the screen's values as JSON at
//! each change, this keeps them in a signal, and Leptos changes what of
//! the page reads the part that changed. What is picked goes back as
//! JSON over the same socket.
//!
//! The values' shapes below are the service's own, written out again:
//! the service's crate links the daemon's client, which doesn't build
//! for a browser, so nothing can be shared with it as it stands.

use std::cell::RefCell;

use leptos::html;
use leptos::prelude::*;
use send_wrapper::SendWrapper;
use serde_json::json;
use wasm_bindgen::prelude::*;
use web_spike_card::{State, handler, host};
use web_sys::{Event, MessageEvent, WebSocket};

#[derive(Clone, Default, PartialEq, serde::Deserialize)]
struct Screen {
    health: String,
    said: Option<String>,
    profiles: Vec<ProfileRow>,
    pads: Vec<PadRow>,
}

#[derive(Clone, Default, PartialEq, serde::Deserialize)]
struct ProfileRow {
    name: String,
    status: String,
    tone: String,
    line: String,
    amiss: Vec<String>,
    running: bool,
    can: bool,
    parts: Vec<PartField>,
}

#[derive(Clone, Default, PartialEq, serde::Deserialize)]
struct PartField {
    key: String,
    label: String,
    choices: Vec<PadChoice>,
}

#[derive(Clone, Default, PartialEq, serde::Deserialize)]
struct PadChoice {
    value: String,
    label: String,
    chosen: bool,
}

#[derive(Clone, Default, PartialEq, serde::Deserialize)]
struct PadRow {
    slug: String,
    label: String,
    setup: Option<String>,
}

thread_local! {
    /// The application's channel, replaced each time it is opened again.
    static LIVE: RefCell<Option<WebSocket>> = const { RefCell::new(None) };
}

#[wasm_bindgen(start)]
fn start() {
    leptos::mount::mount_to_body(App);
}

/// Opens the channel, and opens it again when it closes.
fn connect(screen: RwSignal<Screen>, gone: RwSignal<bool>) {
    let Ok(live) = WebSocket::new(&format!("ws://{}/live", host())) else {
        return;
    };
    live.set_onopen(Some(&handler(move |_: Event| gone.set(false))));
    live.set_onmessage(Some(&handler(move |event: MessageEvent| {
        let sent = event.data().as_string();
        if let Some(sent) = sent.and_then(|sent| serde_json::from_str(&sent).ok()) {
            screen.set(sent);
        }
    })));
    live.set_onclose(Some(&handler(move |_: Event| {
        gone.set(true);
        // The one wait in the page: there is no event for a service
        // that has come back but to try it.
        if let Some(window) = web_sys::window() {
            let again = handler(move |_: JsValue| connect(screen, gone));
            let _ = window.set_timeout_with_callback_and_timeout_and_arguments_0(&again, 1000);
        }
    })));
    LIVE.set(Some(live));
}

fn ask(asked: &serde_json::Value) {
    LIVE.with_borrow(|live| {
        if let Some(live) = live {
            // A closed channel sends nothing; the page says it is gone.
            let _ = live.send_with_str(&asked.to_string());
        }
    });
}

#[component]
fn App() -> impl IntoView {
    let screen = RwSignal::new(Screen::default());
    let gone = RwSignal::new(false);
    // Which page is shown is kept here and not in the address, so the
    // browser's Back doesn't go between them.
    let on_pads = RwSignal::new(false);
    connect(screen, gone);
    let go = move |to: bool| {
        move |event: leptos::ev::MouseEvent| {
            event.prevent_default();
            on_pads.set(to);
        }
    };
    view! {
        <h1>"CtrlAssist " <small>"Leptos, in the browser"</small></h1>
        <nav>
            <a href="#" aria-current=move || (!on_pads.get()).then_some("page") on:click=go(false)>
                "Profiles"
            </a>
            <a href="#" aria-current=move || on_pads.get().then_some("page") on:click=go(true)>
                "Pads"
            </a>
            <a href="/slint">"The window's Slint"</a>
        </nav>
        <p id="gone" hidden=move || !gone.get()>
            "The connection to CtrlAssist was lost. Trying again…"
        </p>
        <main>
            <p class="daemon">"Daemon: " {move || screen.with(|screen| screen.health.clone())}</p>
            {move || {
                screen
                    .with(|screen| screen.said.clone())
                    .map(|said| view! { <p class="said" role="status">{said}</p> })
            }}
            <Show when=move || on_pads.get() fallback=move || view! { <Profiles screen /> }>
                <Pads screen />
            </Show>
        </main>
    }
}

#[component]
fn Profiles(screen: RwSignal<Screen>) -> impl IntoView {
    let names = move || {
        screen.with(|screen| {
            screen
                .profiles
                .iter()
                .map(|profile| profile.name.clone())
                .collect::<Vec<_>>()
        })
    };
    view! {
        <ul>
            <For each=names key=|name| name.clone() let:name>
                <Profile screen name />
            </For>
        </ul>
    }
}

/// One profile. It is made once for its name and stays, its field with
/// it, while what it reads of its row changes under it.
#[component]
fn Profile(screen: RwSignal<Screen>, name: String) -> impl IntoView {
    let row = Memo::new({
        let name = name.clone();
        move |_| {
            screen.with(|screen| {
                let row = screen.profiles.iter().find(|row| row.name == name);
                row.cloned().unwrap_or_default()
            })
        }
    });
    let field = NodeRef::<html::Input>::new();
    let rename = {
        let name = name.clone();
        move |event: leptos::ev::SubmitEvent| {
            event.prevent_default();
            if let Some(field) = field.get_untracked() {
                ask(&json!({ "ask": "rename", "name": name, "to": field.value() }));
            }
        }
    };
    let act = {
        let name = name.clone();
        move |_| {
            let ask_for = if row.with_untracked(|row| row.running) {
                "stop"
            } else {
                "start"
            };
            ask(&json!({ "ask": ask_for, "name": name }));
        }
    };
    let parts = move || {
        row.with(|row| {
            row.parts
                .iter()
                .map(|part| part.key.clone())
                .collect::<Vec<_>>()
        })
    };
    let named = name.clone();
    view! {
        <li>
            <form on:submit=rename>
                <input node_ref=field name="to" value=name.clone() aria-label="Name" />
                <button>"Rename"</button>
            </form>
            <button class="act" disabled=move || !row.with(|row| row.can) on:click=act>
                {move || if row.with(|row| row.running) { "Stop" } else { "Start" }}
            </button>
            <span class=move || format!("status {}", row.with(|row| row.tone.clone()))>
                {move || row.with(|row| row.status.clone())}
            </span>
            <p>{move || row.with(|row| row.line.clone())}</p>
            <For each=move || row.with(|row| row.amiss.clone()) key=|line| line.clone() let:line>
                <p class="amiss">{line}</p>
            </For>
            <For each=parts key=|part| part.clone() let:part>
                <Part row name=named.clone() part />
            </For>
        </li>
    }
}

/// A pad to choose for one part of a profile.
#[component]
fn Part(row: Memo<ProfileRow>, name: String, part: String) -> impl IntoView {
    let field = Memo::new({
        let part = part.clone();
        move |_| {
            row.with(|row| {
                let field = row.parts.iter().find(|field| field.key == part);
                field.cloned().unwrap_or_default()
            })
        }
    });
    let chosen = move || {
        field.with(|field| {
            let chosen = field.choices.iter().find(|choice| choice.chosen);
            chosen
                .map(|choice| choice.value.clone())
                .unwrap_or_default()
        })
    };
    let pick = move |event: leptos::ev::Event| {
        let value = event_target_value(&event);
        ask(&json!({ "ask": "pick", "name": name, "key": part, "value": value }));
    };
    view! {
        <label>
            {move || field.with(|field| field.label.clone())}
            <select on:change=pick prop:value=chosen>
                <For
                    each=move || field.with(|field| field.choices.clone())
                    key=|choice| (choice.value.clone(), choice.label.clone())
                    let:choice
                >
                    <option value=choice.value.clone() selected=choice.chosen>
                        {choice.label.clone()}
                    </option>
                </For>
            </select>
        </label>
    }
}

#[component]
fn Pads(screen: RwSignal<Screen>) -> impl IntoView {
    view! {
        <ul>
            <For
                each=move || screen.with(|screen| screen.pads.clone())
                key=|pad| (pad.slug.clone(), pad.label.clone(), pad.setup.clone())
                let:pad
            >
                <li>
                    <h2>{pad.label.clone()}</h2>
                    {pad
                        .setup
                        .clone()
                        .map(|setup| {
                            view! {
                                <p>"In " {setup}</p>
                                <Card slug=pad.slug.clone() />
                            }
                        })}
                </li>
            </For>
        </ul>
    }
}

/// A pad's live card: a socket of its own for as long as it is shown.
#[component]
fn Card(slug: String) -> impl IntoView {
    let canvas = NodeRef::<html::Canvas>::new();
    if let Ok(socket) = WebSocket::new(&format!("ws://{}/pad/{slug}", host())) {
        socket.set_onmessage(Some(&handler(move |event: MessageEvent| {
            let state = event.data().as_string();
            let state = state.and_then(|state| serde_json::from_str::<State>(&state).ok());
            if let (Some(canvas), Some(state)) = (canvas.get_untracked(), state) {
                web_spike_card::draw(&canvas, &state);
            }
        })));
        let socket = SendWrapper::new(socket);
        on_cleanup(move || {
            // Closing fails only for a bad code, and none is given.
            let _ = socket.close();
        });
    }
    view! { <canvas class="pad" node_ref=canvas width="320" height="170"></canvas> }
}
