//! What the four programs share, so that each is only its page and its
//! wiring: the client on the daemon's socket, the screen's values from
//! the interface model (`ctrlassist::interface`), what a pick asks, the
//! guard on the port, and the files a page loads.
//!
//! Nothing here makes HTML.

use std::sync::{Arc, Mutex};

use axum::extract::{Path, Request as HttpRequest};
use axum::http::{HeaderMap, StatusCode, header};
use axum::middleware::Next;
use axum::response::{IntoResponse, Response};
use ctrlassist::form::{self, Kind};
use ctrlassist::interface::{self, Asking, Outcome, Request, Status, Tone};
use ctrlassist::{DaemonClient, PadMirror, Snapshot, StateWatcher, StateWatcherConfig, binding};
use tokio::sync::{mpsc, watch};

/// Loopback, on a port that can be bookmarked.
pub const ADDRESS: &str = "127.0.0.1:7878";

/// The only names the page is served under: a request for any other
/// host, or from a page of any other origin, is refused, so that a
/// script on some other site can't drive this one.
const HOSTS: [&str; 2] = ["127.0.0.1:7878", "localhost:7878"];

/// Refuses a request not made to this address, or made by a page from
/// another origin.
pub async fn only_this_origin(request: HttpRequest, next: Next) -> Response {
    if is_this_origin(request.headers()) {
        next.run(request).await
    } else {
        StatusCode::FORBIDDEN.into_response()
    }
}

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

/// A file a page loads: the style, the pad card's script, a program's
/// own script, and the libraries carried in `vendor/`.
pub async fn asset(Path(name): Path<String>) -> Response {
    let (kind, body) = match name.as_str() {
        "style.css" => ("text/css", include_str!("../../assets/style.css")),
        "pad.js" => ("text/javascript", include_str!("../../assets/pad.js")),
        "own.js" => ("text/javascript", include_str!("../../assets/own.js")),
        "beside-htmx.js" => (
            "text/javascript",
            include_str!("../../assets/beside-htmx.js"),
        ),
        "idiomorph.min.js" => (
            "text/javascript",
            include_str!("../../vendor/idiomorph.min.js"),
        ),
        "htmx.min.js" => ("text/javascript", include_str!("../../vendor/htmx.min.js")),
        "hx-ws.min.js" => ("text/javascript", include_str!("../../vendor/hx-ws.min.js")),
        "datastar.js" => ("text/javascript", include_str!("../../vendor/datastar.js")),
        _ => return StatusCode::NOT_FOUND.into_response(),
    };
    ([(header::CONTENT_TYPE, kind)], body).into_response()
}

/// One of the two pages.
#[derive(Clone, Copy, PartialEq, Eq, serde::Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Page {
    Profiles,
    Pads,
}

/// What a page shows, as the interface model says it.
pub struct Screen {
    /// The daemon's health.
    pub health: String,
    /// What was said of the last thing asked.
    pub said: Option<String>,
    pub profiles: Vec<ProfileRow>,
    pub pads: Vec<PadRow>,
}

pub struct ProfileRow {
    pub name: String,
    /// The name made fit for an element's id.
    pub slug: String,
    pub status: String,
    pub tone: &'static str,
    pub line: String,
    pub amiss: Vec<String>,
    /// Whether a setup runs it, so that the button stops it.
    pub running: bool,
    /// Whether the button can be pressed.
    pub can: bool,
    /// Its parts, each a pad to choose. Empty for a profile a form
    /// can't show.
    pub parts: Vec<PartField>,
}

pub struct PartField {
    pub key: String,
    pub label: String,
    pub choices: Vec<PadChoice>,
}

pub struct PadChoice {
    pub value: String,
    pub label: String,
    pub chosen: bool,
}

pub struct PadRow {
    pub id: String,
    pub slug: String,
    pub label: String,
    /// The profile whose setup has it, whose state the card draws.
    pub setup: Option<String>,
}

/// What a browser asks for, however its page sends it.
#[derive(serde::Deserialize)]
pub struct Asked {
    pub ask: String,
    pub name: String,
    /// A new name, for a rename.
    #[serde(default)]
    pub to: String,
    /// A part's key, for a pick.
    #[serde(default)]
    pub key: String,
    /// The pad picked.
    #[serde(default)]
    pub value: String,
}

/// The one client every browser's page is drawn from.
#[derive(Clone)]
pub struct Hub {
    daemon: DaemonClient,
    change: Arc<watch::Sender<u64>>,
    asked: mpsc::UnboundedSender<Request>,
    said: Arc<Mutex<Option<String>>>,
}

impl Hub {
    /// Connects to the daemon on the user's socket and follows it.
    pub fn connect() -> Result<Self, Box<dyn std::error::Error>> {
        let socket = ctrlassist::default_socket_path()?;
        let daemon = DaemonClient::connect(&socket)?;
        let change = Arc::new(watch::Sender::new(0));
        let (asked, asking) = mpsc::unbounded_channel();
        let said = Arc::new(Mutex::new(None));
        tokio::spawn(follow(daemon.clone(), change.clone(), asking, said.clone()));
        Ok(Self {
            daemon,
            change,
            asked,
            said,
        })
    }

    /// Changes each time a page may show something else.
    pub fn changes(&self) -> watch::Receiver<u64> {
        self.change.subscribe()
    }

    /// A pad's state, for as long as it is kept.
    pub fn mirror(&self, pad: &str) -> PadMirror {
        self.daemon.mirror_pad(pad)
    }

    /// The pad a slug stands for.
    pub fn pad_of(&self, slug: &str) -> Option<String> {
        let snapshot = self.daemon.snapshot();
        snapshot
            .pads
            .iter()
            .find(|pad| self::slug(&pad.id) == slug)
            .map(|pad| pad.id.clone())
    }

    /// Asks the daemon for what a browser asked, in its turn. What
    /// can't be asked is said on the page.
    pub fn ask(&self, asked: Asked) {
        let snapshot = self.daemon.snapshot();
        let request = match asked.ask.as_str() {
            "start" => Ok(Some(Request::Start(asked.name))),
            "stop" => Ok(Some(Request::Stop(asked.name))),
            "rename" => rename(&snapshot, &asked.name, asked.to.trim()),
            "pick" => pick(&snapshot, &asked.name, &asked.key, &asked.value),
            _ => return,
        };
        match request {
            Ok(Some(request)) => {
                let _ = self.asked.send(request);
            }
            Ok(None) => {}
            Err(why) => {
                *self.said.lock().expect("nothing panics holding it") = Some(why);
                self.change.send_modify(|count| *count += 1);
            }
        }
    }

    /// What the pages show now.
    pub fn screen(&self) -> Screen {
        let daemon = &self.daemon;
        let health = interface::health(
            interface::Presence::read(daemon.is_presence_known(), daemon.is_available()),
            daemon.service_info().map(|info| info.version).as_deref(),
        );
        let snapshot = daemon.snapshot();
        Screen {
            health: format!("{health:?}"),
            said: self.said.lock().expect("nothing panics holding it").clone(),
            profiles: interface::listed_profiles(&snapshot.profiles, &snapshot.setups, [])
                .into_iter()
                .map(|name| profile_row(&snapshot, name))
                .collect(),
            pads: interface::listed_pads(&snapshot.pads)
                .into_iter()
                .map(|pad| PadRow {
                    id: pad.id.clone(),
                    slug: slug(&pad.id),
                    label: interface::pad_value(pad),
                    setup: pad.setup.clone(),
                })
                .collect(),
        }
    }
}

/// A name made fit for an element's id and a path: its letters and
/// digits kept, every other byte written as hex.
pub fn slug(name: &str) -> String {
    let mut slug = String::from("x");
    for byte in name.bytes() {
        if byte.is_ascii_alphanumeric() {
            slug.push(char::from(byte));
        } else {
            slug.push_str(&format!("_{byte:02x}"));
        }
    }
    slug
}

fn rename(snapshot: &Snapshot, from: &str, to: &str) -> Result<Option<Request>, String> {
    if to.is_empty() || to == from {
        return Ok(None);
    }
    if snapshot.profiles.iter().any(|profile| profile.name == to) {
        return Err(format!("There is a profile named {to} already"));
    }
    let Some(profile) = snapshot
        .profiles
        .iter()
        .find(|profile| profile.name == from)
    else {
        return Ok(None);
    };
    Ok(Some(Request::Rename {
        from: from.to_string(),
        to: to.to_string(),
        toml: profile.toml.clone(),
    }))
}

/// A pad picked for one part moves the parts that had it, as the
/// window's form, the terminal interface and the tray's menu do.
fn pick(
    snapshot: &Snapshot,
    name: &str,
    key: &str,
    value: &str,
) -> Result<Option<Request>, String> {
    let fields = snapshot.preset_form.fields();
    let Some(profile) = snapshot
        .profiles
        .iter()
        .find(|profile| profile.name == name)
    else {
        return Ok(None);
    };
    let Some(mut values) = form::from_toml(fields, &profile.toml) else {
        return Ok(None);
    };
    let (pads, setups) = (&snapshot.pads, &snapshot.setups);
    binding::pick(pads, setups, fields, name, &mut values, key, value);
    let identify = binding::picked_pad(pads, fields, key, value).map(|pad| pad.id.clone());
    Ok(Some(Request::Put {
        name: name.to_string(),
        toml: form::to_toml(fields, &values),
        identify,
    }))
}

fn profile_row(snapshot: &Snapshot, name: &str) -> ProfileRow {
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
    let audio = snapshot.daemon.as_ref().map(|daemon| &daemon.audio);
    ProfileRow {
        name: name.to_string(),
        slug: slug(name),
        status: status.word(),
        tone: match status.tone() {
            Tone::Success => "success",
            Tone::Warn => "warn",
            Tone::Danger => "danger",
            Tone::Info => "info",
            Tone::Neutral => "neutral",
        },
        line: match setup {
            Some(setup) => interface::setup_line(setup),
            None => interface::profile_line(status),
        },
        amiss: setup
            .map(|setup| interface::amiss(setup, &snapshot.pads, audio))
            .unwrap_or_default()
            .iter()
            .map(interface::Amiss::line)
            .collect(),
        running: status.has_setup(),
        can: status.has_setup() || matches!(status, Status::Ready | Status::Waiting),
        parts: profile
            .map(|profile| parts(snapshot, &profile.toml))
            .unwrap_or_default(),
    }
}

/// A profile's parts, each with the pads it could be given: the known
/// pads in the order every interface lists them, after "Not chosen".
fn parts(snapshot: &Snapshot, toml: &str) -> Vec<PartField> {
    let fields = snapshot.preset_form.fields();
    let Some(values) = form::from_toml(fields, toml) else {
        return Vec::new();
    };
    let preset = values.get(form::PRESET).cloned().unwrap_or_default();
    fields
        .iter()
        .filter(|field| field.kind == Kind::Pad && field.applies_to(&preset))
        .map(|field| {
            let value = values.get(&field.key).cloned().unwrap_or_default();
            let named = binding::pad_named(&value, &snapshot.pads).map(|pad| pad.id.as_str());
            let mut choices = vec![PadChoice {
                value: String::new(),
                label: interface::field_value(field, "", &snapshot.pads, None),
                chosen: value.is_empty(),
            }];
            // A part that names a model, or a pad the daemon doesn't
            // know, stands at a value no known pad is.
            if !value.is_empty() && named.is_none() {
                choices.push(PadChoice {
                    label: interface::field_value(field, &value, &snapshot.pads, None),
                    value: value.clone(),
                    chosen: true,
                });
            }
            choices.extend(
                interface::listed_pads(&snapshot.pads)
                    .into_iter()
                    .map(|pad| PadChoice {
                        value: pad.id.clone(),
                        label: interface::pad_value(pad),
                        chosen: named == Some(pad.id.as_str()),
                    }),
            );
            PartField {
                key: field.key.clone(),
                label: field.label.clone(),
                choices,
            }
        })
        .collect()
}

/// Follows the daemon and what the browsers ask: the pages are made
/// again at each change, and each request is asked in its turn.
async fn follow(
    daemon: DaemonClient,
    change: Arc<watch::Sender<u64>>,
    mut asked: mpsc::UnboundedReceiver<Request>,
    said: Arc<Mutex<Option<String>>>,
) {
    let mut watcher = StateWatcher::new(&daemon, None, StateWatcherConfig::default());
    let mut asking: Asking<(Request, Outcome)> = Asking::new();
    let perform = |request: Request| {
        let daemon = daemon.clone();
        async move {
            let outcome = interface::perform(&daemon, &request).await;
            (request, outcome)
        }
    };
    loop {
        change.send_modify(|count| *count += 1);
        tokio::select! {
            event = watcher.next() => if event.is_none() { return },
            request = asked.recv() => match request {
                Some(request) => {
                    asking.ask(request, perform);
                }
                None => return,
            },
            answered = asking.answered(perform), if !asking.is_idle() => {
                // A start that a stop was sent past is refused, as the
                // stop asked, and nothing is said of it.
                if let Some(answered) = answered
                    && let Some((request, outcome)) = answered.came
                {
                    *said.lock().expect("nothing panics holding it") =
                        interface::notice(&request, &outcome)
                            .filter(|_| !answered.stopped)
                            .map(|notice| notice.line());
                }
            }
        }
    }
}
