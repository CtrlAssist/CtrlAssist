//! Opening a session on the daemon's socket: a single attempt, zenoh's
//! own retrying open, and the rule for choosing between them.

use std::future::Future;
use std::path::{Path, PathBuf};

use ctrlassist_protocol::bootstrap;
use tokio::sync::{oneshot, watch};
use tracing::{debug, error, warn};
use zenoh::{Config, Session};

use super::ConnectionState;
use super::socket::WatchSocket;

/// The outcome of one attempt to open a session.
#[derive(Debug)]
pub(super) enum OpenOutcome<S> {
    Opened(S),
    /// Nothing is listening: the socket's file is absent, or no process
    /// is behind it.
    NoListener,
    /// Something accepted the socket connection but didn't admit the
    /// session, or the attempt failed some other way.
    Unresponsive,
}

/// Opens sessions. A trait so the waiting logic can be tested without
/// zenoh.
pub(super) trait OpenSession {
    type Opened;

    /// Makes one attempt, which fails at once if nothing is listening.
    async fn try_open(&self) -> OpenOutcome<Self::Opened>;

    /// Opens with zenoh's own retry, returning when a router admits the
    /// session. Returns `None` if the open can't be started, or zenoh
    /// gives up.
    async fn open_retrying(&self) -> Option<Self::Opened>;
}

/// Opens zenoh sessions in client mode on the daemon's socket.
pub(super) struct ZenohOpener {
    socket: PathBuf,
    once: Config,
    retrying: Config,
}

impl ZenohOpener {
    /// Creates an opener for `socket`.
    ///
    /// # Errors
    ///
    /// Fails if `socket` can't be a zenoh endpoint.
    pub(super) fn new(socket: &Path) -> Result<Self, bootstrap::ConfigError> {
        Ok(Self {
            socket: socket.to_path_buf(),
            once: bootstrap::client_config(socket)?,
            retrying: bootstrap::client_config_retrying(socket)?,
        })
    }
}

/// Runs `work` on a dedicated thread and returns its result, or `None`
/// if the thread can't be spawned.
///
/// `zenoh::open` blocks its thread until it has an answer. A stalled
/// daemon answers late, and an open told to wait for a daemon that
/// isn't there never answers. On a runtime thread that would hold the
/// thread, and the runtime would wait for it at shutdown.
///
/// The thread outlives a caller that stops waiting, because an open
/// can't be canceled. One told to wait keeps retrying until a daemon
/// admits it, and the session it then opens is closed at once.
async fn run_on_thread<T: Send + 'static>(
    work: impl Future<Output = T> + Send + 'static,
) -> Option<T> {
    let (done, returns) = oneshot::channel();
    let runtime = tokio::runtime::Handle::current();
    let spawned = std::thread::Builder::new()
        .name("ctrlassist-open".into())
        .spawn(move || {
            // Nobody is waiting once the wait was dropped, and what was
            // opened for it goes here.
            let _ = done.send(runtime.block_on(work));
        });
    if let Err(error) = spawned {
        warn!(%error, "no thread to open a session to the daemon on");
        return None;
    }
    returns.await.ok()
}

impl OpenSession for ZenohOpener {
    type Opened = Session;

    async fn try_open(&self) -> OpenOutcome<Session> {
        let (config, socket) = (self.once.clone(), self.socket.clone());
        let outcome = run_on_thread(async move {
            if let Ok(session) = zenoh::open(config).await {
                return OpenOutcome::Opened(session);
            }
            // zenoh says only that it failed. Whether anybody is there
            // is the socket's own to say: a connection taken or left
            // waiting is somebody, as a daemon that is stalled, and one
            // refused or with no file to go to is nobody.
            match std::os::unix::net::UnixStream::connect(&socket) {
                Err(error)
                    if matches!(
                        error.kind(),
                        std::io::ErrorKind::NotFound | std::io::ErrorKind::ConnectionRefused
                    ) =>
                {
                    OpenOutcome::NoListener
                }
                Ok(_) | Err(_) => OpenOutcome::Unresponsive,
            }
        });
        outcome.await.unwrap_or(OpenOutcome::Unresponsive)
    }

    async fn open_retrying(&self) -> Option<Session> {
        let config = self.retrying.clone();
        let opened = run_on_thread(async move {
            zenoh::open(config)
                .await
                .map_err(|error| debug!(%error, "zenoh gave up trying for the daemon"))
                .ok()
        });
        opened.await.flatten()
    }
}

/// What is known of the socket's file since the last attempt.
enum SocketFile {
    Absent,
    Created,
    /// The watch has failed, so the file's creation can't be observed.
    Unwatched,
}

/// Opens the next session, updating `state` after each attempt:
/// `NoDaemon` if nothing is listening, `Connecting` if something is
/// there but didn't admit the session.
///
/// Makes a single attempt first. If nothing is listening, waits for the
/// socket's file to be created and tries again. zenoh's retrying open
/// is used where no event says when to try next:
///
/// - something is there but didn't admit the session;
/// - the file was created since the last attempt, so a refusal came too
///   soon after it for the daemon to be absent;
/// - the file's creation can't be observed.
///
/// The file is still watched meanwhile, so a daemon that starts is
/// tried at once and not at zenoh's next retry. The retrying open is
/// started once and awaited across every later attempt. If a session
/// is opened another way first, it carries on alone, as
/// [`run_on_thread`] describes.
pub(super) async fn open_next_session<O: OpenSession>(
    opener: &O,
    socket: &mut impl WatchSocket,
    state: &watch::Sender<ConnectionState>,
) -> O::Opened {
    // Not begun until it is first waited on.
    let trying = opener.open_retrying();
    tokio::pin!(trying);
    let mut can_try = true;
    let mut file = SocketFile::Absent;
    loop {
        let somebody = match opener.try_open().await {
            OpenOutcome::Opened(opened) => return opened,
            OpenOutcome::Unresponsive => true,
            OpenOutcome::NoListener => false,
        };
        state.send_if_modified(|state| {
            let found = matches!(state, ConnectionState::NoDaemon) == somebody;
            *state = if somebody {
                ConnectionState::Connecting
            } else {
                ConnectionState::NoDaemon
            };
            found
        });
        let by_zenoh = can_try && (somebody || !matches!(file, SocketFile::Absent));
        let by_file = !matches!(file, SocketFile::Unwatched);
        if !by_zenoh && !by_file {
            error!(
                "the daemon can be waited for neither by its socket's file nor by zenoh: this client stays without one"
            );
            std::future::pending::<()>().await;
        }
        tokio::select! {
            opened = &mut trying, if by_zenoh => match opened {
                Some(opened) => return opened,
                None => {
                    warn!("the daemon can't be waited for by zenoh");
                    can_try = false;
                }
            },
            made = socket.wait_created(), if by_file => {
                file = if made { SocketFile::Created } else { SocketFile::Unwatched };
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Mutex;
    use std::sync::atomic::{AtomicUsize, Ordering};
    use std::time::Duration;

    use tokio::sync::mpsc;

    use super::*;

    const BRIEF: Duration = Duration::from_millis(50);

    /// An opener whose single attempts have the outcomes a test gives
    /// it, and which counts the attempts. Its retrying open is admitted
    /// when the test says so, or can't be started at all.
    struct Tries {
        /// The outcome of each single attempt, in order. Any attempt
        /// after the last finds no listener.
        at_once: Mutex<Vec<OpenOutcome<&'static str>>>,
        tried_at_once: AtomicUsize,
        kept_trying: AtomicUsize,
        let_in: Option<tokio::sync::Notify>,
    }

    const LET_IN: OpenOutcome<&str> = OpenOutcome::Opened("at once");

    impl Tries {
        fn answering(at_once: impl IntoIterator<Item = OpenOutcome<&'static str>>) -> Self {
            let mut at_once: Vec<_> = at_once.into_iter().collect();
            at_once.reverse();
            Self {
                at_once: Mutex::new(at_once),
                tried_at_once: AtomicUsize::new(0),
                kept_trying: AtomicUsize::new(0),
                let_in: Some(tokio::sync::Notify::new()),
            }
        }

        fn tried(&self) -> (usize, usize) {
            (
                self.tried_at_once.load(Ordering::Relaxed),
                self.kept_trying.load(Ordering::Relaxed),
            )
        }
    }

    impl OpenSession for Tries {
        type Opened = &'static str;

        async fn try_open(&self) -> OpenOutcome<&'static str> {
            self.tried_at_once.fetch_add(1, Ordering::Relaxed);
            self.at_once
                .lock()
                .unwrap()
                .pop()
                .unwrap_or(OpenOutcome::NoListener)
        }

        async fn open_retrying(&self) -> Option<&'static str> {
            self.kept_trying.fetch_add(1, Ordering::Relaxed);
            self.let_in.as_ref()?.notified().await;
            Some("trying")
        }
    }

    /// A stand-in for the socket's watch, whose file is created each
    /// time a test says so.
    struct Made {
        makings: mpsc::UnboundedReceiver<()>,
        waited: usize,
    }

    fn made() -> (mpsc::UnboundedSender<()>, Made) {
        let (make, makings) = mpsc::unbounded_channel();
        (make, Made { makings, waited: 0 })
    }

    impl WatchSocket for Made {
        async fn wait_created(&mut self) -> bool {
            self.waited += 1;
            self.makings.recv().await.is_some()
        }
    }

    fn connecting() -> watch::Sender<ConnectionState> {
        watch::Sender::new(ConnectionState::Connecting)
    }

    fn is_no_daemon(state: &watch::Sender<ConnectionState>) -> bool {
        matches!(*state.borrow(), ConnectionState::NoDaemon)
    }

    #[tokio::test]
    async fn a_daemon_already_there_is_connected_to_without_waiting() {
        let (_make, mut socket) = made();
        let tries = Tries::answering([LET_IN]);
        let state = connecting();
        assert_eq!(
            open_next_session(&tries, &mut socket, &state).await,
            "at once"
        );
        assert_eq!(socket.waited, 0);
        assert_eq!(tries.tried(), (1, 0));
        assert!(!is_no_daemon(&state), "nobody was missing");
    }

    /// Checks that when nothing is listening, no further attempt is
    /// made until the socket's file is created: there is no timer. The
    /// state is `NoDaemon` during the wait.
    #[tokio::test]
    async fn no_daemon_is_waited_for_by_its_socket_s_file() {
        let (make, mut socket) = made();
        let tries = Tries::answering([OpenOutcome::NoListener, LET_IN]);
        let state = connecting();
        {
            let waiting = open_next_session(&tries, &mut socket, &state);
            tokio::pin!(waiting);
            assert!(tokio::time::timeout(BRIEF, &mut waiting).await.is_err());
            assert_eq!(tries.tried(), (1, 0));
            assert!(is_no_daemon(&state));
            make.send(()).unwrap();
            assert_eq!(waiting.await, "at once");
        }
        assert_eq!(socket.waited, 1);
        assert_eq!(tries.tried(), (2, 0));
    }

    /// Checks that a refusal just after the file was created is left to
    /// zenoh's retrying open. The state is `NoDaemon` meanwhile, and
    /// the file is still watched: when it is created again, another
    /// attempt is made at once.
    #[tokio::test]
    async fn a_refusal_with_the_file_just_made_is_left_to_zenoh_s_trying() {
        let (make, mut socket) = made();
        let tries = Tries::answering([OpenOutcome::NoListener, OpenOutcome::NoListener, LET_IN]);
        let state = connecting();
        make.send(()).unwrap();
        let waiting = open_next_session(&tries, &mut socket, &state);
        tokio::pin!(waiting);
        assert!(tokio::time::timeout(BRIEF, &mut waiting).await.is_err());
        assert_eq!(tries.tried(), (2, 1), "tried for by zenoh");
        assert!(is_no_daemon(&state));
        make.send(()).unwrap();
        assert_eq!(waiting.await, "at once");

        // The same, with zenoh's retrying open admitted first.
        let (make, mut socket) = made();
        let tries = Tries::answering([OpenOutcome::NoListener, OpenOutcome::NoListener]);
        make.send(()).unwrap();
        tries.let_in.as_ref().unwrap().notify_one();
        assert_eq!(
            open_next_session(&tries, &mut socket, &connecting()).await,
            "trying"
        );
    }

    /// Checks that something at the socket that doesn't admit the
    /// session, such as a stalled daemon, is left to zenoh's retrying
    /// open and is never taken for no daemon. It creates no file that
    /// could be waited for, so zenoh retries until it admits the
    /// session.
    #[tokio::test]
    async fn somebody_there_who_does_not_answer_is_left_to_zenoh_s_trying() {
        let (_make, mut socket) = made();
        let tries = Tries::answering([OpenOutcome::Unresponsive]);
        let state = connecting();
        tries.let_in.as_ref().unwrap().notify_one();
        assert_eq!(
            open_next_session(&tries, &mut socket, &state).await,
            "trying"
        );
        assert!(!is_no_daemon(&state), "somebody is there");
    }

    /// Checks that when the watch fails, zenoh's retrying open is used,
    /// and the watch isn't waited on again.
    #[tokio::test]
    async fn a_watch_that_fails_leaves_zenoh_s_trying() {
        let (make, mut socket) = made();
        drop(make);
        let tries = Tries::answering([]);
        tries.let_in.as_ref().unwrap().notify_one();
        assert_eq!(
            open_next_session(&tries, &mut socket, &connecting()).await,
            "trying"
        );
        assert_eq!(socket.waited, 1);
    }

    /// Checks that with neither the file's watch nor zenoh's retrying
    /// open to wait on, the client stays without a daemon and doesn't
    /// keep making attempts.
    #[tokio::test]
    async fn with_nothing_to_wait_by_nothing_is_tried_again() {
        let (make, mut socket) = made();
        drop(make);
        let mut tries = Tries::answering([]);
        tries.let_in = None;
        let state = connecting();
        let waiting = open_next_session(&tries, &mut socket, &state);
        assert!(tokio::time::timeout(BRIEF, waiting).await.is_err());
        // The first attempt, one more after the watch failed, and one
        // after zenoh's retrying open, which is started only once,
        // couldn't be started.
        assert_eq!(tries.tried(), (3, 1));
        assert!(is_no_daemon(&state));
    }

    /// Checks that when zenoh's retrying open fails, the file is still
    /// watched, and a daemon that starts later is connected to.
    #[tokio::test]
    async fn with_no_trying_by_zenoh_the_file_is_still_waited_for() {
        let (make, mut socket) = made();
        let mut tries =
            Tries::answering([OpenOutcome::Unresponsive, OpenOutcome::NoListener, LET_IN]);
        tries.let_in = None;
        let state = connecting();
        {
            let waiting = open_next_session(&tries, &mut socket, &state);
            tokio::pin!(waiting);
            assert!(tokio::time::timeout(BRIEF, &mut waiting).await.is_err());
            assert_eq!(tries.tried(), (2, 1), "tried for by zenoh the once");
            make.send(()).unwrap();
            assert_eq!(waiting.await, "at once");
        }
        assert_eq!(tries.tried(), (3, 1));
    }

    /// Checks that the state returns to `Connecting` when something
    /// that doesn't admit the session is found where nothing was
    /// listening before. Whether it is a daemon isn't known yet, so a
    /// call is given its time to find one.
    #[tokio::test]
    async fn somebody_found_where_nobody_was_is_looked_for_again() {
        let (make, mut socket) = made();
        let tries = Tries::answering([OpenOutcome::NoListener, OpenOutcome::Unresponsive]);
        let state = connecting();
        let waiting = open_next_session(&tries, &mut socket, &state);
        tokio::pin!(waiting);
        assert!(tokio::time::timeout(BRIEF, &mut waiting).await.is_err());
        assert!(is_no_daemon(&state));
        make.send(()).unwrap();
        assert!(tokio::time::timeout(BRIEF, &mut waiting).await.is_err());
        assert!(matches!(*state.borrow(), ConnectionState::Connecting));
        tries.let_in.as_ref().unwrap().notify_one();
        assert_eq!(waiting.await, "trying");
    }

    /// Checks the real opener. An attempt finds no listener where there
    /// is no file, or no process behind it. It finds something
    /// unresponsive where a connection is accepted and never answered,
    /// or where the path can't be followed. zenoh's own retrying open
    /// is admitted once a router starts.
    #[tokio::test(flavor = "multi_thread")]
    async fn zenoh_is_tried_at_once_and_by_its_own_trying() {
        let dir = tempfile::Builder::new()
            .prefix("ca")
            .tempdir_in("/tmp")
            .unwrap();
        let socket = dir.path().join("zenoh.sock");
        let opener = ZenohOpener::new(&socket).unwrap();
        assert!(matches!(opener.try_open().await, OpenOutcome::NoListener));
        drop(std::os::unix::net::UnixListener::bind(&socket).unwrap());
        assert!(
            matches!(opener.try_open().await, OpenOutcome::NoListener),
            "a file left behind"
        );
        std::fs::remove_file(&socket).unwrap();
        // A path that goes through a regular file is neither absent nor
        // refused.
        std::fs::write(dir.path().join("file"), "").unwrap();
        let through = ZenohOpener::new(&dir.path().join("file/zenoh.sock")).unwrap();
        assert!(matches!(
            through.try_open().await,
            OpenOutcome::Unresponsive
        ));

        let trying = opener.open_retrying();
        tokio::pin!(trying);
        assert!(tokio::time::timeout(BRIEF, &mut trying).await.is_err());
        let _router = zenoh::open(bootstrap::router_config(&socket).unwrap())
            .await
            .unwrap();
        let session = tokio::time::timeout(Duration::from_secs(20), trying)
            .await
            .expect("let in at zenoh's next try");
        assert!(session.is_some());
        assert!(matches!(opener.try_open().await, OpenOutcome::Opened(_)));
    }

    /// Checks that a path that can't be a zenoh endpoint is refused
    /// before any attempt is made.
    #[test]
    fn a_socket_path_that_is_no_endpoint_is_refused() {
        use std::os::unix::ffi::OsStrExt;

        let path = Path::new(std::ffi::OsStr::from_bytes(b"/tmp/\xff.sock"));
        assert!(ZenohOpener::new(path).is_err());
    }
}
