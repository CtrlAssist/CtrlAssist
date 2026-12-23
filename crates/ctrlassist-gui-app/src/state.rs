//! The daemon's state as the window shows it: read from the SDK's
//! mirror into one [`Snapshot`], and put on the window from that.
//!
//! The window renders level-triggered. The watch loop drains each burst
//! of the mirror's events and reads everything once, so it never needs
//! to know what an event changed, and an event that was dropped costs
//! nothing: the next one reads the same whole.

use ctrlassist::form::Field;
use ctrlassist::{
    Audio, DaemonClient, Hiding, NotificationSettings, Pad, Profile, Setup, StateWatcher,
    StateWatcherConfig, TrayClient,
};
use ctrlassist_protocol::{VERSION, compatible};
use gettextrs::gettext;
use slint::{ComponentHandle, SharedString};
use tracing::{debug, warn};

use crate::toast::show_toast;
use crate::{AppWindow, ErrorState, Errors, ServiceHealth, on_ui};

/// Whether a service runs, as far as its client can tell.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Presence {
    /// The client hasn't found out yet: it reads as not available
    /// before it has looked.
    Unknown,
    /// Not running.
    #[default]
    Away,
    /// Its liveliness token is up.
    Up,
}

impl Presence {
    /// A client's reading. Read `known` before `available`: a service
    /// found between the two reads then reads as up.
    #[must_use]
    pub const fn read(known: bool, available: bool) -> Self {
        match (available, known) {
            (true, _) => Self::Up,
            (false, true) => Self::Away,
            (false, false) => Self::Unknown,
        }
    }

    /// Whether the service is there.
    #[must_use]
    pub fn is_up(self) -> bool {
        self == Self::Up
    }

    /// Whether what the service publishes isn't known yet: it hasn't
    /// been found yet, or it is up and `hydrated` says not all of it
    /// has arrived.
    #[must_use]
    pub const fn is_loading(self, hydrated: bool) -> bool {
        match self {
            Self::Unknown => true,
            Self::Up => !hydrated,
            Self::Away => false,
        }
    }
}

/// What the window shows of the daemon, read at one moment.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Snapshot {
    /// Whether the daemon is there.
    pub presence: Presence,
    /// All it publishes has arrived, so an empty list means empty.
    pub hydrated: bool,
    /// Its release, once it has said.
    pub version: Option<String>,
    /// How the daemon hides setups' pads: by the hiding service, only
    /// grabbed, or not known while it is still looking for the service;
    /// unknown until the daemon's own state has arrived.
    pub hiding: Option<Hiding>,
    /// The hiding service's release, as the daemon passes it on; none
    /// with no service.
    pub hider: Option<String>,
    /// Where it keeps the user's files, when it says.
    pub config: String,
    /// Whether its input thread has real-time scheduling.
    pub realtime: bool,
    /// How the setups' audio is, once it has said.
    pub audio: Option<Audio>,
    /// Whether a tray is there, serving its settings through the daemon.
    /// Away for a window with no client for one.
    pub tray_presence: Presence,
    /// The tray's release, once it has said.
    pub tray: Option<String>,
    /// The file the tray keeps its settings in, once it has said.
    pub tray_config: String,
    /// The tray's notification switches, once it has published them.
    pub notifications: Option<NotificationSettings>,
    /// The pads it knows.
    pub pads: Vec<Pad>,
    /// The setups that exist.
    pub setups: Vec<Setup>,
    /// The profiles it keeps.
    pub profiles: Vec<Profile>,
    /// What a virtual pad can present itself as.
    pub identities: Vec<ctrlassist::Identity>,
    /// A preset's fields, as it serves them; empty until it has.
    pub fields: Vec<Field>,
}

impl Snapshot {
    /// Reads the mirrors: the daemon's, and the tray's when the window
    /// follows one.
    #[must_use]
    pub fn read(daemon: &DaemonClient, tray: Option<&TrayClient>) -> Self {
        // Known first, so that the two reads agree.
        let known = daemon.is_presence_known();
        let presence = Presence::read(known, daemon.is_available());
        let tray_presence = tray.map_or(Presence::Away, |tray| {
            let known = tray.is_presence_known();
            Presence::read(known, tray.is_available())
        });
        let state = daemon.daemon_state().ok().flatten();
        Self {
            presence,
            hydrated: daemon.is_hydrated(),
            version: daemon.service_info().map(|info| info.version),
            hiding: state.as_ref().map(|state| state.hiding),
            hider: state.as_ref().and_then(|state| state.hider_version.clone()),
            config: state
                .as_ref()
                .map(|state| state.config.clone())
                .unwrap_or_default(),
            realtime: state.as_ref().is_some_and(|state| state.realtime),
            audio: state.as_ref().map(|state| state.audio.clone()),
            tray_presence,
            tray: tray
                .and_then(TrayClient::service_info)
                .map(|info| info.version),
            tray_config: tray
                .and_then(TrayClient::service_info)
                .map(|info| info.config)
                .unwrap_or_default(),
            notifications: tray.and_then(TrayClient::notification_settings),
            pads: daemon.list_pads().unwrap_or_default(),
            setups: daemon.list_setups().unwrap_or_default(),
            profiles: daemon.list_profiles().unwrap_or_default(),
            identities: daemon.list_identities().unwrap_or_default(),
            fields: Vec::new(),
        }
    }

    /// The daemon's health: whether it runs, and whether this window
    /// can talk to it; being looked for until that is known.
    #[must_use]
    pub fn daemon_health(&self) -> ServiceHealth {
        health(self.presence, self.version.as_deref())
    }

    /// The hiding service's health, as the daemon finds it: absent with
    /// no daemon to ask, while the daemon hasn't said, and where pads
    /// are only grabbed; being looked for while the daemon is, and while
    /// the daemon, just started, is still looking for it; and judged by
    /// its release where it says one.
    #[must_use]
    pub fn hider_health(&self) -> ServiceHealth {
        match (self.presence, self.hiding) {
            (Presence::Up, Some(Hiding::Service)) => health(Presence::Up, self.hider.as_deref()),
            (Presence::Unknown, _) | (Presence::Up, Some(Hiding::Looking)) => {
                ServiceHealth::Looking
            }
            (Presence::Up, Some(Hiding::Grab) | None) | (Presence::Away, _) => {
                ServiceHealth::Offline
            }
            // A mechanism from a later release, which this window can't
            // tell the service's health by. The protocol marks the enum
            // non-exhaustive, so this arm can't be left out.
            (Presence::Up, Some(_)) => ServiceHealth::Offline,
        }
    }

    /// The tray's health. A tray is seen through the daemon, so it is
    /// absent with no daemon running.
    #[must_use]
    pub fn tray_health(&self) -> ServiceHealth {
        health(self.tray_presence, self.tray.as_deref())
    }

    /// Puts the snapshot on the window. A service whose presence its
    /// client doesn't know yet is loading, never offline.
    pub fn show(&self, app: &AppWindow) {
        app.set_daemon_available(self.presence.is_up());
        app.set_daemon_loading(self.presence.is_loading(self.hydrated));
        app.set_daemon_health(self.daemon_health());
        app.set_hider_health(self.hider_health());
        app.set_hider_version(SharedString::from(self.hider.clone().unwrap_or_default()));
        app.set_daemon_version(SharedString::from(self.version.clone().unwrap_or_default()));
        app.set_daemon_config(SharedString::from(self.config.as_str()));
        app.set_daemon_realtime(self.realtime);
        app.set_tray_health(self.tray_health());
        app.set_tray_version(SharedString::from(self.tray.clone().unwrap_or_default()));
        let tray = app.global::<crate::Tray>();
        tray.set_available(self.tray_presence.is_up());
        tray.set_loading(self.tray_presence == Presence::Unknown);
        // With no tray the pane goes on showing what was last known.
        if let Some(settings) = self.notifications {
            tray.set_notifications(crate::settings::shown(settings));
        }
        if !self.tray_config.is_empty() {
            tray.set_config_path(SharedString::from(self.tray_config.as_str()));
        }
        crate::about::refresh(app);
        crate::pads::show(
            app,
            crate::pads::rows(&self.pads, &self.setups, &self.profiles, &self.identities),
        );
        crate::setups::show(
            app,
            crate::setups::rows(
                &self.setups,
                &self
                    .profiles
                    .iter()
                    .map(|profile| profile.name.clone())
                    .collect::<Vec<_>>(),
            ),
        );
        crate::profiles::show(
            app,
            crate::profiles::Known {
                profiles: self.profiles.clone(),
                setups: self.setups.clone(),
                pads: self.pads.clone(),
                fields: self.fields.clone(),
                audio: self.audio.clone(),
                hiding: self.hiding,
            },
        );
        let banner = match (&self.version, self.daemon_health()) {
            (Some(theirs), ServiceHealth::Incompatible) => ErrorState {
                kind: SharedString::from("version"),
                tone: SharedString::from("error"),
                title: SharedString::from(gettext("The daemon is on another release")),
                message: SharedString::from(
                    gettext("This window is {0} and the daemon is {1}, so nothing here can reach it. Restart the daemon, or this window, after an upgrade.")
                        .replace("{0}", VERSION)
                        .replace("{1}", theirs),
                ),
                action_label: SharedString::default(),
            },
            _ => ErrorState::default(),
        };
        app.global::<Errors>().set_version(banner);
    }
}

/// A service's health from whether it runs and the release it reports:
/// being looked for until its client knows whether it runs, then
/// unusable on another release line, usable with a note on another
/// patch release, and taken as fine until it has said.
#[must_use]
pub fn health(presence: Presence, version: Option<&str>) -> ServiceHealth {
    match (presence, version) {
        (Presence::Unknown, _) => ServiceHealth::Looking,
        (Presence::Away, _) => ServiceHealth::Offline,
        (Presence::Up, None) => ServiceHealth::Ok,
        (Presence::Up, Some(theirs)) if !compatible(VERSION, theirs) => ServiceHealth::Incompatible,
        (Presence::Up, Some(theirs)) if theirs != VERSION => ServiceHealth::Skew,
        (Presence::Up, Some(_)) => ServiceHealth::Ok,
    }
}

/// Follows the daemon, and the tray when there is a client for it, for
/// as long as the window lives, showing each change.
pub(crate) async fn follow(
    daemon: DaemonClient,
    tray: Option<TrayClient>,
    app: slint::Weak<AppWindow>,
) {
    watch(daemon, tray, move |snapshot| {
        on_ui(&app, move |app| snapshot.show(&app));
    })
    .await;
}

/// Reads the clients' mirrors for as long as they live, handing `show`
/// each snapshot that differs from the last: one read per drained burst
/// of events, and one when each service's presence becomes known.
pub async fn watch(daemon: DaemonClient, tray: Option<TrayClient>, mut show: impl FnMut(Snapshot)) {
    let mut watcher = StateWatcher::new(&daemon, tray.as_ref(), StateWatcherConfig::default());
    let mut shown = None;
    // A preset's fields, asked once of each daemon that comes.
    let mut fields: Vec<Field> = Vec::new();
    // The answer that a service isn't there comes with no event, and
    // the window shows that service as loading until it does.
    let mut daemon_answer = std::pin::pin!(daemon.presence_known());
    let mut tray_answer = std::pin::pin!(async {
        match &tray {
            Some(tray) => tray.presence_known().await,
            None => std::future::pending().await,
        }
    });
    let (mut daemon_asked, mut tray_asked) = (true, true);
    loop {
        // One read for a burst of events.
        while watcher.try_next().is_some() {}
        let mut snapshot = Snapshot::read(&daemon, tray.as_ref());
        if !snapshot.presence.is_up() {
            fields.clear();
        } else if fields.is_empty() {
            match daemon.preset_form().await {
                Ok(served) => fields = served,
                Err(error) => warn!(%error, "the daemon didn't say what a preset's fields are"),
            }
        }
        snapshot.fields.clone_from(&fields);
        if shown.as_ref() != Some(&snapshot) {
            debug!(?snapshot, "the daemon's state changed");
            shown = Some(snapshot.clone());
            show(snapshot);
        }
        tokio::select! {
            event = watcher.next() => {
                if event.is_none() {
                    return;
                }
            }
            () = &mut daemon_answer, if daemon_asked => daemon_asked = false,
            () = &mut tray_answer, if tray_asked => tray_asked = false,
        }
    }
}

/// What a reload found, in a line for the toast.
#[must_use]
pub fn reload_summary(reloaded: &ctrlassist::Reloaded) -> String {
    let read = reloaded.changed.len();
    let gone = reloaded.removed.len();
    if read == 0 && gone == 0 {
        return gettext("Nothing changed on disk");
    }
    let mut parts = Vec::new();
    if read > 0 {
        parts.push(gettext("{0} read again").replace("{0}", &read.to_string()));
    }
    if gone > 0 {
        parts.push(gettext("{0} gone").replace("{0}", &gone.to_string()));
    }
    if !reloaded.updating.is_empty() {
        parts.push(
            gettext("{0} running updated").replace("{0}", &reloaded.updating.len().to_string()),
        );
    }
    gettext("Profiles: {0}").replace("{0}", &parts.join(", "))
}

/// The reload banner for profiles a reload found wrong, one per line as
/// the daemon reports them; empty when none is.
#[must_use]
pub fn reload_banner(reloaded: &ctrlassist::Reloaded) -> ErrorState {
    let lines: Vec<String> = reloaded
        .wrong
        .iter()
        .filter_map(|profile| {
            let problem = profile.problem.as_ref()?;
            Some(format!("{}.toml: {problem}", profile.name))
        })
        .collect();
    if lines.is_empty() {
        return ErrorState::default();
    }
    ErrorState {
        kind: SharedString::from("reload"),
        tone: SharedString::from("error"),
        title: SharedString::from(gettext("Some profiles can't be run as they are")),
        message: SharedString::from(lines.join("\n")),
        action_label: SharedString::default(),
    }
}

/// The sidebar's Reload: asks the daemon, then says what it found.
pub(crate) fn wire_reload(app: &AppWindow, daemon: &DaemonClient, tray: Option<&TrayClient>) {
    let weak = app.as_weak();
    let daemon = daemon.clone();
    let tray = tray.cloned();
    app.global::<crate::Daemon>().on_reload_config(move || {
        let (weak, daemon, tray) = (weak.clone(), daemon.clone(), tray.clone());
        tokio::spawn(async move {
            // The tray's file too, where a tray is there to reread it.
            let tray = match tray.filter(TrayClient::is_available) {
                Some(tray) => Some(tray.reload_config().await),
                None => None,
            };
            match daemon.reload().await {
                Ok(reloaded) => {
                    let mut summary = reload_summary(&reloaded);
                    if matches!(tray, Some(Ok(report)) if report.changed) {
                        summary =
                            gettext("{0}; the tray's settings read again").replace("{0}", &summary);
                    }
                    show_toast(weak.clone(), &summary);
                    let mut banner = reload_banner(&reloaded);
                    // A profile that is wrong is said first; the tray's
                    // file is said when nothing else is.
                    if banner == ErrorState::default()
                        && let Some(Err(error)) = &tray
                    {
                        warn!(%error, "the tray couldn't reread its settings");
                        banner = ErrorState {
                            kind: SharedString::from("reload"),
                            tone: SharedString::from("warn"),
                            title: SharedString::from(gettext(
                                "The tray couldn't reread its settings",
                            )),
                            message: SharedString::from(error.to_string()),
                            action_label: SharedString::default(),
                        };
                    }
                    on_ui(&weak, move |app| app.global::<Errors>().set_reload(banner));
                }
                Err(error) => {
                    warn!(%error, "the reload failed");
                    let banner = ErrorState {
                        kind: SharedString::from("reload"),
                        tone: SharedString::from("error"),
                        title: SharedString::from(gettext("The daemon couldn't reload")),
                        message: SharedString::from(error.to_string()),
                        action_label: SharedString::default(),
                    };
                    on_ui(&weak, move |app| app.global::<Errors>().set_reload(banner));
                }
            }
        });
    });
}

/// With no daemon on `socket`, asks the session bus for one, and then
/// for a tray where there is none: each once, as the window opens, so a
/// tray that goes while the window is open stays gone until the next.
/// The session keeps dialing and finds both. A tray that was up and
/// waiting for a daemon holds its name, and the bus starts no second.
/// Returns whether a daemon, and a tray, then holds its name.
pub async fn ask_for_services(
    daemon: DaemonClient,
    tray: Option<TrayClient>,
    socket: std::path::PathBuf,
) -> (bool, bool) {
    use ctrlassist_daemon::{appimage, bus};
    // From an AppImage, what the bus starts either by, and the tray the
    // window: written though both are up, for when they are next started.
    appimage::prepare(&socket).await;
    let no_daemon = async {
        daemon.presence_known().await;
        !daemon.is_available()
    };
    let daemon_held =
        bus::ask_where_absent(ctrlassist_protocol::DAEMON_BUS_NAME, &socket, no_daemon).await;
    let Some(tray) = tray else {
        return (daemon_held, false);
    };
    let no_tray = async {
        tray.presence_known().await;
        !tray.is_available()
    };
    let tray_held =
        bus::ask_where_absent(ctrlassist_protocol::TRAY_BUS_NAME, &socket, no_tray).await;
    (daemon_held, tray_held)
}
