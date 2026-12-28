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
/// if the thread can't be spawned or `work` panics.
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
            // If the caller has stopped waiting, the send fails and
            // whatever was opened for it is dropped here.
            let _ = done.send(runtime.block_on(work));
        });
    if let Err(error) = spawned {
        warn!(%error, "couldn't spawn a thread to open a session to the daemon");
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
            // zenoh reports only that the open failed, so the socket
            // itself is asked whether anything is listening. If it
            // accepts a connection or leaves it waiting, something is
            // there, such as a stalled daemon. If it refuses, or its
            // file is absent, nothing is.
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
                .map_err(|error| debug!(%error, "zenoh's retrying open gave up"))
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
    // The future does nothing until it is first polled.
    let retrying = opener.open_retrying();
    tokio::pin!(retrying);
    let mut can_retry = true;
    let mut file = SocketFile::Absent;
    loop {
        let unresponsive = match opener.try_open().await {
            OpenOutcome::Opened(opened) => return opened,
            OpenOutcome::Unresponsive => true,
            OpenOutcome::NoListener => false,
        };
        state.send_if_modified(|state| {
            let changed = matches!(state, ConnectionState::NoDaemon) == unresponsive;
            *state = if unresponsive {
                ConnectionState::Connecting
            } else {
                ConnectionState::NoDaemon
            };
            changed
        });
        let wait_on_zenoh = can_retry && (unresponsive || !matches!(file, SocketFile::Absent));
        let wait_on_file = !matches!(file, SocketFile::Unwatched);
        if !wait_on_zenoh && !wait_on_file {
            error!(
                "can't wait for the daemon: the socket can't be watched and zenoh's retrying open failed; this client stays without a daemon"
            );
            std::future::pending::<()>().await;
        }
        tokio::select! {
            opened = &mut retrying, if wait_on_zenoh => match opened {
                Some(opened) => return opened,
                None => {
                    warn!("zenoh's retrying open failed; it won't be tried again until a session has been opened another way");
                    can_retry = false;
                }
            },
            created = socket.wait_created(), if wait_on_file => {
                file = if created { SocketFile::Created } else { SocketFile::Unwatched };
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
    struct FakeOpener {
        /// The outcome of each single attempt, in order. Any attempt
        /// after the last finds no listener.
        outcomes: Mutex<Vec<OpenOutcome<&'static str>>>,
        tried: AtomicUsize,
        retried: AtomicUsize,
        admit: Option<tokio::sync::Notify>,
    }

    const OPENED: OpenOutcome<&str> = OpenOutcome::Opened("at once");

    impl FakeOpener {
        fn answering(outcomes: impl IntoIterator<Item = OpenOutcome<&'static str>>) -> Self {
            let mut outcomes: Vec<_> = outcomes.into_iter().collect();
            outcomes.reverse();
            Self {
                outcomes: Mutex::new(outcomes),
                tried: AtomicUsize::new(0),
                retried: AtomicUsize::new(0),
                admit: Some(tokio::sync::Notify::new()),
            }
        }

        fn counts(&self) -> (usize, usize) {
            (
                self.tried.load(Ordering::Relaxed),
                self.retried.load(Ordering::Relaxed),
            )
        }
    }

    impl OpenSession for FakeOpener {
        type Opened = &'static str;

        async fn try_open(&self) -> OpenOutcome<&'static str> {
            self.tried.fetch_add(1, Ordering::Relaxed);
            self.outcomes
                .lock()
                .unwrap()
                .pop()
                .unwrap_or(OpenOutcome::NoListener)
        }

        async fn open_retrying(&self) -> Option<&'static str> {
            self.retried.fetch_add(1, Ordering::Relaxed);
            self.admit.as_ref()?.notified().await;
            Some("retrying")
        }
    }

    /// A stand-in for the socket's watch, whose file is created each
    /// time a test says so.
    struct FakeSocket {
        created: mpsc::UnboundedReceiver<()>,
        waited: usize,
    }

    fn fake_socket() -> (mpsc::UnboundedSender<()>, FakeSocket) {
        let (create, created) = mpsc::unbounded_channel();
        (create, FakeSocket { created, waited: 0 })
    }

    impl WatchSocket for FakeSocket {
        async fn wait_created(&mut self) -> bool {
            self.waited += 1;
            self.created.recv().await.is_some()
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
        let (_create, mut socket) = fake_socket();
        let opener = FakeOpener::answering([OPENED]);
        let state = connecting();
        assert_eq!(
            open_next_session(&opener, &mut socket, &state).await,
            "at once"
        );
        assert_eq!(socket.waited, 0);
        assert_eq!(opener.counts(), (1, 0));
        assert!(!is_no_daemon(&state), "the state was not set to no daemon");
    }

    /// Checks that when nothing is listening, no further attempt is
    /// made until the socket's file is created: there is no timer. The
    /// state is `NoDaemon` during the wait.
    #[tokio::test]
    async fn no_daemon_is_waited_for_by_its_socket_s_file() {
        let (create, mut socket) = fake_socket();
        let opener = FakeOpener::answering([OpenOutcome::NoListener, OPENED]);
        let state = connecting();
        {
            let waiting = open_next_session(&opener, &mut socket, &state);
            tokio::pin!(waiting);
            assert!(tokio::time::timeout(BRIEF, &mut waiting).await.is_err());
            assert_eq!(opener.counts(), (1, 0));
            assert!(is_no_daemon(&state));
            create.send(()).unwrap();
            assert_eq!(waiting.await, "at once");
        }
        assert_eq!(socket.waited, 1);
        assert_eq!(opener.counts(), (2, 0));
    }

    /// Checks that a refusal just after the file was created is left to
    /// zenoh's retrying open. The state is `NoDaemon` meanwhile, and
    /// the file is still watched: when it is created again, another
    /// attempt is made at once.
    #[tokio::test]
    async fn a_refusal_with_the_file_just_created_is_left_to_zenoh_s_retrying_open() {
        let (create, mut socket) = fake_socket();
        let opener =
            FakeOpener::answering([OpenOutcome::NoListener, OpenOutcome::NoListener, OPENED]);
        let state = connecting();
        create.send(()).unwrap();
        let waiting = open_next_session(&opener, &mut socket, &state);
        tokio::pin!(waiting);
        assert!(tokio::time::timeout(BRIEF, &mut waiting).await.is_err());
        assert_eq!(opener.counts(), (2, 1), "zenoh's retrying open was started");
        assert!(is_no_daemon(&state));
        create.send(()).unwrap();
        assert_eq!(waiting.await, "at once");

        // The same, with zenoh's retrying open admitted first.
        let (create, mut socket) = fake_socket();
        let opener = FakeOpener::answering([OpenOutcome::NoListener, OpenOutcome::NoListener]);
        create.send(()).unwrap();
        opener.admit.as_ref().unwrap().notify_one();
        assert_eq!(
            open_next_session(&opener, &mut socket, &connecting()).await,
            "retrying"
        );
    }

    /// Checks that something at the socket that doesn't admit the
    /// session, such as a stalled daemon, is left to zenoh's retrying
    /// open and is never taken for no daemon. It creates no file that
    /// could be waited for, so zenoh retries until it admits the
    /// session.
    #[tokio::test]
    async fn an_unresponsive_listener_is_left_to_zenoh_s_retrying_open() {
        let (_create, mut socket) = fake_socket();
        let opener = FakeOpener::answering([OpenOutcome::Unresponsive]);
        let state = connecting();
        opener.admit.as_ref().unwrap().notify_one();
        assert_eq!(
            open_next_session(&opener, &mut socket, &state).await,
            "retrying"
        );
        assert!(!is_no_daemon(&state), "something is listening");
    }

    /// Checks that when the watch fails, zenoh's retrying open is used,
    /// and the watch isn't waited on again.
    #[tokio::test]
    async fn a_watch_that_fails_leaves_zenoh_s_retrying_open() {
        let (create, mut socket) = fake_socket();
        drop(create);
        let opener = FakeOpener::answering([]);
        opener.admit.as_ref().unwrap().notify_one();
        assert_eq!(
            open_next_session(&opener, &mut socket, &connecting()).await,
            "retrying"
        );
        assert_eq!(socket.waited, 1);
    }

    /// Checks that with neither the file's watch nor zenoh's retrying
    /// open to wait on, the client stays without a daemon and doesn't
    /// keep making attempts.
    #[tokio::test]
    async fn with_nothing_to_wait_by_nothing_is_tried_again() {
        let (create, mut socket) = fake_socket();
        drop(create);
        let mut opener = FakeOpener::answering([]);
        opener.admit = None;
        let state = connecting();
        let waiting = open_next_session(&opener, &mut socket, &state);
        assert!(tokio::time::timeout(BRIEF, waiting).await.is_err());
        // The first attempt, one more after the watch failed, and one
        // after zenoh's retrying open, which is started only once,
        // couldn't be started.
        assert_eq!(opener.counts(), (3, 1));
        assert!(is_no_daemon(&state));
    }

    /// Checks that when zenoh's retrying open fails, the file is still
    /// watched, and a daemon that starts later is connected to.
    #[tokio::test]
    async fn with_no_retrying_open_the_file_is_still_waited_for() {
        let (create, mut socket) = fake_socket();
        let mut opener =
            FakeOpener::answering([OpenOutcome::Unresponsive, OpenOutcome::NoListener, OPENED]);
        opener.admit = None;
        let state = connecting();
        {
            let waiting = open_next_session(&opener, &mut socket, &state);
            tokio::pin!(waiting);
            assert!(tokio::time::timeout(BRIEF, &mut waiting).await.is_err());
            assert_eq!(
                opener.counts(),
                (2, 1),
                "zenoh's retrying open was started once"
            );
            create.send(()).unwrap();
            assert_eq!(waiting.await, "at once");
        }
        assert_eq!(opener.counts(), (3, 1));
    }

    /// Checks that the state returns to `Connecting` when something
    /// that doesn't admit the session is found where nothing was
    /// listening before. Whether it is a daemon isn't known yet, so a
    /// call is given its time to find one.
    #[tokio::test]
    async fn an_unresponsive_listener_found_where_none_was_reads_as_connecting_again() {
        let (create, mut socket) = fake_socket();
        let opener = FakeOpener::answering([OpenOutcome::NoListener, OpenOutcome::Unresponsive]);
        let state = connecting();
        let waiting = open_next_session(&opener, &mut socket, &state);
        tokio::pin!(waiting);
        assert!(tokio::time::timeout(BRIEF, &mut waiting).await.is_err());
        assert!(is_no_daemon(&state));
        create.send(()).unwrap();
        assert!(tokio::time::timeout(BRIEF, &mut waiting).await.is_err());
        assert!(matches!(*state.borrow(), ConnectionState::Connecting));
        opener.admit.as_ref().unwrap().notify_one();
        assert_eq!(waiting.await, "retrying");
    }

    /// Checks the real opener. An attempt finds no listener where there
    /// is no file, or no process behind it. It finds something
    /// unresponsive where the path can't be followed, as through a
    /// regular file. zenoh's own retrying open is admitted once a router
    /// starts.
    #[tokio::test(flavor = "multi_thread")]
    async fn zenoh_is_opened_once_and_by_its_own_retrying_open() {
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

        let retrying = opener.open_retrying();
        tokio::pin!(retrying);
        assert!(tokio::time::timeout(BRIEF, &mut retrying).await.is_err());
        let _router = zenoh::open(bootstrap::router_config(&socket).unwrap())
            .await
            .unwrap();
        let session = tokio::time::timeout(Duration::from_secs(20), retrying)
            .await
            .expect("admitted at zenoh's next retry");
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
