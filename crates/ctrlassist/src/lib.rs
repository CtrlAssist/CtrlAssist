#![doc = include_str!("../README.md")]
#![warn(missing_docs)]

mod connection;
mod error;
mod handshake;
#[cfg(feature = "interface")]
pub mod interface;
pub mod lanes;
mod lifetime;
mod mirror;
pub mod picks;
mod presence;
mod task;
mod view;

use std::collections::VecDeque;
use std::path::Path;
use std::sync::Arc;
use std::time::Duration;

/// Which pad each part of a profile gets, worked out as the daemon
/// works it out: for a client to show what a start would bind.
pub use ctrlassist_protocol::binding;
/// The daemon's default socket path, in the user's runtime directory,
/// and the error for a user who has no such directory. A client
/// connects to this socket when it isn't given another.
pub use ctrlassist_protocol::bootstrap::{NoRuntimeDirectory, default_socket_path};
use ctrlassist_protocol::endpoint::{Unary, daemon, pad, profile, setup, tray};
pub use ctrlassist_protocol::error::ErrorCode;
pub use ctrlassist_protocol::form;
pub use ctrlassist_protocol::payload::{
    Audio, Battery, BatteryState, Client, ClientKind, Daemon as DaemonState, Hiding, Identity, Pad,
    PadSnapshot, Phase, Problem, Profile, Setup, SetupNode, SetupSink, SetupSource, SnapshotButton,
    SnapshotContact, SnapshotMotion, SnapshotTouch,
};
use ctrlassist_protocol::rpc;
pub use ctrlassist_protocol::rpc::{
    HostNode, HostReport, HostSession, IdentifyBy, NodeAccess, NotificationSettings,
    NotificationSettingsPatch, PutReport, ReloadReport, ServiceInfo, SettingsReloadReport,
    UpdateReport,
};
pub use error::{BoxError, Error, Result, Service};
pub use mirror::{PresetForm, Snapshot};
pub use presence::Announcement;
use presence::Clients;
use tokio::sync::broadcast;
use tracing::warn;
pub use view::PadMirror;

use connection::{Connection, DaemonSession};
use handshake::Handshake;
use lifetime::LifetimeMirror;
use mirror::{DaemonMirror, TrayMirror};

/// A change notification, from a client's mirror or about the
/// liveliness of a client's service.
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub enum StateEvent {
    /// The daemon's own state changed in the mirror, or was cleared
    /// from it because the daemon went away. Re-read
    /// [`DaemonClient::daemon_state`].
    DaemonStateChanged,
    /// A pad's state changed in the mirror: it connected or
    /// disconnected, the daemon learned of it or forgot it, anything
    /// else published of it changed, such as its battery, or it was
    /// cleared from the mirror because the daemon went away. Re-read
    /// [`DaemonClient::list_pads`].
    PadChanged {
        /// The pad's id, which stays the same across reconnects.
        pad: String,
    },
    /// A profile's state changed in the mirror: it arrived as this
    /// client connected to a daemon, it was put or deleted, a reload
    /// found its file new, changed or gone, or it was cleared from the
    /// mirror because the daemon went away.
    /// Re-read [`DaemonClient::list_profiles`].
    ProfileChanged {
        /// The profile's name.
        profile: String,
    },
    /// A setup's state changed in the mirror: it was started or
    /// stopped, it moved between phases, one of its pads connected or
    /// disconnected, anything else published of it changed, such as
    /// the choice a node has selected, or it was cleared from the
    /// mirror because the daemon went away. Re-read
    /// [`DaemonClient::list_setups`].
    SetupChanged {
        /// The setup's name, which is the name of the profile it runs.
        setup: String,
    },
    /// The identities a virtual pad can present changed, or were
    /// cleared from the mirror because the daemon went away. Re-read
    /// [`DaemonClient::list_identities`].
    IdentitiesChanged,
    /// What the SDK keeps of a preset's fields changed: the daemon
    /// served them, refused, or went away. Re-read
    /// [`DaemonClient::preset_form`]. The first answer of a daemon's
    /// lifetime comes before [`Self::Hydrated`].
    PresetFormChanged,
    /// The daemon's liveliness token appeared: the daemon is running
    /// and serving rpcs, and the client is subscribed to its state.
    /// Sent once per lifetime of the daemon. A watcher built while the
    /// daemon is up receives it first.
    DaemonAppeared,
    /// The daemon's liveliness token went away: the daemon stopped or
    /// crashed, or the session's link to it was lost.
    ///
    /// By the time this is sent, the daemon's state has been cleared
    /// from the mirror, with its own events sent before this one, and
    /// [`DaemonClient::service_info`] returns `None`.
    ///
    /// It can arrive without a preceding [`Self::DaemonAppeared`], if
    /// the token went while the client was still subscribing.
    DaemonDisappeared,
    /// The set of announced clients changed: one connected, one left,
    /// or all of them went with the daemon that relayed their
    /// announcements. Re-read [`DaemonClient::list_clients`].
    ClientsChanged,
    /// The tray's liveliness token appeared: its settings service is
    /// running. Sent once per lifetime of the tray. A watcher built
    /// while the tray is up receives it on start.
    TrayAppeared,
    /// The tray's liveliness token went away: the tray stopped, or the
    /// daemon it serves through did.
    ///
    /// By the time this is sent, the tray's switches have been cleared
    /// from the mirror, with their own event sent before this one, and
    /// [`TrayClient::service_info`] returns `None`.
    ///
    /// It can arrive without a preceding [`Self::TrayAppeared`], as for
    /// the daemon.
    TrayDisappeared,
    /// The tray's notification switches changed in the mirror, or were
    /// cleared from it because the tray went away. Re-read
    /// [`TrayClient::notification_settings`].
    TrayNotificationSettingsChanged,
    /// Everything should be re-read. Sent periodically, at
    /// [`StateWatcherConfig::fallback_poll_interval`], and also in
    /// place of the events a watcher lost because more than 256 were
    /// waiting unread (see [`StateWatcher`]).
    FallbackPoll,
    /// A service's version check settled for its current lifetime, so
    /// its client's `service_info` now returns a value.
    ///
    /// Sent once per lifetime of the service, whether or not the
    /// version is compatible, after the service's `*Appeared` event and
    /// before its `*Disappeared`. The check runs as soon as the service
    /// appears, and only a check made while the service's token is
    /// present settles. A watcher built after the check settled
    /// receives this event on start.
    VersionChecked(Service),
    /// A service's cached state has arrived in the mirror for its current
    /// lifetime, or is no longer waited for: the deadline for it passed
    /// with whatever had arrived, or the service's version is incompatible
    /// and nothing it publishes is read. From now on an empty read means
    /// there is nothing, unless the wait ended at its deadline, when
    /// something may still be on its way, or the version is
    /// incompatible, when nothing was read; before this event it means
    /// not yet known, and the service should be shown as loading.
    ///
    /// Sent once per lifetime of the service, after its `*Appeared`
    /// event. A watcher built later doesn't receive it, and reads its
    /// client's `is_hydrated` instead.
    Hydrated(Service),
    /// A service runs a version this client can't talk to. Every rpc to
    /// it fails until it is restarted on a compatible version, except
    /// the ones that ask its version, which aren't gated.
    ///
    /// Sent once per lifetime of the service, right after its
    /// [`Self::VersionChecked`]. A watcher built when the mismatch is
    /// already known receives it on start.
    VersionMismatch {
        /// The mismatched service.
        service: Service,
        /// The protocol version this SDK speaks.
        ours: String,
        /// The service's version.
        theirs: String,
    },
}

const EVENT_CAPACITY: usize = 256;

/// A client of the daemon. It reads the daemon's state from a local
/// mirror and makes changes by rpc.
#[derive(Debug, Clone)]
pub struct DaemonClient {
    connection: Connection,
    clients: Clients,
    mirror: LifetimeMirror<DaemonMirror>,
    events: broadcast::Sender<StateEvent>,
    handshake: Arc<Handshake>,
}

impl DaemonClient {
    /// Creates a client of the daemon at `socket`, and mirrors the
    /// daemon's state whenever the daemon is there. Returns at once,
    /// and succeeds whether or not the daemon is running (see the crate
    /// docs).
    ///
    /// # Errors
    ///
    /// Fails only with [`Error::Transport`], if the path `socket` can't
    /// be a zenoh endpoint.
    ///
    /// # Panics
    ///
    /// Panics if not called on a tokio runtime, which the client's
    /// tasks run on.
    pub fn connect(socket: &Path) -> Result<Self> {
        Ok(Self::from_connection(Connection::connect(socket)?))
    }

    /// Creates a client over a zenoh `session` the caller already holds
    /// on the daemon's socket, instead of opening one.
    ///
    /// [`Self::connect`] has a session whenever a daemon is there, a
    /// new one for each daemon, for as long as the client lives. This
    /// function is for a command that runs once and should fail at once
    /// when no daemon is listening: it opens its own session, with
    /// `ctrlassist_protocol::bootstrap::client_config`, and passes it
    /// here.
    ///
    /// The client uses no other session. None is opened when its daemon
    /// goes: the client releases this one and reports no daemon from
    /// then on.
    ///
    /// The client subscribes to the daemon's liveliness tokens on the
    /// session. [`Self::session`] describes what that requires of any
    /// other code using the same session. Pass the session before
    /// anything else on it has subscribed to those tokens: zenoh
    /// delivers the tokens a session already knows in no defined order
    /// relative to the answer to the client's own query.
    pub async fn with_session(session: zenoh::Session) -> Self {
        Self::from_connection(Connection::with_session(session).await)
    }

    fn from_connection(connection: Connection) -> Self {
        let mirror = LifetimeMirror::<DaemonMirror>::start(&connection);
        Self {
            clients: Clients::start(&connection, mirror.events().clone()),
            connection,
            events: mirror.events().clone(),
            handshake: Arc::clone(mirror.handshake()),
            mirror,
        }
    }

    /// Returns whether the daemon is running and this client is
    /// subscribed to its state, read from the mirror.
    /// [`Self::is_token_present`] is the token alone.
    ///
    /// `true` doesn't guarantee that the next rpc succeeds: the daemon
    /// may be stopping, or run an incompatible version. On a new
    /// client, `false` means nothing until [`Self::is_presence_known`]
    /// returns `true`.
    #[must_use]
    pub fn is_available(&self) -> bool {
        self.mirror.is_available()
    }

    /// Returns the session this client currently has on the daemon's
    /// socket, or `None` if no daemon is listening there or a session
    /// is still being opened.
    ///
    /// A client that serves something itself, as the tray serves its
    /// settings, declares it on this session, and the daemon relays it.
    /// The session ends with its daemon, and everything declared on it
    /// ends too, so declare it again on the session opened to the next
    /// daemon.
    ///
    /// Don't declare a liveliness subscriber on this session for the
    /// keys the client itself follows, `ctrlassist/alive/**`. When such
    /// a subscriber is dropped, zenoh ends every interest the session
    /// has in those keys, including the client's own, and the client is
    /// never told of a token again. [`Self::list_clients`] and the reads of
    /// [`DaemonClient`] and [`TrayClient`] report what those tokens
    /// say.
    #[must_use]
    pub fn session(&self) -> Option<zenoh::Session> {
        self.connection
            .session()
            .map(|session| session.zenoh.clone())
    }

    /// Announces a client of `kind` on each session this client's
    /// connection has, for as long as the returned [`Announcement`] is
    /// kept. The daemon's other clients list it, with its version. The
    /// announcement is made again automatically to each new daemon.
    ///
    /// # Panics
    ///
    /// Panics if not called on a tokio runtime.
    pub fn announce(&self, kind: ClientKind) -> Announcement {
        Announcement::declare_per_session(&self.connection, kind)
    }

    /// Returns the clients that are announced now, each with its kind,
    /// its instance and its version, ordered by those three. This
    /// client is among them if it [announces](Self::announce) itself.
    ///
    /// The list is empty while this client isn't connected to a daemon,
    /// which relays the announcements. It is complete while this client
    /// is connected, unless the query for them failed, when the rest
    /// are added as they arrive.
    /// It is read from this client's connection, with no rpc.
    /// [`StateEvent::ClientsChanged`] is sent when it should be read
    /// again.
    #[must_use]
    pub fn list_clients(&self) -> Vec<Client> {
        self.clients.list()
    }

    /// Returns whether it is known yet if the daemon is present, read
    /// from the mirror.
    ///
    /// A new client reports the daemon as not available before it has
    /// found out either way. This becomes `true`, and stays `true`,
    /// once [`Self::is_available`] reflects an actual finding, which is
    /// one of:
    ///
    /// - the daemon was found, in which case `is_available` is `true`
    ///   from the same moment;
    /// - nothing is listening on the daemon's socket;
    /// - whatever is listening there holds no daemon's token.
    ///
    /// Read this before `is_available`, so that the two agree.
    #[must_use]
    pub fn is_presence_known(&self) -> bool {
        self.mirror.is_known()
    }

    /// Waits until [`Self::is_presence_known`] returns `true`.
    pub async fn wait_presence_known(&self) {
        self.mirror.wait_known().await;
    }

    /// Returns whether the daemon's liveliness token is present on the
    /// session this client has now.
    ///
    /// This is read from the client's connection. Unlike
    /// [`Self::is_available`], it doesn't wait for the client to have
    /// subscribed to the daemon's state.
    ///
    /// A daemon declares its token before anything it serves can
    /// answer. When it stops, it first answers the calls it still holds
    /// with [`Error::Stopping`], and then withdraws the token. The
    /// session receives the token in order with the replies to its
    /// calls. So once a call has been answered, this is `false` only
    /// for a daemon that is going away, never for one that is starting.
    #[must_use]
    pub fn is_token_present(&self) -> bool {
        self.connection
            .session()
            .is_some_and(|session| session.has_token(Service::Daemon))
    }

    /// Returns whether the daemon's cached state has arrived in the mirror
    /// for its current lifetime, or is no longer waited for
    /// ([`StateEvent::Hydrated`]), read from the mirror. While the daemon
    /// is up and this is `false`, an empty read means not yet known.
    #[must_use]
    pub fn is_hydrated(&self) -> bool {
        self.mirror.is_hydrated()
    }

    /// Returns what the version check learned in the daemon's current
    /// lifetime, which includes the daemon's version. Read from the
    /// mirror; [`Self::fetch_version`] asks the daemon instead.
    ///
    /// `None` while the daemon is down and until the check settles
    /// ([`StateEvent::VersionChecked`]). An incompatible version is
    /// returned too, not refused.
    #[must_use]
    pub fn service_info(&self) -> Option<ServiceInfo> {
        self.handshake.info()
    }

    /// Returns the daemon's own state as last published, read from the
    /// mirror with no rpc. `None` until it arrives, and while the
    /// daemon is down.
    ///
    /// # Errors
    ///
    /// Fails with [`Error::VersionMismatch`] if the daemon is known to
    /// run an incompatible version.
    pub fn daemon_state(&self) -> Result<Option<DaemonState>> {
        self.refuse_known_mismatch()?;
        Ok(self.mirror.read(|mirror| mirror.daemon.clone()))
    }

    /// Returns the pads the daemon knows, connected or remembered,
    /// ordered by id. Read from the mirror, with no rpc.
    ///
    /// # Errors
    ///
    /// Fails with [`Error::VersionMismatch`] if the daemon is known to
    /// run an incompatible version.
    pub fn list_pads(&self) -> Result<Vec<Pad>> {
        self.refuse_known_mismatch()?;
        let mut pads: Vec<Pad> = self
            .mirror
            .read(|mirror| mirror.pads.values().cloned().collect());
        pads.sort_by(|a, b| a.id.cmp(&b.id));
        Ok(pads)
    }

    /// Returns the identities a virtual pad can present, read from the
    /// mirror with no rpc.
    ///
    /// # Errors
    ///
    /// Fails with [`Error::VersionMismatch`] if the daemon is known to
    /// run an incompatible version.
    pub fn list_identities(&self) -> Result<Vec<Identity>> {
        self.refuse_known_mismatch()?;
        Ok(self
            .mirror
            .read(|mirror| mirror.identities.values().cloned().collect()))
    }

    /// Returns the profiles the daemon keeps, ordered by name. Read
    /// from the mirror, with no rpc. A profile with a
    /// [`Profile::problem`] is kept, but can't be run until the problem
    /// is fixed.
    ///
    /// # Errors
    ///
    /// Fails with [`Error::VersionMismatch`] if the daemon is known to
    /// run an incompatible version.
    pub fn list_profiles(&self) -> Result<Vec<Profile>> {
        self.refuse_known_mismatch()?;
        Ok(self
            .mirror
            .read(|mirror| mirror.profiles.values().cloned().collect()))
    }

    /// Returns the profile kept under `name`, or `None` if there is
    /// none. Read from the mirror, with no rpc.
    ///
    /// # Errors
    ///
    /// Fails with [`Error::VersionMismatch`] if the daemon is known to
    /// run an incompatible version.
    pub fn profile(&self, name: &str) -> Result<Option<Profile>> {
        self.refuse_known_mismatch()?;
        Ok(self
            .mirror
            .read(|mirror| mirror.profiles.get(name).cloned()))
    }

    /// Asks the daemon to check a profile's TOML without keeping it.
    /// Returns what is wrong with it and where, or `None` for a profile
    /// that could run. A preset whose pads are still to choose is
    /// reported here, though [`Self::put_profile`] accepts it.
    ///
    /// # Errors
    ///
    /// Fails as any rpc can.
    pub async fn validate_profile(&self, toml: &str) -> Result<Option<Problem>> {
        let request = rpc::ValidateRequest {
            toml: toml.to_string(),
        };
        Ok(self.call::<profile::Validate>(&request).await?.problem)
    }

    /// Keeps `toml` as the profile `name`, creating it or replacing the
    /// one that has the name. A managed profile that has no setup is
    /// then started if its pads are connected, free and open to the
    /// daemon's user, and its virtual pads can be made.
    ///
    /// A setup that runs the profile takes the change up before the
    /// daemon answers: as it runs where it can, and by a restart where
    /// it can't. The answer says which, or why the setup didn't take it
    /// and runs what it had, the profile being kept all the same; and
    /// neither where no setup runs it, or it is kept short of its pads.
    ///
    /// The daemon writes the profile to disk before it answers. The
    /// call waits for the answer for as long as the daemon is there, up
    /// to six hours.
    ///
    /// # Errors
    ///
    /// The daemon refuses with:
    ///
    /// - [`ErrorCode::InvalidProfile`] if the profile is wrong, or is
    ///   larger than 64 KiB. The message says where and what.
    /// - [`ErrorCode::BadRequest`] if the name isn't 1 to 32 lowercase
    ///   letters, digits and hyphens.
    /// - [`ErrorCode::Internal`] if the profile couldn't be written to
    ///   disk. The daemon then goes on with what it kept before.
    ///
    /// Fails with [`Error::Gone`] if the daemon goes before it answers,
    /// and otherwise as any rpc can.
    pub async fn put_profile(&self, name: &str, toml: &str) -> Result<PutReport> {
        let request = rpc::PutProfileRequest {
            name: name.to_string(),
            toml: toml.to_string(),
        };
        self.call::<profile::Put>(&request).await
    }

    /// Deletes the profile `name`.
    ///
    /// The daemon removes the profile's file before it answers. The
    /// call waits for the answer for as long as the daemon is there, up
    /// to six hours.
    ///
    /// # Errors
    ///
    /// The daemon refuses with:
    ///
    /// - [`ErrorCode::UnknownProfile`] if it keeps no profile of that
    ///   name.
    /// - [`ErrorCode::ProfileReserved`] for the default profile, which
    ///   is always kept.
    /// - [`ErrorCode::Internal`] if the profile's file couldn't be
    ///   removed, as when it is gone already. The daemon then still
    ///   keeps the profile.
    ///
    /// Fails with [`Error::Gone`] if the daemon goes before it answers,
    /// and otherwise as any rpc can.
    pub async fn delete_profile(&self, name: &str) -> Result<()> {
        let request = rpc::ProfileRequest {
            name: name.to_string(),
        };
        self.call::<profile::Delete>(&request).await.map(|_| ())
    }

    /// Returns the setups that exist, ordered by name. Read from the
    /// mirror, with no rpc.
    ///
    /// # Errors
    ///
    /// Fails with [`Error::VersionMismatch`] if the daemon is known to
    /// run an incompatible version.
    pub fn list_setups(&self) -> Result<Vec<Setup>> {
        self.refuse_known_mismatch()?;
        Ok(self
            .mirror
            .read(|mirror| mirror.setups.values().cloned().collect()))
    }

    /// Returns the setup called `name`, or `None` if there is none.
    /// Read from the mirror, with no rpc.
    ///
    /// # Errors
    ///
    /// Fails with [`Error::VersionMismatch`] if the daemon is known to
    /// run an incompatible version.
    pub fn setup(&self, name: &str) -> Result<Option<Setup>> {
        self.refuse_known_mismatch()?;
        Ok(self.mirror.read(|mirror| mirror.setups.get(name).cloned()))
    }

    /// Starts the kept profile `name` as a setup of the same name.
    /// Returns once the setup's virtual pads exist. The setup is then
    /// running, or held if a pad it needs isn't connected; its state
    /// says which.
    ///
    /// Hiding the setup's pads and creating its virtual pads can take a
    /// while, because the hiding service waits on udev and a DualSense
    /// on its driver. The call therefore waits for the answer for as
    /// long as the daemon is there, up to six hours.
    ///
    /// # Errors
    ///
    /// The daemon refuses with:
    ///
    /// - [`ErrorCode::UnknownProfile`] if it keeps no profile of that
    ///   name.
    /// - [`ErrorCode::InvalidProfile`] if the profile is wrong, or is a
    ///   preset whose pads are still to choose.
    /// - [`ErrorCode::SetupExists`] if a setup of that name exists
    ///   already.
    /// - [`ErrorCode::PadInUse`] if another setup uses a pad it needs.
    /// - [`ErrorCode::SetupFailed`] if the setup couldn't be started.
    ///   The message says why.
    ///
    /// Fails with [`Error::Gone`] if the daemon goes before it answers,
    /// in which case the outcome of the start is unknown, and otherwise
    /// as any rpc can.
    pub async fn start_setup(&self, name: &str) -> Result<()> {
        let request = rpc::SetupRequest {
            name: name.to_string(),
        };
        self.call::<setup::Start>(&request).await.map(|_| ())
    }

    /// Stops the setup `name`. Returns once its virtual pads are gone.
    /// The call waits for that for as long as the daemon is there, up
    /// to six hours.
    ///
    /// The setup's pads are shown again from then on, and the call
    /// doesn't wait for the hiding service to do it. Each pad is
    /// published as hidden until the service has shown it, and a later
    /// start that needs the pad waits for that as part of its own work.
    ///
    /// A setup that is still starting is stopped too: whatever its
    /// start is waiting on is abandoned, and the start is refused with
    /// [`ErrorCode::SetupFailed`]. The same goes for a setup that an
    /// update is restarting: it stays stopped, and the update is
    /// refused with [`ErrorCode::SetupFailed`].
    ///
    /// # Errors
    ///
    /// The daemon refuses with:
    ///
    /// - [`ErrorCode::UnknownSetup`] if there is no setup of that name.
    /// - [`ErrorCode::SetupBusy`] while another stop of the setup is
    ///   under way.
    ///
    /// Fails with [`Error::Gone`] if the daemon goes before it answers,
    /// and otherwise as any rpc can.
    pub async fn stop_setup(&self, name: &str) -> Result<()> {
        let request = rpc::SetupRequest {
            name: name.to_string(),
        };
        self.call::<setup::Stop>(&request).await.map(|_| ())
    }

    /// Updates the setup `name` to its profile as the daemon keeps it
    /// now, for use after [`Self::put_profile`]. With `apply` set to
    /// `false`, only reports what the update would cost.
    ///
    /// [`UpdateReport::disruptive`] in the result says whether the setup's
    /// virtual pads are created again, which a game sees as its pad
    /// disconnecting. A profile that keeps the setup's virtual pads and
    /// its way of hiding pads is applied live, without that. Any other
    /// change, or a setup that has failed, needs a restart.
    ///
    /// With `apply`, returns once the setup is running again, or held
    /// if a pad it needs isn't connected. [`UpdateReport::start`] is then
    /// the number of the start it runs as.
    /// After a restart, that is the number the new start is published
    /// under, which distinguishes it from any other start of the same
    /// name, whatever this client's mirror has seen of it.
    ///
    /// As for a start, the call waits for the answer for as long as the
    /// daemon is there, up to six hours.
    ///
    /// # Errors
    ///
    /// The daemon refuses with:
    ///
    /// - [`ErrorCode::UnknownSetup`] if there is no setup of that name.
    /// - [`ErrorCode::InvalidProfile`] or [`ErrorCode::UnknownProfile`]
    ///   if what is kept now can't be run. The setup then carries on as
    ///   it was.
    /// - [`ErrorCode::SetupBusy`], with `apply`, while the setup is
    ///   starting, stopping or taking up an earlier change, or if it
    ///   stops before the change is made.
    /// - [`ErrorCode::SetupFailed`] if a pad can't be taken as the
    ///   profile asks, and the setup carries on as it was; if the setup
    ///   failed as it took up the change, and is left failed; or if a
    ///   restart's new start failed, and it is left stopped.
    ///
    /// Otherwise fails as [`Self::start_setup`] does, including with
    /// [`Error::Gone`], and as any rpc can. An update that needs a
    /// restart stops the setup before it starts it again, so if the new
    /// start is refused, the setup is left stopped.
    pub async fn update_setup(&self, name: &str, apply: bool) -> Result<UpdateReport> {
        let request = rpc::UpdateRequest {
            name: name.to_string(),
            apply,
        };
        self.call::<setup::Update>(&request).await
    }

    /// Selects another input or output of the node `node` in the setup
    /// `setup`: an input for a mux that follows its switch, or an
    /// output for a demux that sends to one at a time.
    ///
    /// `choice` is one of the node's [`SetupNode::choices`], given by
    /// its name or by its position among them. `None` moves to the next
    /// choice, as the node's switch button would, passing over one
    /// whose pad isn't connected unless the node follows a named
    /// switch.
    ///
    /// `node` can also be an audio node in the `selected` mode, which
    /// [`Setup::nodes`] doesn't list. Its choices are the pads that the
    /// `pads` key of its table in the profile lists, given by those
    /// names or by their position in that list.
    ///
    /// Returns once the daemon has passed the request on. The setup's
    /// state shows when the node has moved. The request is passed on
    /// but changes nothing if:
    ///
    /// - the choice is already selected;
    /// - the choice is a mux's input whose pad isn't connected, or an
    ///   audio node's pad that isn't, unless the node follows a named
    ///   switch;
    /// - `choice` is `None` and there is no other choice to move to.
    ///
    /// # Errors
    ///
    /// The daemon refuses with:
    ///
    /// - [`ErrorCode::UnknownSetup`] if there is no setup of that name.
    /// - [`ErrorCode::SetupBusy`] if the setup is neither running nor
    ///   held, or is taking up a change to its profile.
    /// - [`ErrorCode::BadRequest`] if `node` isn't a node of the setup
    ///   that selects, or `choice` isn't one of the node's. The message
    ///   says which there are.
    ///
    /// Also fails as any rpc can.
    pub async fn select_choice(&self, setup: &str, node: &str, choice: Option<&str>) -> Result<()> {
        let request = rpc::SelectRequest {
            name: setup.to_string(),
            node: node.to_string(),
            choice: choice.map(str::to_string),
        };
        self.call::<setup::Select>(&request).await.map(|_| ())
    }

    /// Points out a pad for `duration`, by its rumble, its lights and
    /// its speaker, whichever it has, so that a person can tell which
    /// one it is. Returns once it has started. `duration` is the buzz's
    /// and the lights'; the tone has a length of its own.
    /// [`Self::identify_pad_by`] chooses among the three.
    ///
    /// `pad` is one of:
    ///
    /// - the pad's id;
    /// - the key segment of its id;
    /// - a bare address;
    /// - `model:<vendor>:<product>`, if exactly one known pad is of
    ///   that model;
    /// - `virtual:<setup>/<name>` for a running setup's virtual pad,
    ///   which buzzes and blinks the pads behind it that the setup's
    ///   profile sends a game's rumble to, and plays a tone where a
    ///   game's sound for the virtual pad goes.
    ///
    /// # Errors
    ///
    /// The daemon refuses with:
    ///
    /// - [`ErrorCode::UnknownPad`] if no known pad goes by that name,
    ///   or no setup has that virtual pad now, as while the setup is
    ///   starting.
    /// - [`ErrorCode::AmbiguousPad`] if more than one known pad does.
    /// - [`ErrorCode::PadDisconnected`] if the pad isn't connected, or
    ///   a setup has it but can't reach it now: the setup is starting,
    ///   is taking up a change, or hasn't taken the pad since it last
    ///   connected.
    /// - [`ErrorCode::PadWithoutRumble`] if the pad has no rumble
    ///   motors the kernel can drive, and no lights or speaker that
    ///   could identify it instead.
    /// - [`ErrorCode::NothingToIdentifyBy`] if the pad has no rumble,
    ///   and its lights and speaker are reached by a raw node that
    ///   can't be opened.
    /// - [`ErrorCode::PadRefused`] if the pad couldn't be opened,
    ///   refused the request, or is away while its driver is re-bound
    ///   or another program holds its raw node; or if it is a virtual
    ///   pad whose setup is taking up a change.
    /// - [`ErrorCode::BadRequest`] if `duration` is zero or more than
    ///   five seconds.
    ///
    /// Also fails as any rpc can.
    pub async fn identify_pad(&self, pad: &str, duration: Duration) -> Result<()> {
        self.identify_pad_by(pad, duration, IdentifyBy::ALL).await
    }

    /// Identifies a pad as [`Self::identify_pad`] does, using only the
    /// means `by` selects from the pad's buzz, its lights and its
    /// speaker. Any of them the pad lacks is left out.
    ///
    /// # Errors
    ///
    /// Fails as [`Self::identify_pad`] does. The daemon also refuses
    /// with:
    ///
    /// - [`ErrorCode::NothingToIdentifyBy`] if nothing `by` asks for
    ///   can be used on the pad now, and the message says what can't
    ///   be: for example, `by` leaves out the buzz and the pad has no
    ///   lights or speaker to use, or its lights and speaker are
    ///   reached by a raw node that can't be opened. If `by` asks for
    ///   the buzz, a pad that has no rumble, and no lights or speaker
    ///   to use that `by` also asks for, is refused with
    ///   [`ErrorCode::PadWithoutRumble`] instead.
    /// - [`ErrorCode::BadRequest`] if `by` selects nothing.
    pub async fn identify_pad_by(
        &self,
        pad: &str,
        duration: Duration,
        by: IdentifyBy,
    ) -> Result<()> {
        let request = rpc::IdentifyRequest {
            pad: pad.to_string(),
            // A duration too long for a `u32` is sent as the maximum.
            // The daemon refuses either value as too long.
            millis: u32::try_from(duration.as_millis()).unwrap_or(u32::MAX),
            by,
        };
        self.call::<pad::Identify>(&request).await.map(|_| ())
    }

    /// Starts mirroring the live state of a pad: its sticks, triggers
    /// and buttons, and its motion sensors and touchpad where the
    /// daemon reads them.
    ///
    /// `pad` is the id of a pad that a running setup has, or
    /// `virtual:<setup>/<name>` for one of a setup's virtual pads,
    /// whose state is what a game is given.
    ///
    /// The daemon publishes the pad's state while the [`PadMirror`] is
    /// kept, and stops when it is dropped. Nothing reads a pad that no
    /// running setup has, so its mirror stays empty, or stays as it
    /// last was. A mirror kept through a daemon's restart follows the
    /// same pad under the next daemon.
    ///
    /// # Panics
    ///
    /// Panics if not called on a tokio runtime.
    pub fn mirror_pad(&self, pad: &str) -> PadMirror {
        PadMirror::subscribe(&self.connection, pad)
    }

    /// Makes the daemon forget a pad that isn't connected. `pad` names
    /// it as for [`Self::identify_pad`], except that it can't be a
    /// virtual pad.
    ///
    /// The daemon writes the pads it remembers to disk before it
    /// answers. If they can't be written, the call still succeeds and
    /// the daemon only logs the failure: the pad is forgotten until the
    /// daemon next starts, which may then remember it again. The call
    /// waits for the answer for as long as the daemon is there, up to
    /// six hours.
    ///
    /// # Errors
    ///
    /// The daemon refuses with:
    ///
    /// - [`ErrorCode::UnknownPad`] if no known pad goes by that name.
    /// - [`ErrorCode::AmbiguousPad`] if more than one known pad does.
    /// - [`ErrorCode::PadInUse`] if a setup has the pad, connected or
    ///   not.
    /// - [`ErrorCode::PadConnected`] if the pad is connected.
    ///
    /// Fails with [`Error::Gone`] if the daemon goes before it answers,
    /// and otherwise as any rpc can.
    pub async fn forget_pad(&self, pad: &str) -> Result<()> {
        let request = rpc::PadRequest {
            pad: pad.to_string(),
        };
        self.call::<pad::Forget>(&request).await.map(|_| ())
    }

    /// Returns all the SDK holds of the daemon, read at one moment and
    /// with no rpc: the daemon's state, the pads, the identities, the
    /// profiles, the setups and a preset's fields, with whether the
    /// mirror is hydrated. Each part is what its own read returns, so a
    /// client that shows several of them reads them together here.
    ///
    /// For a daemon known to run an incompatible version, nothing of it
    /// is read: the snapshot is empty, where the reads of each part
    /// fail with [`Error::VersionMismatch`].
    #[must_use]
    pub fn snapshot(&self) -> Snapshot {
        if self.handshake.known_mismatch().is_some() {
            return Snapshot {
                hydrated: self.mirror.is_hydrated(),
                ..Snapshot::default()
            };
        }
        self.mirror.read_hydrated(DaemonMirror::snapshot)
    }

    /// Returns a preset's fields as the SDK has them, with no rpc: the
    /// SDK asks the daemon for them once in each of its lifetimes,
    /// before the mirror is hydrated, and asks again by itself if the
    /// daemon refuses. [`StateEvent::PresetFormChanged`] is sent when
    /// what this returns changes.
    ///
    /// # Errors
    ///
    /// Fails with [`Error::VersionMismatch`] if the daemon is known to
    /// run an incompatible version.
    pub fn preset_form(&self) -> Result<PresetForm> {
        self.refuse_known_mismatch()?;
        Ok(self.mirror.read(|mirror| mirror.preset_form.clone()))
    }

    /// Asks the daemon for the presets' fields, as it describes them. A
    /// form shows these fields; [`form::to_toml`] turns their values
    /// into a profile, and [`form::from_toml`] reads them back from
    /// one. [`Self::preset_form`] reads what the SDK already has of
    /// them.
    ///
    /// # Errors
    ///
    /// Fails as any rpc can.
    pub async fn fetch_preset_form(&self) -> Result<Vec<form::Field>> {
        Ok(self.call::<profile::Schema>(&()).await?.fields)
    }

    /// Makes the daemon read its profiles' files again, to pick up
    /// edits made other than through it, and update the setups to
    /// match. A new or changed profile that is managed and has no setup
    /// is started on the same terms as by [`Self::put_profile`].
    ///
    /// Returns what the daemon found changed and the setups whose
    /// profiles changed, which it tries to update. The updates are
    /// still under way when this returns, and each setup's state shows
    /// how it went. A setup whose change is refused before it is made
    /// stays as it was; one whose restart's new start is refused is
    /// left stopped, and one that fails as it takes the change is left
    /// failed.
    ///
    /// The daemon reads the files before it answers. The call waits for
    /// the answer for as long as the daemon is there, up to six hours.
    ///
    /// # Errors
    ///
    /// Fails with [`Error::Gone`] if the daemon goes before it answers,
    /// and otherwise as any rpc can.
    pub async fn reload(&self) -> Result<ReloadReport> {
        self.call::<daemon::Reload>(&()).await
    }

    /// Asks the daemon for its report of its host: the machine, and
    /// what the daemon may do with the nodes pads are reached by. The
    /// daemon reads it as it is asked.
    ///
    /// # Errors
    ///
    /// Fails as any rpc can.
    pub async fn fetch_host_report(&self) -> Result<HostReport> {
        self.call::<daemon::Host>(&()).await
    }

    /// Asks the daemon for its version. The version isn't checked
    /// first, so this returns what is running even if it is
    /// incompatible.
    ///
    /// # Errors
    ///
    /// Fails as any rpc can, except with [`Error::VersionMismatch`].
    pub async fn fetch_version(&self) -> Result<String> {
        Ok(self.fetch_service_info().await?.version)
    }

    /// Checks that the daemon is there and runs a version this client
    /// can talk to. This is the check that every rpc but
    /// [`Self::fetch_version`] makes first, on its own.
    ///
    /// # Errors
    ///
    /// Fails as any rpc can, with [`Error::VersionMismatch`] for a
    /// daemon of another release line.
    pub async fn check_version(&self) -> Result<()> {
        self.require_checked_session().await.map(drop)
    }

    async fn fetch_service_info(&self) -> Result<ServiceInfo> {
        let session = require_session(&self.connection, Service::Daemon).await?;
        lifetime::fetch_service_info(&session, Service::Daemon).await
    }

    /// Returns the session to call the daemon on, once the daemon's
    /// version is known to be compatible.
    async fn require_checked_session(&self) -> Result<Arc<DaemonSession>> {
        require_checked_session(
            &self.connection,
            &self.handshake,
            &self.events,
            Service::Daemon,
        )
        .await
    }

    /// Calls a daemon rpc, once the daemon's version is known to be
    /// compatible.
    async fn call<R: Unary<Target = ()>>(&self, request: &R::Request) -> Result<R::Response> {
        let session = self.require_checked_session().await?;
        session.call::<R>(Service::Daemon, request).await
    }

    /// Fails if the daemon is already known to run an incompatible
    /// version. The mirror reads that return a `Result` check this
    /// first. It doesn't ask the daemon.
    fn refuse_known_mismatch(&self) -> Result<()> {
        match self.handshake.known_mismatch() {
            Some(mismatch) => Err(mismatch),
            None => Ok(()),
        }
    }
}

/// A client of the tray's settings service. It learns whether the tray
/// is available from its liveliness token, reads the notification
/// switches the tray publishes from a local mirror, and changes them by
/// rpc.
///
/// The tray serves through the daemon, on the daemon's socket, so a
/// tray is only ever seen while a daemon runs.
#[derive(Debug, Clone)]
pub struct TrayClient {
    connection: Connection,
    mirror: LifetimeMirror<TrayMirror>,
    events: broadcast::Sender<StateEvent>,
    handshake: Arc<Handshake>,
}

impl TrayClient {
    /// Creates a client of the tray, reached through the daemon at
    /// `socket`. As with [`DaemonClient::connect`], neither the daemon
    /// nor the tray has to be running.
    ///
    /// # Errors
    ///
    /// Fails only with [`Error::Transport`], if the path `socket` can't
    /// be a zenoh endpoint.
    ///
    /// # Panics
    ///
    /// Panics if not called on a tokio runtime.
    pub fn connect(socket: &Path) -> Result<Self> {
        Ok(Self::from_connection(Connection::connect(socket)?))
    }

    /// Creates a client of the tray that shares `daemon`'s connection,
    /// instead of making another to the same socket.
    ///
    /// # Panics
    ///
    /// Panics if not called on a tokio runtime.
    #[must_use]
    pub fn with_daemon(daemon: &DaemonClient) -> Self {
        Self::from_connection(daemon.connection.clone())
    }

    fn from_connection(connection: Connection) -> Self {
        let mirror = LifetimeMirror::<TrayMirror>::start(&connection);
        Self {
            connection,
            events: mirror.events().clone(),
            handshake: Arc::clone(mirror.handshake()),
            mirror,
        }
    }

    /// Returns whether the tray is running and this client is
    /// subscribed to its state, read from the mirror. The caveats of
    /// [`DaemonClient::is_available`] apply.
    #[must_use]
    pub fn is_available(&self) -> bool {
        self.mirror.is_available()
    }

    /// Returns whether it is known yet if the tray is present, read
    /// from the mirror. The counterpart of
    /// [`DaemonClient::is_presence_known`].
    ///
    /// This becomes `true`, and stays `true`, once one of these is
    /// found:
    ///
    /// - the tray is there, in which case [`Self::is_available`] is
    ///   `true` from the same moment;
    /// - a daemon is serving the socket, but no tray is there;
    /// - no daemon is serving the socket at all.
    ///
    /// Read this before `is_available`, so that the two agree.
    #[must_use]
    pub fn is_presence_known(&self) -> bool {
        self.mirror.is_known()
    }

    /// Waits until [`Self::is_presence_known`] returns `true`.
    pub async fn wait_presence_known(&self) {
        self.mirror.wait_known().await;
    }

    /// Returns whether the tray's switches have arrived in the mirror
    /// for its current lifetime, or are no longer waited for
    /// ([`StateEvent::Hydrated`]), read from the mirror.
    #[must_use]
    pub fn is_hydrated(&self) -> bool {
        self.mirror.is_hydrated()
    }

    /// Returns what the version check learned in the tray's current
    /// lifetime: the tray's version and the path of its settings file.
    /// Read from the mirror, like [`DaemonClient::service_info`].
    #[must_use]
    pub fn service_info(&self) -> Option<ServiceInfo> {
        self.handshake.info()
    }

    /// Returns the tray's notification switches as it last published
    /// them, read from the mirror.
    /// [`StateEvent::TrayNotificationSettingsChanged`] is sent each
    /// time they are updated.
    ///
    /// `None` until the tray first publishes them, while the tray is
    /// down, and if it runs an incompatible version.
    #[must_use]
    pub fn notification_settings(&self) -> Option<NotificationSettings> {
        if self.handshake.known_mismatch().is_some() {
            return None;
        }
        self.mirror.read(|mirror| mirror.settings)
    }

    /// Asks the tray for its notification switches, where
    /// [`Self::notification_settings`] reads them from the mirror.
    ///
    /// # Errors
    ///
    /// Fails as any rpc can.
    pub async fn fetch_notification_settings(&self) -> Result<NotificationSettings> {
        self.call::<tray::Get>(&()).await
    }

    /// Changes the notification switches that `patch` sets, and leaves
    /// the rest as they are. The tray writes them to its settings file
    /// and publishes them again.
    ///
    /// # Errors
    ///
    /// The tray refuses with [`ErrorCode::SettingsUnwritable`] if the
    /// settings file can't be written. The switches are then left as
    /// they were, and the message says which file and why. Also fails
    /// as any rpc can.
    pub async fn update_notification_settings(
        &self,
        patch: NotificationSettingsPatch,
    ) -> Result<()> {
        self.call::<tray::Update>(&patch).await.map(|_| ())
    }

    /// Makes the tray show a test notification, whatever its switches
    /// are set to.
    ///
    /// # Errors
    ///
    /// Fails as any rpc can.
    pub async fn send_test_notification(&self) -> Result<()> {
        self.call::<tray::Test>(&()).await.map(|_| ())
    }

    /// Makes the tray read its settings file again, to pick up an edit
    /// made by hand.
    ///
    /// # Errors
    ///
    /// The tray refuses with [`ErrorCode::SettingsUnreadable`] if the
    /// file can't be read or doesn't hold valid settings. The message
    /// says why. A missing file is accepted while the tray still holds
    /// the defaults. Also fails as any rpc can.
    pub async fn reload_settings(&self) -> Result<SettingsReloadReport> {
        self.call::<tray::Reload>(&()).await
    }

    async fn call<R: Unary<Target = ()>>(&self, request: &R::Request) -> Result<R::Response> {
        let session = require_checked_session(
            &self.connection,
            &self.handshake,
            &self.events,
            Service::Tray,
        )
        .await?;
        session.call::<R>(Service::Tray, request).await
    }
}

/// Returns the session `connection` has.
///
/// # Errors
///
/// Fails with [`Error::Unavailable`] for `service` if there is no
/// session, as when nothing is there to answer a call.
async fn require_session(connection: &Connection, service: Service) -> Result<Arc<DaemonSession>> {
    connection
        .wait_session()
        .await
        .ok_or(Error::Unavailable { service })
}

/// Returns the session to call `service` on, once the service's version
/// is known to be compatible.
///
/// The version is checked on that same session, so a call never goes to
/// a daemon other than the one whose version was asked, such as the
/// next daemon after an upgrade.
async fn require_checked_session(
    connection: &Connection,
    handshake: &Handshake,
    events: &broadcast::Sender<StateEvent>,
    service: Service,
) -> Result<Arc<DaemonSession>> {
    let session = require_session(connection, service).await?;
    handshake
        .ensure_checked(events, session.zenoh.zid(), || {
            lifetime::fetch_service_info(&session, service)
        })
        .await?;
    Ok(session)
}

/// The settings of a [`StateWatcher`]. Changes in the mirrors are
/// forwarded directly, so the fallback poll interval is the only
/// setting.
#[derive(Debug, Clone)]
#[non_exhaustive]
pub struct StateWatcherConfig {
    /// How often the watcher sends [`StateEvent::FallbackPoll`], a
    /// safety net for a missed change. The poll is off if this is zero,
    /// or longer than the clock can count ahead.
    pub fallback_poll_interval: Duration,
}

impl Default for StateWatcherConfig {
    fn default() -> Self {
        Self {
            fallback_poll_interval: Duration::from_secs(300),
        }
    }
}

/// A merged stream of change events: changes in the daemon's mirror,
/// changes in the tray's if a tray client is given, services appearing
/// and disappearing, and a periodic fallback poll.
///
/// Each client queues the last 256 events for each watcher. A watcher
/// that isn't read for longer than that loses the oldest events, and
/// receives one [`StateEvent::FallbackPoll`] in their place. A slow
/// consumer therefore loses events, whose effect it then re-reads as
/// state, but never makes memory grow.
#[derive(Debug)]
pub struct StateWatcher {
    /// Events sent before the watcher was built that still hold. They
    /// are returned first.
    replay: VecDeque<StateEvent>,
    /// The daemon client's events. `None` once every clone of that
    /// client is gone.
    daemon: Option<broadcast::Receiver<StateEvent>>,
    /// The tray client's events, if one was given. `None` once every
    /// clone of that client is gone.
    tray: Option<broadcast::Receiver<StateEvent>>,
    /// The fallback poll, if it is on.
    poll: Option<FallbackPoll>,
}

#[derive(Debug)]
struct FallbackPoll {
    every: Duration,
    next: tokio::time::Instant,
}

/// What woke [`StateWatcher::next`].
enum WakeReason {
    Daemon(std::result::Result<StateEvent, broadcast::error::RecvError>),
    Tray(std::result::Result<StateEvent, broadcast::error::RecvError>),
    Poll,
}

impl StateWatcher {
    /// Creates a watcher that merges the events of `daemon` and of the
    /// optional `tray` client into one stream.
    ///
    /// For each service already up when the watcher is built, the
    /// stream starts with its `*Appeared` event. If its version check
    /// has settled, [`StateEvent::VersionChecked`] follows, and
    /// [`StateEvent::VersionMismatch`] if the version is incompatible.
    /// A consumer driven by events alone therefore still learns of
    /// them, each once and in order.
    #[must_use]
    pub fn new(
        daemon: &DaemonClient,
        tray: Option<&TrayClient>,
        config: StateWatcherConfig,
    ) -> Self {
        let (daemon, mut replay) = daemon.handshake.subscribe(&daemon.events);
        let tray = tray.map(|tray| {
            let (events, announced) = tray.handshake.subscribe(&tray.events);
            replay.extend(announced);
            events
        });
        Self::from_receivers(replay, daemon, tray, &config)
    }

    fn from_receivers(
        replay: Vec<StateEvent>,
        daemon: broadcast::Receiver<StateEvent>,
        tray: Option<broadcast::Receiver<StateEvent>>,
        config: &StateWatcherConfig,
    ) -> Self {
        let every = config.fallback_poll_interval;
        Self {
            replay: replay.into(),
            daemon: Some(daemon),
            tray,
            poll: tokio::time::Instant::now()
                .checked_add(every)
                .filter(|_| !every.is_zero())
                .map(|next| FallbackPoll { every, next }),
        }
    }

    /// Waits for the next event and returns it.
    ///
    /// Returns `None` once every clone of every client the watcher
    /// follows has been dropped and their tasks have stopped. Until
    /// then, it keeps waiting if the fallback poll is off and nothing
    /// changes.
    ///
    /// Cancel-safe: dropping the future loses no event.
    pub async fn next(&mut self) -> Option<StateEvent> {
        if let Some(event) = self.replay.pop_front() {
            return Some(event);
        }
        loop {
            if self.daemon.is_none() && self.tray.is_none() {
                return None;
            }
            let woke = tokio::select! {
                got = recv(self.daemon.as_mut()) => WakeReason::Daemon(got),
                got = recv(self.tray.as_mut()) => WakeReason::Tray(got),
                () = wait_due(self.poll.as_ref()) => WakeReason::Poll,
            };
            let (got, source) = match woke {
                WakeReason::Daemon(got) => (got, &mut self.daemon),
                WakeReason::Tray(got) => (got, &mut self.tray),
                WakeReason::Poll => {
                    self.reschedule();
                    return Some(StateEvent::FallbackPoll);
                }
            };
            match got {
                Ok(event) => return Some(event),
                Err(broadcast::error::RecvError::Lagged(missed)) => {
                    warn!(
                        missed,
                        "a watcher fell behind and lost state events; telling it to read everything again"
                    );
                    return Some(StateEvent::FallbackPoll);
                }
                Err(broadcast::error::RecvError::Closed) => *source = None,
            }
        }
    }

    /// Returns the next event if one is already queued, without
    /// waiting. Draining these after [`Self::next`] lets a consumer act
    /// once on the state that a burst of events leaves, instead of once
    /// per event.
    pub fn try_next(&mut self) -> Option<StateEvent> {
        if let Some(event) = self.replay.pop_front() {
            return Some(event);
        }
        for source in [&mut self.daemon, &mut self.tray] {
            let Some(events) = source else {
                continue;
            };
            match events.try_recv() {
                Ok(event) => return Some(event),
                Err(broadcast::error::TryRecvError::Lagged(missed)) => {
                    warn!(
                        missed,
                        "a watcher fell behind and lost state events; telling it to read everything again"
                    );
                    return Some(StateEvent::FallbackPoll);
                }
                Err(broadcast::error::TryRecvError::Empty) => {}
                Err(broadcast::error::TryRecvError::Closed) => *source = None,
            }
        }
        if self
            .poll
            .as_ref()
            .is_some_and(|poll| poll.next <= tokio::time::Instant::now())
        {
            self.reschedule();
            return Some(StateEvent::FallbackPoll);
        }
        None
    }

    /// Schedules the next poll, after one has fired. It is due a whole
    /// interval from now, so a watcher that wasn't read for a while
    /// gets one poll and not a backlog. If the clock can't count that
    /// far ahead, the poll is turned off.
    fn reschedule(&mut self) {
        if let Some(poll) = &mut self.poll {
            match tokio::time::Instant::now().checked_add(poll.every) {
                Some(next) => poll.next = next,
                None => self.poll = None,
            }
        }
    }
}

/// Waits for the next event of a client. Never returns for a client
/// that is gone.
async fn recv(
    events: Option<&mut broadcast::Receiver<StateEvent>>,
) -> std::result::Result<StateEvent, broadcast::error::RecvError> {
    match events {
        Some(events) => events.recv().await,
        None => std::future::pending().await,
    }
}

/// Waits until the fallback poll is due. Never returns if the poll is
/// off.
async fn wait_due(poll: Option<&FallbackPoll>) {
    match poll {
        Some(poll) => tokio::time::sleep_until(poll.next).await,
        None => std::future::pending().await,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn quiet() -> StateWatcherConfig {
        StateWatcherConfig {
            fallback_poll_interval: Duration::ZERO,
        }
    }

    /// Checks that a watcher that fell behind is told to read
    /// everything again in place of the events it lost, and then
    /// receives the newest ones, which are still queued. Its stream
    /// ends with the client.
    #[tokio::test]
    async fn a_lagging_watcher_is_told_to_refresh() {
        let (events, behind) = broadcast::channel(2);
        let mut watcher = StateWatcher::from_receivers(Vec::new(), behind, None, &quiet());
        for _ in 0..5 {
            events.send(StateEvent::DaemonStateChanged).unwrap();
        }
        assert_eq!(watcher.next().await, Some(StateEvent::FallbackPoll));
        assert_eq!(watcher.next().await, Some(StateEvent::DaemonStateChanged));
        assert_eq!(watcher.try_next(), Some(StateEvent::DaemonStateChanged));
        assert_eq!(watcher.try_next(), None);
        for _ in 0..5 {
            events.send(StateEvent::DaemonStateChanged).unwrap();
        }
        assert_eq!(watcher.try_next(), Some(StateEvent::FallbackPoll));
        // With the client gone, the stream ends once it is drained.
        drop(events);
        assert_eq!(watcher.next().await, Some(StateEvent::DaemonStateChanged));
        assert_eq!(watcher.next().await, Some(StateEvent::DaemonStateChanged));
        assert_eq!(watcher.next().await, None);
    }

    /// Checks that the events a watcher is handed when it starts come
    /// before any it receives afterward. With the fallback poll on, its
    /// stream still ends with its clients.
    #[tokio::test]
    async fn a_watcher_hands_over_what_already_holds_first() {
        let (events, receiver) = broadcast::channel(4);
        let (tray_events, tray_heard) = broadcast::channel(4);
        let mut watcher = StateWatcher::from_receivers(
            vec![StateEvent::DaemonAppeared],
            receiver,
            Some(tray_heard),
            &StateWatcherConfig::default(),
        );
        events.send(StateEvent::DaemonDisappeared).unwrap();
        assert_eq!(watcher.next().await, Some(StateEvent::DaemonAppeared));
        assert_eq!(watcher.next().await, Some(StateEvent::DaemonDisappeared));
        drop(events);
        tray_events.send(StateEvent::TrayAppeared).unwrap();
        assert_eq!(watcher.next().await, Some(StateEvent::TrayAppeared));
        drop(tray_events);
        assert_eq!(watcher.next().await, None);
    }

    /// Checks that the fallback poll fires once for a period in which
    /// the watcher wasn't read, however long, and that `try_next`
    /// returns it too.
    #[tokio::test]
    async fn the_poll_fires_once_however_long_it_waited() {
        let (_events, receiver) = broadcast::channel(4);
        let config = StateWatcherConfig {
            fallback_poll_interval: Duration::from_millis(50),
        };
        let mut watcher = StateWatcher::from_receivers(Vec::new(), receiver, None, &config);
        assert_eq!(watcher.try_next(), None);
        tokio::time::sleep(Duration::from_millis(300)).await;
        assert_eq!(watcher.try_next(), Some(StateEvent::FallbackPoll));
        assert_eq!(watcher.try_next(), None);
        assert_eq!(watcher.next().await, Some(StateEvent::FallbackPoll));
    }

    /// Checks that an interval too long for the clock to count ahead
    /// turns the fallback poll off, as zero does, and that the watcher
    /// otherwise works like any other.
    #[tokio::test]
    async fn an_interval_too_long_to_count_is_the_poll_off() {
        let (events, receiver) = broadcast::channel(4);
        let config = StateWatcherConfig {
            fallback_poll_interval: Duration::MAX,
        };
        let mut watcher = StateWatcher::from_receivers(Vec::new(), receiver, None, &config);
        assert_eq!(watcher.try_next(), None);
        events.send(StateEvent::DaemonStateChanged).unwrap();
        assert_eq!(watcher.next().await, Some(StateEvent::DaemonStateChanged));
        drop(events);
        assert_eq!(watcher.next().await, None);
    }

    /// Checks that a fallback poll is the last one if the clock can't
    /// count ahead to the next.
    #[tokio::test]
    async fn a_poll_with_no_time_for_another_is_the_last() {
        let (_events, receiver) = broadcast::channel(4);
        let mut watcher = StateWatcher {
            replay: VecDeque::new(),
            daemon: Some(receiver),
            tray: None,
            poll: Some(FallbackPoll {
                every: Duration::MAX,
                next: tokio::time::Instant::now(),
            }),
        };
        assert_eq!(watcher.try_next(), Some(StateEvent::FallbackPoll));
        assert_eq!(watcher.try_next(), None);
    }
}
