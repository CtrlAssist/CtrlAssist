//! CtrlAssist's daemon: the control side.
//!
//! It owns the input thread and serves the control plane on a Unix socket
//! in the user's runtime directory: the pads it knows, the profiles it
//! keeps and the setups that run them, as state and rpcs.

mod audio;
mod blacklist;
mod book;
pub mod bus;
mod copied;
pub mod durable;
mod hider_socket;
mod hiding;
mod hotplug;
pub mod logging;
mod mirror;
mod profiles;
mod reactor;
mod seat;
pub mod service;
mod setups;
mod store;
mod streams;

use std::ffi::OsString;
use std::fs::OpenOptions;
use std::os::unix::fs::DirBuilderExt;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

use anyhow::{Context, Result, anyhow};
use ctrlassist_device::{Database, InputThread, Report};
use ctrlassist_protocol::profile::Identity;
use ctrlassist_protocol::{VERSION, bootstrap, keys, payload};
use tokio::sync::{mpsc, oneshot};
use tokio::task::JoinHandle;
use tracing::{error, info, warn};
use zenoh::Session;
use zenoh::liveliness::LivelinessToken;

use audio::AudioThread;
use blacklist::Blacklist;
use book::Book;
use hider_socket::SocketWatch;
use hiding::Hiding;
use hotplug::Watch;
use profiles::Profiles;
use reactor::{Reactor, Rpcs};
use store::Store;

/// Where a daemon keeps what it needs.
#[derive(Clone, Debug)]
pub struct Paths {
    /// The socket it listens on.
    pub socket: PathBuf,
    /// The directory for what it remembers between runs.
    pub state: PathBuf,
    /// The directory for what the user had it keep: the profiles.
    pub config: PathBuf,
    /// The hiding service's socket.
    pub hider: PathBuf,
    /// Steam's `config.vdf` files, one per way Steam may be installed:
    /// where the hiding service isn't there, a setup's pads are added to
    /// the controller blacklist in each that exists. None leaves Steam's
    /// files alone.
    pub steam: Vec<PathBuf>,
    /// Whether to take the tests' fake pads for pads to play with. A
    /// daemon in use doesn't: a test run beside it would fill its list
    /// of pads and start its profiles.
    pub test_pads: bool,
    /// Where PipeWire's server listens, through which the setups' audio
    /// goes, or why there can be no audio.
    pub audio: Result<PathBuf, String>,
}

/// One of the user's own directories can't be found: neither its
/// variable nor `HOME` is set to an absolute path.
#[derive(Clone, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub struct NoUserDirectory {
    variable: &'static str,
    kind: &'static str,
}

impl std::fmt::Display for NoUserDirectory {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(
            f,
            "neither {} nor HOME is set to an absolute path, so there is no default {} directory",
            self.variable, self.kind
        )
    }
}

impl std::error::Error for NoUserDirectory {}

/// The directory `variable` holds, if that is an absolute path, or
/// `fallback` under `home`, if that is one. None with neither: no
/// directory users share stands in for one of the user's own, where
/// another user could leave files to be read as this user's.
fn user_directory(
    variable: Option<OsString>,
    home: Option<OsString>,
    fallback: &str,
) -> Option<PathBuf> {
    let absolute =
        |value: Option<OsString>| value.map(PathBuf::from).filter(|path| path.is_absolute());
    absolute(variable).or_else(|| absolute(home).map(|home| home.join(fallback)))
}

/// Where a daemon keeps what it remembers between runs when it isn't
/// told: `$XDG_STATE_HOME/ctrlassist`, or `~/.local/state/ctrlassist`
/// where that isn't set.
///
/// # Errors
///
/// Fails if neither `XDG_STATE_HOME` nor `HOME` is set to an absolute
/// path.
pub fn default_state_dir() -> Result<PathBuf, NoUserDirectory> {
    user_directory(
        std::env::var_os("XDG_STATE_HOME"),
        std::env::var_os("HOME"),
        ".local/state",
    )
    .map(|directory| directory.join("ctrlassist"))
    .ok_or(NoUserDirectory {
        variable: "XDG_STATE_HOME",
        kind: "state",
    })
}

/// Where a daemon keeps the profiles when it isn't told, and where the
/// tray and the window keep their own files beside them:
/// `$XDG_CONFIG_HOME/ctrlassist`, or `~/.config/ctrlassist` where that
/// isn't set.
///
/// # Errors
///
/// Fails if neither `XDG_CONFIG_HOME` nor `HOME` is set to an absolute
/// path.
pub fn default_config_dir() -> Result<PathBuf, NoUserDirectory> {
    user_directory(
        std::env::var_os("XDG_CONFIG_HOME"),
        std::env::var_os("HOME"),
        ".config",
    )
    .map(|directory| directory.join("ctrlassist"))
    .ok_or(NoUserDirectory {
        variable: "XDG_CONFIG_HOME",
        kind: "configuration",
    })
}

/// The hiding service's socket, where its package puts it.
#[must_use]
pub fn default_hider_socket() -> PathBuf {
    PathBuf::from(ctrlassist_hider::SOCKET_PATH)
}

/// The path a command was `given` for `flag`, or else the default.
///
/// # Errors
///
/// Fails if nothing was given and there is no default, saying why there
/// is none and naming the flag that gives one.
pub fn given_or<E: std::fmt::Display>(
    given: Option<PathBuf>,
    default: impl FnOnce() -> Result<PathBuf, E>,
    flag: &str,
) -> Result<PathBuf> {
    match given {
        Some(given) => Ok(given),
        None => default().map_err(|error| anyhow!("{error}: pass {flag}")),
    }
}

/// Where Steam's configuration may be, for a user whose home is `home`,
/// each place once: under the data directory this process was given
/// (`XDG_DATA_HOME`) and the one the user's session has, which differ
/// where the daemon runs in a Flatpak, whose own data directory Flatpak
/// names in the first and the session's, if the session set one, in
/// `HOST_XDG_DATA_HOME`; under the home directory, which is where the
/// session's is when it set none; and where Steam's own Flatpak keeps
/// it.
fn steam_configs(
    home: Option<&Path>,
    data_home: Option<&Path>,
    host_data_home: Option<&Path>,
) -> Vec<PathBuf> {
    let config = "Steam/config/config.vdf";
    let under_home = |directory: &str| home.map(|home| home.join(directory));
    let mut configs = Vec::new();
    for data in [
        data_home.map(Path::to_path_buf),
        host_data_home.map(Path::to_path_buf),
        under_home(".local/share"),
        under_home(".var/app/com.valvesoftware.Steam/.local/share"),
    ]
    .into_iter()
    .flatten()
    {
        let config = data.join(config);
        if !configs.contains(&config) {
            configs.push(config);
        }
    }
    configs
}

/// Where Steam's configuration may be for the user this process runs
/// as.
pub(crate) fn steam_for_user() -> Vec<PathBuf> {
    let absolute = |variable: &str| {
        std::env::var_os(variable)
            .map(PathBuf::from)
            .filter(|path| path.is_absolute())
    };
    steam_configs(
        absolute("HOME").as_deref(),
        absolute("XDG_DATA_HOME").as_deref(),
        absolute("HOST_XDG_DATA_HOME").as_deref(),
    )
}

/// A running daemon.
#[must_use = "dropping the daemon withdraws its liveliness token and stops the input thread, which removes every virtual pad"]
pub struct Daemon {
    /// What the daemon has in Steam's controller blacklist, taken out
    /// as it stops.
    blacklist: Arc<Blacklist>,
    // Declared in the order a daemon dropped without being stopped tears
    // them down: the token first, so a client sees the daemon gone
    // before what it served goes. One that is stopped answers what it
    // holds first; see `stop`.
    alive: LivelinessToken,
    stop: oneshot::Sender<()>,
    /// The reactor, until it is seen to have ended.
    reactor: Option<JoinHandle<()>>,
    /// The watch for pads; none where udev wasn't running as the daemon
    /// started.
    watch: Option<Watch>,
    /// The watch on where the hiding service's socket is made, if it
    /// could be started.
    socket_watch: Option<SocketWatch>,
    /// The watch on logind's seats, if it could be started.
    seat_watch: Option<seat::SeatWatch>,
    session: Session,
    input: Arc<InputThread>,
}

impl std::fmt::Debug for Daemon {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Daemon")
            .field("realtime", &self.input.is_realtime())
            .finish_non_exhaustive()
    }
}

/// The controller database: the snapshot built in, under the user's own
/// `gamecontrollerdb.txt` in the configuration directory, if there is
/// one.
fn database(config: &Path) -> Database {
    let bundled = Database::bundled();
    let path = config.join("gamecontrollerdb.txt");
    match std::fs::read_to_string(&path) {
        Ok(text) => {
            let own = Database::parse(&text);
            info!(path = %path.display(), layouts = own.len(), skipped = own.skipped(), "the user's controller database is laid over the built-in one");
            bundled.overlaid(own)
        }
        Err(error) => {
            if error.kind() != std::io::ErrorKind::NotFound {
                warn!(path = %path.display(), %error, "the user's controller database can't be read; using the built-in one alone");
            }
            bundled
        }
    }
}

/// What the device crate calls an identity a profile names.
pub(crate) fn device_identity(identity: Identity) -> ctrlassist_device::Identity {
    match identity {
        Identity::Generic => ctrlassist_device::Identity::Generic,
        Identity::Xbox => ctrlassist_device::Identity::Xbox,
        Identity::DualSense => ctrlassist_device::Identity::DualSense,
        Identity::SteamController => ctrlassist_device::Identity::SteamController,
    }
}

/// The most taps a daemon may have left unread. The queue the input
/// thread's reports arrive in has no bound, so that a report that hands
/// something back is never dropped; a tap hands nothing back, and one a
/// game can cause many times a second, so past this a tap is dropped
/// before it is queued, and the reactor falling behind costs it taps,
/// never memory.
const UNREAD_TAPS: usize = 1024;

/// Where the input thread's reports arrive for a daemon to read: the
/// queue the input thread's own forwarding thread fills.
#[derive(Debug)]
pub struct Reports {
    queue: mpsc::UnboundedReceiver<Report>,
    /// How many taps are queued and not yet read.
    taps: Arc<AtomicUsize>,
}

impl Reports {
    /// The next report, waiting for one: none once nothing can send any
    /// more.
    pub(crate) async fn recv(&mut self) -> Option<Report> {
        let report = self.queue.recv().await?;
        if matches!(report, Report::Tapped { .. }) {
            self.taps.fetch_sub(1, Ordering::Relaxed);
        }
        Some(report)
    }
}

/// A queue for the input thread's reports: what puts a report in it, on
/// the input thread's forwarding thread, and where reports come out.
fn report_queue() -> (impl FnMut(Report) + Send + 'static, Reports) {
    let (reported, queue) = mpsc::unbounded_channel();
    let taps = Arc::new(AtomicUsize::new(0));
    let unread = Arc::clone(&taps);
    let deliver = move |report: Report| {
        if matches!(report, Report::Tapped { .. }) {
            // Counted before it is queued, so the reader never counts
            // down what wasn't counted up; one past the bound is counted
            // down again here, this being the only thread that counts up.
            if unread.fetch_add(1, Ordering::Relaxed) >= UNREAD_TAPS {
                unread.fetch_sub(1, Ordering::Relaxed);
                return;
            }
        }
        // Not read any more, the daemon having stopped: dropped here,
        // off the input thread.
        let _ = reported.send(report);
    };
    (deliver, Reports { queue, taps })
}

impl Daemon {
    /// Starts the input thread a daemon runs around, with where its
    /// reports arrive. Made by the caller before any async runtime
    /// exists, as the thread asks for real-time scheduling for itself
    /// alone; nothing it does needs a runtime.
    ///
    /// # Errors
    ///
    /// Fails if the input thread can't start.
    pub fn input_thread() -> std::io::Result<(InputThread, Reports)> {
        let (deliver, reports) = report_queue();
        let input = InputThread::spawn_with(deliver)?;
        Ok((input, reports))
    }

    /// Starts the daemon at `paths`, around an input thread that is
    /// already running, and what it reports, both from
    /// [`input_thread`](Self::input_thread).
    ///
    /// # Errors
    ///
    /// Fails if the socket's directory can't be made, another daemon
    /// holds the socket, udev can't be watched, or zenoh refuses a
    /// declaration.
    pub async fn start(paths: &Paths, input: InputThread, reports: Reports) -> Result<Self> {
        let input = Arc::new(input);
        let socket: &Path = &paths.socket;
        if let Some(directory) = socket.parent() {
            // The user's alone: who can reach the socket is who can open
            // this directory.
            std::fs::DirBuilder::new()
                .recursive(true)
                .mode(0o700)
                .create(directory)
                .with_context(|| format!("creating {}", directory.display()))?;
        }
        let session = zenoh::open(bootstrap::router_config(socket)?)
            .await
            .map_err(|error| {
                anyhow!("opening the control plane on {}: {error}", socket.display())
            })?;

        let rpcs = Rpcs::declare(&session)
            .await
            .map_err(|error| anyhow!("declaring the daemon's rpcs: {error}"))?;

        // What the daemon keeps on disk, read off the runtime's workers.
        let (config, state) = (paths.config.clone(), paths.state.clone());
        let ((store, known), profiles, copied, database) = tokio::task::spawn_blocking(move || {
            (
                Store::open(&state),
                Profiles::open(&config.join("profiles")),
                copied::Copied::open(&state),
                database(&config),
            )
        })
        .await
        .context("reading what the daemon keeps")?;
        // The pads remembered, then the pads connected now.
        let (changes, seen) = mpsc::unbounded_channel();
        let socket_changes = changes.clone();
        let audio_changes = changes.clone();
        let seat_changes = changes.clone();
        // What says a pad's raw node is about to be held goes on the same
        // queue as what udev says, ahead of what the holding causes.
        let holds = hotplug::Holds::new(changes.clone());
        let state_dir = paths.state.clone();
        let started = tokio::task::spawn_blocking(move || Watch::start(changes))
            .await
            .context("starting the hotplug watch")?;
        // Without udev, or in a sandbox that keeps udev from being heard,
        // no pad is announced, none can be opened and none can be made,
        // and nothing here changes that: the daemon runs all the same,
        // for what it can still be asked, and says so.
        let (watch, now) = match started {
            Ok((watch, now)) => (Some(watch), now),
            Err(error)
                if ctrlassist_device::NotAnnounced::of(&error)
                    .is_some_and(ctrlassist_device::NotAnnounced::is_of_udev) =>
            {
                warn!(
                    %error,
                    "no pad will be seen and no setup can start until the daemon is started again where udev runs and can be heard"
                );
                (None, Vec::new())
            }
            Err(error) => return Err(error).context("watching udev for pads"),
        };
        // Looked for off the way to being up, once the reactor runs: a
        // service that doesn't answer holds up nothing but the setups
        // that need it. Looked for again each time its socket is made
        // while it isn't known to be there, which is watched for from before the first look, so that one
        // made between the two is heard.
        let hiding = Hiding::new(&paths.hider);
        let socket_watch = SocketWatch::start(&paths.hider, socket_changes)
            .inspect_err(|error| {
                warn!(%error, "the hiding service's socket can't be watched; the service is looked for only when it is next needed");
            })
            .ok();
        let seat_watch = seat::SeatWatch::start(seat_changes)
            .inspect_err(|error| {
                warn!(%error, "logind's seats can't be watched; a seat changing hands isn't heard");
            })
            .ok();
        let mechanism = hiding.mechanism();
        let hider_version = hiding.service_release();
        let mut reactor = Reactor::new(
            session.clone(),
            Book::new(known),
            store,
            profiles,
            Arc::clone(&input),
            database,
            hiding,
            copied,
            holds,
        );
        reactor.test_pads = paths.test_pads;
        // It connects to nothing until a setup wants audio.
        let audio = paths.audio.clone().and_then(|server| {
            AudioThread::start(server, audio_changes)
                .map_err(|error| format!("its thread can't be started: {error}"))
        });
        let audio = match audio {
            Ok(thread) => {
                reactor.audio = Some(thread);
                payload::Audio::Idle
            }
            Err(reason) => {
                info!(reason, "there is no audio");
                payload::Audio::Off { reason }
            }
        };
        let (steam, state) = (paths.steam.clone(), paths.state.clone());
        let blacklist = tokio::task::spawn_blocking(move || Blacklist::open(steam, &state))
            .await
            .context("reading what was left in Steam's controller blacklist")?;
        let blacklist = Arc::new(blacklist);
        reactor.blacklist = Arc::clone(&blacklist);

        // What games ask of the virtual pads and what the pads are told
        // is said only where it would be logged.
        input.tap(tracing::enabled!(tracing::Level::DEBUG));
        let realtime = input.is_realtime();
        let state = payload::Daemon {
            version: VERSION.to_string(),
            realtime,
            hiding: mechanism,
            config: paths.config.display().to_string(),
            hider_version,
            audio,
        };
        // Whether this process may make a virtual pad at all: every
        // identity needs uinput, for the pad itself or to read it back.
        let uinput = OpenOptions::new().write(true).open("/dev/uinput").is_ok();
        let published = async {
            reactor.publish_daemon(state.clone()).await?;
            reactor.publish_identities().await?;
            reactor.publish_pads().await?;
            reactor.publish_profiles().await
        };
        published
            .await
            .map_err(|error| anyhow!("publishing the daemon's state: {error}"))?;
        reactor.look_for_the_hiding_service();
        for pad in now {
            reactor.saw(pad).await;
        }
        // Profiles that start by themselves, now that every pad already
        // connected is known. One that hides its pads waits, as it
        // starts, for the hiding service to have been looked for.
        reactor.start_what_can(None).await;
        if !realtime {
            warn!("real-time scheduling was refused; input latency under load is not dependable");
        }
        if !uinput {
            warn!("/dev/uinput can't be opened; no virtual pad can be made until it can");
        }

        // The token is what clients take as "the daemon is there": every
        // rpc is declared and every key published by now, and a query
        // that arrives waits in its queryable's queue for the reactor. It
        // goes before the reactor is spawned, since nothing else answers
        // a query: no reply can reach a client ahead of the token, and a
        // command that takes an answer without a token for a daemon that
        // is stopping is never told that of one that is starting.
        let alive = match session
            .liveliness()
            .declare_token(keys::daemon_alive())
            .await
        {
            Ok(alive) => alive,
            Err(error) => {
                // The look for the hiding service, and any start sent off,
                // ask it nothing more: what they wait on is hung up.
                reactor.hiding.close();
                return Err(anyhow!("declaring the daemon's liveliness: {error}"));
            }
        };
        let (stop, stopped) = oneshot::channel();
        // Where a game-streaming host asks about a stream's pads.
        let streams = streams::listen(socket.with_file_name(ctrlassist_protocol::stream::SOCKET));
        let reactor = tokio::spawn(reactor.run(rpcs, seen, streams, reports, stopped));
        info!(socket = %socket.display(), state = %state_dir.display(), version = VERSION, realtime, "the daemon is up");
        Ok(Self {
            blacklist,
            alive,
            stop,
            reactor: Some(reactor),
            watch,
            socket_watch,
            seat_watch,
            session,
            input,
        })
    }

    /// Whether the input thread was granted real-time scheduling.
    #[must_use]
    pub fn is_realtime(&self) -> bool {
        self.input.is_realtime()
    }

    /// Waits for the daemon's reactor to end by itself, which it does
    /// only if something in it panicked or the input thread ended: the
    /// daemon serves nothing from then on, though clients still see it
    /// there, and is to be stopped. Never returns while the reactor runs.
    pub async fn ended(&mut self) {
        let Some(reactor) = &mut self.reactor else {
            return std::future::pending().await;
        };
        let ended = reactor.await;
        self.reactor = None;
        match ended {
            Ok(()) => error!("the daemon's reactor ended by itself"),
            Err(error) => error!(%error, "the daemon's reactor ended by itself"),
        }
    }

    /// Stops the daemon: what it holds and has queued is answered that it
    /// is stopping, then clients see it gone, then the control plane
    /// closes, then the input thread stops and its virtual pads go.
    pub async fn stop(self) {
        let Self {
            blacklist,
            alive,
            stop,
            reactor,
            watch,
            socket_watch,
            seat_watch,
            session,
            input,
        } = self;
        // The reactor first, which ends when told, or when its sender is
        // gone, answering every rpc it holds or has queued that the
        // daemon is stopping, and waiting on nothing. The token goes
        // after: a client waiting on a write ends its wait at whichever
        // reaches it first, the answer or the token's going, and would
        // otherwise take a daemon stopping for one that went away. A
        // query that comes in between finds nothing to answer it, which
        // ends its call unanswered.
        drop(stop);
        if let Some(reactor) = reactor
            && let Err(error) = reactor.await
        {
            error!(%error, "the daemon's reactor panicked as it stopped");
        }
        if let Err(error) = alive.undeclare().await {
            warn!(%error, "withdrawing the daemon's liveliness failed");
        }
        if let Err(error) = session.close().await {
            warn!(%error, "closing the control plane failed");
        }
        // Joins both threads, off the runtime's workers. The reactor's
        // hold on the input thread went with the reactor.
        let _ = tokio::task::spawn_blocking(move || {
            drop(watch);
            drop(socket_watch);
            drop(seat_watch);
            drop(input);
            // Nothing runs any more: Steam is left as it was found.
            blacklist.clear();
        })
        .await;
        info!("the daemon has stopped");
    }
}

#[cfg(test)]
mod tests {
    use ctrlassist_core::{Graph, Level, SourceId};
    use ctrlassist_device::{Setup, SetupId, Tap};
    use ctrlassist_protocol::profile::Profile;

    use super::*;

    /// One of the user's directories is where its variable says, or
    /// under the home directory, or nowhere: a value that isn't an
    /// absolute path counts as unset, and no shared directory stands in.
    #[test]
    fn a_user_directory_is_the_user_s_own_or_none() {
        let some = |value: &str| Some(OsString::from(value));
        assert_eq!(
            user_directory(some("/srv/state"), some("/home/sam"), ".local/state"),
            Some(PathBuf::from("/srv/state"))
        );
        for unset in [None, some(""), some("state")] {
            assert_eq!(
                user_directory(unset.clone(), some("/home/sam"), ".local/state"),
                Some(PathBuf::from("/home/sam/.local/state"))
            );
            for homeless in [None, some(""), some("sam")] {
                assert_eq!(user_directory(unset.clone(), homeless, ".config"), None);
            }
        }
    }

    /// A path a command wasn't given is the default, and with no default
    /// the refusal says why there is none and names the flag.
    #[test]
    fn a_path_not_given_and_without_a_default_is_refused_by_its_flag() {
        let given = PathBuf::from("/srv/pads.sock");
        let default = PathBuf::from("/run/user/1000/ctrlassist/zenoh.sock");
        let found = || Ok::<_, NoUserDirectory>(default.clone());
        let none = || {
            Err(NoUserDirectory {
                variable: "XDG_STATE_HOME",
                kind: "state",
            })
        };
        assert_eq!(
            given_or(Some(given.clone()), found, "--socket").unwrap(),
            given
        );
        assert_eq!(
            given_or(Some(given.clone()), none, "--socket").unwrap(),
            given
        );
        assert_eq!(given_or(None, found, "--socket").unwrap(), default);
        let refusal = given_or(None, none, "--state-dir").unwrap_err().to_string();
        assert_eq!(
            refusal,
            "neither XDG_STATE_HOME nor HOME is set to an absolute path, so there is no default state directory: pass --state-dir"
        );
    }

    #[test]
    fn steam_is_looked_for_in_the_session_s_directories_and_in_its_flatpak_s() {
        let home = Path::new("/home/sam");
        let own = "/home/sam/.local/share/Steam/config/config.vdf";
        let flatpak =
            "/home/sam/.var/app/com.valvesoftware.Steam/.local/share/Steam/config/config.vdf";
        let paths = |configs: Vec<PathBuf>| -> Vec<String> {
            configs
                .iter()
                .map(|config| config.display().to_string())
                .collect()
        };
        // A session that sets nothing, and one that names the default.
        assert_eq!(paths(steam_configs(Some(home), None, None)), [own, flatpak]);
        let default = Path::new("/home/sam/.local/share");
        assert_eq!(
            paths(steam_configs(Some(home), Some(default), None)),
            [own, flatpak]
        );
        // A session with a data directory of its own.
        let data = Path::new("/data/sam");
        assert_eq!(
            paths(steam_configs(Some(home), Some(data), None)),
            ["/data/sam/Steam/config/config.vdf", own, flatpak]
        );
        // In a Flatpak: the app's own data directory, where no Steam is,
        // then the session's, which Flatpak names only if the session
        // set one.
        let app = Path::new("/home/sam/.var/app/io.github.ctrlassist.CtrlAssist/data");
        assert_eq!(
            paths(steam_configs(Some(home), Some(app), Some(data))),
            [
                "/home/sam/.var/app/io.github.ctrlassist.CtrlAssist/data/Steam/config/config.vdf",
                "/data/sam/Steam/config/config.vdf",
                own,
                flatpak
            ]
        );
        assert_eq!(
            paths(steam_configs(Some(home), Some(app), None)),
            [
                "/home/sam/.var/app/io.github.ctrlassist.CtrlAssist/data/Steam/config/config.vdf",
                own,
                flatpak
            ]
        );
        assert!(steam_configs(None, None, None).is_empty());
    }

    fn tapped() -> Report {
        Report::Tapped {
            setup: SetupId(1),
            tap: Tap::Told {
                source: SourceId(0),
                level: Level::default(),
            },
        }
    }

    /// A setup as the input thread hands one back.
    fn stopped() -> Report {
        let plan = Profile::check("mode = \"unicast\"\npad = \"0a:1b:2c:3d:4e:14\"\n").unwrap();
        let graph = Graph::build(plan.graph).unwrap();
        Report::Stopped(
            SetupId(1),
            Box::new(Setup::new(graph, vec![None], Vec::new())),
        )
    }

    /// Taps the reactor hasn't read are kept up to a bound, and past it
    /// dropped; a report that hands something back is queued whatever
    /// the taps, and a tap read makes room for another.
    #[tokio::test]
    async fn unread_taps_have_a_bound_and_nothing_handed_back_is_dropped() {
        let (mut deliver, mut reports) = report_queue();
        for _ in 0..UNREAD_TAPS + 100 {
            deliver(tapped());
        }
        deliver(stopped());
        deliver(tapped());
        for _ in 0..UNREAD_TAPS {
            assert!(matches!(reports.recv().await, Some(Report::Tapped { .. })));
        }
        assert!(
            matches!(reports.recv().await, Some(Report::Stopped(..))),
            "handed back after the taps that fit, and with no tap after it"
        );
        // Every tap read, there is room again.
        deliver(tapped());
        assert!(matches!(reports.recv().await, Some(Report::Tapped { .. })));
        drop(deliver);
        assert!(reports.recv().await.is_none(), "nothing else was queued");
    }
}
