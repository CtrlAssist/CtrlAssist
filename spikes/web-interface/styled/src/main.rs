//! The page of HTML at its best: maud, Datastar and each card drawn
//! here, as `datastar`'s third page is, in the settings window's look.
//!
//! Its three columns are the window's: a rail, a list, and what is
//! picked from the list. What is picked is in the address, so each row
//! is a link and the browser's Back goes where it was. The colors are
//! the window's theme and the icons the desktop's, each an `<img>` this
//! finds as the window does. No script of ours.

use std::convert::Infallible;

use axum::extract::{Path, Query, State};
use axum::http::StatusCode;
use axum::response::Html;
use axum::response::sse::{Event, KeepAlive, Sse};
use axum::routing::{get, post};
use axum::{Form, Router, middleware};
use datastar::prelude::{PatchElements, PatchSignals};
use futures_util::stream::{self, Stream, StreamExt};
use maud::{DOCTYPE, Html as Markup, html};
use serde_json::json;
use web_spike_common::{ADDRESS, Asked, Hub, PadRow, ProfileRow, Screen};

/// What a form does when it is sent, and a list when it is changed.
const ASK: &str = "@post('/ask', {contentType: 'form'})";

#[derive(Clone, Copy, PartialEq, Eq, serde::Deserialize)]
#[serde(rename_all = "lowercase")]
enum Pane {
    Profiles,
    Pads,
}

/// A pane and what is picked in it, as a page's address and its
/// stream's say them.
#[derive(Clone, serde::Deserialize)]
struct Shown {
    pane: Pane,
    /// The slug of the profile or the pad picked.
    at: Option<String>,
}

#[tokio::main(flavor = "multi_thread")]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    let page = |pane: Pane| {
        move |State(hub): State<Hub>, at: Option<Path<String>>| async move {
            whole(
                &hub,
                &Shown {
                    pane,
                    at: at.map(|Path(at)| at),
                },
            )
        }
    };
    let app = Router::new()
        .route("/", get(page(Pane::Profiles)))
        .route("/profiles/{at}", get(page(Pane::Profiles)))
        .route("/pads", get(page(Pane::Pads)))
        .route("/pads/{at}", get(page(Pane::Pads)))
        .route("/live", get(live))
        .route("/ask", post(ask))
        .route("/card/{slug}", get(card))
        .route("/icon/{form}/{names}", get(web_spike_common::icon))
        .route("/assets/{name}", get(web_spike_common::asset))
        .layer(middleware::from_fn(web_spike_common::only_this_origin))
        .with_state(Hub::connect()?);
    let listener = tokio::net::TcpListener::bind(ADDRESS).await?;
    axum::serve(listener, app).await?;
    Ok(())
}

/// An icon of the desktop's theme, by the names the window asks for.
fn icon(names: &str) -> Markup {
    html! { img src={ "/icon/symbolic/" (names) } alt=""; }
}

const PADS_ICON: &str = "applications-games,input-gaming,input-gamepad";
const PROFILES_ICON: &str = "view-list-details,document-properties,text-x-generic";

/// A whole page, as a browser first asks for it.
fn whole(hub: &Hub, shown: &Shown) -> Html<String> {
    let pane = match shown.pane {
        Pane::Profiles => "profiles",
        Pane::Pads => "pads",
    };
    // A slug is letters, digits and underscores, so it can stand in an
    // expression where a name couldn't; one that isn't is left out.
    let at = shown.at.as_deref().filter(|at| is_slug(at));
    let stream = match at {
        Some(at) => format!("/live?pane={pane}&at={at}"),
        None => format!("/live?pane={pane}"),
    };
    Html(
        html! {
            (DOCTYPE)
            html lang="en" {
                meta charset="utf-8";
                meta name="viewport" content="width=device-width, initial-scale=1";
                title { "CtrlAssist" }
                link rel="stylesheet" href="/assets/window.css";
                script type="module" src="/assets/datastar.js" {}
                body data-signals:_gone="false"
                    data-on:datastar-fetch="evt.detail.type === 'retrying' && ($_gone = true)"
                    data-init={ "@get('" (stream) "', {retryMaxCount: Infinity, retryMaxWait: 2000})" } {
                    (window(hub, shown))
                }
            }
        }
        .into_string(),
    )
}

fn is_slug(text: &str) -> bool {
    text.bytes()
        .all(|byte| byte.is_ascii_alphanumeric() || byte == b'_')
}

/// The three columns, and what is sent at each change.
fn window(hub: &Hub, shown: &Shown) -> Markup {
    let screen = hub.screen();
    let on = |pane: Pane| (shown.pane == pane).then_some("page");
    let at = shown.at.as_deref();
    html! {
        div #window {
            nav.rail {
                h1 { "CtrlAssist" }
                a href="/pads" aria-current=[on(Pane::Pads)] { (icon(PADS_ICON)) "Pads" }
                a href="/" aria-current=[on(Pane::Profiles)] { (icon(PROFILES_ICON)) "Profiles" }
                div.running {
                    @for profile in screen.profiles.iter().filter(|profile| profile.running) {
                        a href={ "/profiles/" (profile.slug) } { (profile.name) }
                    }
                }
                p.foot {
                    span class=(health_tone(&screen.health)) { span.dot { "Daemon" } }
                }
            }
            @match shown.pane {
                Pane::Profiles => {
                    (profile_list(&screen, at))
                    div.detail {
                        (said(&screen))
                        @match screen.profiles.iter().find(|profile| Some(profile.slug.as_str()) == at) {
                            Some(profile) => (profile_detail(profile)),
                            None => p.empty { "Pick a profile to see what it does and what has it." },
                        }
                    }
                },
                Pane::Pads => {
                    (pad_list(&screen, at))
                    div.detail {
                        (said(&screen))
                        @match screen.pads.iter().find(|pad| Some(pad.slug.as_str()) == at) {
                            Some(pad) => (pad_detail(hub, pad)),
                            None => p.empty { "Pick a pad to see what it is and what has it." },
                        }
                    }
                },
            }
        }
    }
}

fn health_tone(health: &str) -> &'static str {
    match health {
        "Ok" => "success",
        "Skew" => "warn",
        "Looking" => "neutral",
        _ => "danger",
    }
}

/// What was said of the last thing asked, and that the service is gone.
fn said(screen: &Screen) -> Markup {
    html! {
        p #gone style="display: none" data-show="$_gone" {
            "The connection to CtrlAssist was lost. Trying again…"
        }
        @if let Some(said) = &screen.said {
            p.note role="status" { (said) }
        }
    }
}

fn profile_list(screen: &Screen, at: Option<&str>) -> Markup {
    let running = screen
        .profiles
        .iter()
        .filter(|profile| profile.running)
        .count();
    html! {
        div.list {
            h2 { "Running · " (running) "/" (screen.profiles.len()) }
            @for profile in &screen.profiles {
                a #{ "row-" (profile.slug) } href={ "/profiles/" (profile.slug) }
                    aria-current=[(Some(profile.slug.as_str()) == at).then_some("true")] {
                    span.tile { (icon(PROFILES_ICON)) }
                    b { (profile.name) }
                    small class=(profile.tone) { span.dot { (profile.status) } }
                }
            }
        }
    }
}

fn pad_list(screen: &Screen, at: Option<&str>) -> Markup {
    let connected = screen.pads.iter().filter(|pad| pad.connected).count();
    html! {
        div.list {
            h2 { "Connected · " (connected) "/" (screen.pads.len()) }
            @for pad in &screen.pads {
                a #{ "row-" (pad.slug) } href={ "/pads/" (pad.slug) }
                    aria-current=[(Some(pad.slug.as_str()) == at).then_some("true")] {
                    span.tile { (icon(PADS_ICON)) }
                    b { (pad.label) }
                    small class=(if pad.connected { "success" } else { "neutral" }) {
                        span.dot { @if pad.connected { "Connected" } @else { "Not connected" } }
                    }
                }
            }
        }
    }
}

/// One profile: its status with Start or Stop, a pad to choose for
/// each of its parts, and its name to change.
fn profile_detail(profile: &ProfileRow) -> Markup {
    let ask = if profile.running { "stop" } else { "start" };
    html! {
        header {
            span.tile { (icon(PROFILES_ICON)) }
            h2 { (profile.name) }
            span class={ "chip " (profile.tone) } { (profile.status) }
        }
        section {
            h3 { "Status" }
            div.card {
                form.inline data-on:submit=(ASK) {
                    input type="hidden" name="ask" value=(ask);
                    input type="hidden" name="name" value=(profile.name);
                    button #{ "act-" (profile.slug) } disabled[!profile.can] {
                        @if profile.running {
                            (icon("media-playback-stop")) "Stop"
                        } @else {
                            (icon("media-playback-start")) "Start"
                        }
                    }
                    p { (profile.line) }
                }
                @for amiss in &profile.amiss { p.amiss { (amiss) } }
            }
        }
        @if !profile.parts.is_empty() {
            section {
                h3 { "Inputs" }
                div.card {
                    @for part in &profile.parts {
                        form {
                            input type="hidden" name="ask" value="pick";
                            input type="hidden" name="name" value=(profile.name);
                            input type="hidden" name="key" value=(part.key);
                            label.field {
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
        section {
            h3 { "Profile" }
            div.card {
                form data-on:submit=(ASK) {
                    input type="hidden" name="ask" value="rename";
                    input type="hidden" name="name" value=(profile.name);
                    label.field {
                        "Name"
                        input #{ "name-" (profile.slug) } name="to" value=(profile.name);
                        button #{ "rename-" (profile.slug) } { (icon("document-edit,edit")) "Rename" }
                    }
                }
            }
        }
    }
}

/// One pad: whether it is connected, its card while a setup has it,
/// and which profile's setup that is.
fn pad_detail(hub: &Hub, pad: &PadRow) -> Markup {
    html! {
        header {
            span.tile { (icon(PADS_ICON)) }
            h2 { (pad.label) }
            @if pad.connected {
                span.chip.success { "Connected" }
            } @else {
                span.chip.neutral { "Not connected" }
            }
        }
        section {
            h3 { "Live" }
            div.card {
                @if pad.setup.is_some() {
                    // The stream is opened by what holds the card,
                    // which a patch of the card leaves as it is.
                    div data-init={ "@get('/card/" (pad.slug) "', {requestCancellation: 'cleanup'})" } {
                        (drawn(&pad.slug, hub.mirror(&pad.id).latest().as_ref()))
                    }
                } @else {
                    p { "Start a profile with this pad to see what it does." }
                }
            }
        }
        section {
            h3 { "Profiles" }
            div.card {
                @match &pad.setup {
                    Some(setup) => p { "In " (setup) },
                    None => p { "No running profile has this pad." },
                }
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

/// A pad's card as SVG, as `datastar`'s third page draws it.
fn drawn<S: serde::Serialize>(slug: &str, state: Option<&S>) -> Markup {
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
        svg.pad #{ "card-" (slug) } viewBox="0 0 320 170" width="480" height="255" role="img" {
            @for (x, pulled) in [(40., triggers[0]), (220., triggers[1])] {
                rect.rim x=(x) y="8" width="60" height="8" rx="4" {}
                rect.on x=(x) y="8" width=(60. * pulled) height="8" rx="4" {}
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

/// What a form asks. Answered with nothing: what comes of it reaches
/// the page by its stream, as every change does.
async fn ask(State(hub): State<Hub>, Form(asked): Form<Asked>) -> StatusCode {
    hub.ask(asked);
    StatusCode::NO_CONTENT
}

/// A page's stream: its columns now, and again each time they change.
async fn live(
    State(hub): State<Hub>,
    Query(shown): Query<Shown>,
) -> Sse<impl Stream<Item = Result<Event, Infallible>>> {
    let mut changes = hub.changes();
    changes.mark_changed();
    let here = PatchSignals::new(json!({ "_gone": false }).to_string()).write_as_axum_sse_event();
    let pages = stream::unfold(
        (hub, changes, shown),
        |(hub, mut changes, shown)| async move {
            changes.changed().await.ok()?;
            let patch = PatchElements::new(window(&hub, &shown).into_string());
            Some((Ok(patch.write_as_axum_sse_event()), (hub, changes, shown)))
        },
    );
    Sse::new(stream::once(async { Ok(here) }).chain(pages)).keep_alive(KeepAlive::default())
}

/// A pad's card, drawn again at each change of its state and morphed
/// in.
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
