//! The page made by maud, kept by Datastar.
//!
//! The service sends a page's `<main>` as a patch over server-sent
//! events at each change, and Datastar morphs it in. What is picked is
//! an ordinary request, a form each, answered with nothing. A pad's
//! card is a second stream of events that patches a signal, which the
//! card's attribute has our drawing function read. No script of ours
//! but that function.
//!
//! A third page, Drawn, has no script of ours at all: the service draws
//! each card as SVG and patches it in at each change of the pad's
//! state, as it does any other part of the page.
//!
//! No value of ours goes into a Datastar expression: an expression is
//! script, and escaping a value for HTML doesn't make it safe there. So
//! a profile's name travels in a hidden field of its form, never in the
//! `@post(…)` beside it.

use std::convert::Infallible;

use axum::extract::{Path, State};
use axum::http::StatusCode;
use axum::response::Html;
use axum::response::sse::{Event, KeepAlive, Sse};
use axum::routing::{get, post};
use axum::{Form, Router, middleware};
use datastar::prelude::{PatchElements, PatchSignals};
use futures_util::stream::{self, Stream, StreamExt};
use maud::{DOCTYPE, Html as Markup, html};
use serde_json::json;
use web_spike_common::{ADDRESS, Asked, Hub, ProfileRow, Screen};

/// What a form does when it is sent, and a list when it is changed.
const ASK: &str = "@post('/ask', {contentType: 'form'})";

/// One of the three pages.
#[derive(Clone, Copy, PartialEq, Eq, serde::Deserialize)]
#[serde(rename_all = "lowercase")]
enum Page {
    Profiles,
    /// A pad's card drawn by our script from a signal.
    Pads,
    /// A pad's card drawn here, as SVG.
    Drawn,
}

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
        .route(
            "/drawn",
            get(async |State(hub): State<Hub>| whole(&hub, Page::Drawn)),
        )
        .route("/live/{page}", get(live))
        .route("/card/{slug}", get(card))
        .route("/ask", post(ask))
        .route("/pad/{slug}", get(pad))
        .route("/assets/{name}", get(web_spike_common::asset))
        .layer(middleware::from_fn(web_spike_common::only_this_origin))
        .with_state(Hub::connect()?);
    let listener = tokio::net::TcpListener::bind(ADDRESS).await?;
    axum::serve(listener, app).await?;
    Ok(())
}

/// A whole page, as a browser first asks for it. The body opens the
/// page's stream, and sets `$_gone` when Datastar says it is trying the
/// stream again; the stream's first event clears it.
fn whole(hub: &Hub, page: Page) -> Html<String> {
    let name = match page {
        Page::Profiles => "profiles",
        Page::Pads => "pads",
        Page::Drawn => "drawn",
    };
    Html(
        html! {
            (DOCTYPE)
            html lang="en" {
                meta charset="utf-8";
                meta name="viewport" content="width=device-width, initial-scale=1";
                title { "CtrlAssist" }
                link rel="stylesheet" href="/assets/style.css";
                script src="/assets/pad.js" {}
                script type="module" src="/assets/datastar.js" {}
                body data-signals:_gone="false"
                    data-on:datastar-fetch="evt.detail.type === 'retrying' && ($_gone = true)"
                    data-init={ "@get('/live/" (name) "', {retryMaxCount: Infinity, retryMaxWait: 2000})" } {
                    h1 { "CtrlAssist " small { "maud, Datastar" } }
                    nav {
                        a href="/" aria-current=[(page == Page::Profiles).then_some("page")] { "Profiles" }
                        a href="/pads" aria-current=[(page == Page::Pads).then_some("page")] { "Pads" }
                        a href="/drawn" aria-current=[(page == Page::Drawn).then_some("page")] { "Pads, drawn in Rust" }
                    }
                    p #gone style="display: none" data-show="$_gone" {
                        "The connection to CtrlAssist was lost. Trying again…"
                    }
                    (body(hub, page))
                }
            }
        }
        .into_string(),
    )
}

/// A page's `<main>`, and what is sent at each change: Datastar finds
/// where it goes by its id.
fn body(hub: &Hub, page: Page) -> Markup {
    let screen: &Screen = &hub.screen();
    html! {
        main #page {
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
                                // The slug is letters, digits and
                                // underscores, so it can stand in an
                                // expression where a name couldn't.
                                canvas.pad #{ "card-" (pad.slug) } width="320" height="170"
                                    data-init={ "@get('/pad/" (pad.slug) "', {requestCancellation: 'cleanup'})" }
                                    data-effect={ "drawPad(el, $_pads." (pad.slug) ")" } {}
                            }
                        }
                    }
                },
                Page::Drawn => ul {
                    @for pad in &screen.pads {
                        li #{ "pad-" (pad.slug) } {
                            h2 { (pad.label) }
                            @if let Some(setup) = &pad.setup {
                                p { "In " (setup) }
                                // The stream is opened by what holds
                                // the card, which a patch of the card
                                // leaves as it is.
                                div data-init={ "@get('/card/" (pad.slug) "', {requestCancellation: 'cleanup'})" } {
                                    (drawn(&pad.slug, hub.mirror(&pad.id).latest().as_ref()))
                                }
                            }
                        }
                    }
                },
            }
        }
    }
}

/// Where each button is drawn, by the name its state gives it.
const BUTTONS: [(&str, f32, f32); 13] = [
    ("south", 250., 120.),
    ("east", 270., 100.),
    ("north", 250., 80.),
    ("west", 230., 100.),
    ("left-bumper", 70., 30.),
    ("right-bumper", 250., 30.),
    ("select", 140., 70.),
    ("start", 180., 70.),
    ("mode", 160., 55.),
    ("dpad-up", 70., 85.),
    ("dpad-down", 70., 115.),
    ("dpad-left", 55., 100.),
    ("dpad-right", 85., 100.),
];

/// A pad's card as SVG: its triggers as bars, its sticks as a ring and
/// a dot each, its buttons as circles filled while held. The same
/// picture `pad.js` paints, made here.
fn drawn<S: serde::Serialize>(slug: &str, state: Option<&S>) -> Markup {
    // The state's own names for its buttons, as the page's script
    // reads them.
    let state = state.and_then(|state| serde_json::to_value(state).ok());
    let pair = |key: &str| {
        let at = |index: usize| {
            state
                .as_ref()
                .and_then(|state| state[key][index].as_f64())
                .unwrap_or(0.) as f32
        };
        [at(0), at(1)]
    };
    let held = |name: &str| {
        state
            .as_ref()
            .and_then(|state| state["buttons"].as_array())
            .is_some_and(|buttons| buttons.iter().any(|button| button == name))
    };
    let (left, right, triggers) = (pair("left"), pair("right"), pair("triggers"));
    html! {
        svg.pad #{ "card-" (slug) } viewBox="0 0 320 170" width="320" height="170" role="img" {
            @for (x, pulled) in [(40., triggers[0]), (220., triggers[1])] {
                rect.rim x=(x) y="8" width="60" height="8" {}
                rect.on x=(x) y="8" width=(60. * pulled) height="8" {}
            }
            @for (x, name, at) in [(110., "left-thumb", left), (210., "right-thumb", right)] {
                @if held(name) { circle.pressed cx=(x) cy="130" r="28" {} }
                circle.rim cx=(x) cy="130" r="24" {}
                circle.on cx=(x + at[0] * 20.) cy=(130. + at[1] * 20.) r="7" {}
            }
            @for (name, x, y) in BUTTONS {
                circle class=(if held(name) { "held" } else { "rim" }) cx=(x) cy=(y) r="8" {}
            }
        }
    }
}

fn row(profile: &ProfileRow) -> Markup {
    let ask = if profile.running { "stop" } else { "start" };
    html! {
        li #{ "profile-" (profile.slug) } {
            form data-on:submit=(ASK) {
                input type="hidden" name="ask" value="rename";
                input type="hidden" name="name" value=(profile.name);
                input #{ "name-" (profile.slug) } name="to" value=(profile.name) aria-label="Name";
                button #{ "rename-" (profile.slug) } { "Rename" }
            }
            form.act data-on:submit=(ASK) {
                input type="hidden" name="ask" value=(ask);
                input type="hidden" name="name" value=(profile.name);
                button #{ "act-" (profile.slug) } disabled[!profile.can] {
                    @if profile.running { "Stop" } @else { "Start" }
                }
            }
            span class={ "status " (profile.tone) } { (profile.status) }
            p { (profile.line) }
            @for amiss in &profile.amiss { p.amiss { (amiss) } }
            @for part in &profile.parts {
                form {
                    input type="hidden" name="ask" value="pick";
                    input type="hidden" name="name" value=(profile.name);
                    input type="hidden" name="key" value=(part.key);
                    label {
                        (part.label)
                        select #{ "part-" (profile.slug) "-" (part.key) } name="value" data-on:change=(ASK) {
                            @for choice in &part.choices {
                                option value=(choice.value) selected[choice.chosen] { (choice.label) }
                            }
                        }
                    }
                }
            }
        }
    }
}

/// What a form asks. Answered with nothing: what comes of it reaches
/// the page by its stream, as every change does.
async fn ask(State(hub): State<Hub>, Form(asked): Form<Asked>) -> StatusCode {
    hub.ask(asked);
    StatusCode::NO_CONTENT
}

/// A page's stream: its `<main>` now, and again each time it changes.
async fn live(
    State(hub): State<Hub>,
    Path(page): Path<Page>,
) -> Sse<impl Stream<Item = Result<Event, Infallible>>> {
    let mut changes = hub.changes();
    changes.mark_changed();
    let here = PatchSignals::new(json!({ "_gone": false }).to_string()).write_as_axum_sse_event();
    let pages = stream::unfold((hub, changes), move |(hub, mut changes)| async move {
        changes.changed().await.ok()?;
        let patch = PatchElements::new(body(&hub, page).into_string());
        Some((Ok(patch.write_as_axum_sse_event()), (hub, changes)))
    });
    Sse::new(stream::once(async { Ok(here) }).chain(pages)).keep_alive(KeepAlive::default())
}

/// A pad's state, for its card, as a signal patched at each change.
async fn pad(
    State(hub): State<Hub>,
    Path(slug): Path<String>,
) -> Sse<impl Stream<Item = Result<Event, Infallible>>> {
    let mirror = hub.pad_of(&slug).map(|pad| hub.mirror(&pad));
    Sse::new(stream::unfold(
        (mirror, slug),
        |(mirror, slug)| async move {
            let mut mirror = mirror?;
            let state = loop {
                mirror.wait_changed().await;
                if let Some(state) = mirror.latest() {
                    break state;
                }
            };
            let signals = json!({ "_pads": { slug.as_str(): state } }).to_string();
            let patch = PatchSignals::new(signals).write_as_axum_sse_event();
            Some((Ok(patch), (Some(mirror), slug)))
        },
    ))
    .keep_alive(KeepAlive::default())
}

/// A pad's card, for the page that has no script of ours: the card
/// drawn again at each change of the pad's state, and morphed in.
async fn card(
    State(hub): State<Hub>,
    Path(slug): Path<String>,
) -> Sse<impl Stream<Item = Result<Event, Infallible>>> {
    let mirror = hub.pad_of(&slug).map(|pad| hub.mirror(&pad));
    Sse::new(stream::unfold(
        (mirror, slug),
        |(mirror, slug)| async move {
            let mut mirror = mirror?;
            mirror.wait_changed().await;
            let card = drawn(&slug, mirror.latest().as_ref()).into_string();
            let patch = PatchElements::new(card).write_as_axum_sse_event();
            Some((Ok(patch), (Some(mirror), slug)))
        },
    ))
    .keep_alive(KeepAlive::default())
}
