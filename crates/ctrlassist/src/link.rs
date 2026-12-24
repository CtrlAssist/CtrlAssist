//! A client's link to the daemon: one zenoh session in client mode for
//! each lifetime of the daemon.
//!
//! The daemon is a router on one socket and its clients are zenoh's
//! clients, whose every declaration the router relays. A session in
//! client mode can't be opened before the router is there, so the link
//! waits for the daemon on something that isn't zenoh: the socket's
//! file. Its directory is watched for the client's whole life. With no
//! session, one that gives up at once is tried, and on a refusal the
//! file's appearing is waited for and it is tried again. Nothing is
//! tried on a timer.
//!
//! A session is dropped as the daemon's liveliness token goes from it,
//! and the wait begins again: a session left to itself redials on
//! zenoh's own timer, seconds after the daemon is back. One let in by a
//! daemon that shows no token, as one that is stopping, is dropped as
//! the socket's file is made anew, by the daemon that comes next.
//!
//! Which liveliness tokens the daemon holds is asked on each session as
//! it opens, before anything subscribes on it: a query ends, where a
//! subscription's history doesn't say it has all arrived, so the answer
//! is what tells a service that isn't there from one not yet heard of.
//! Asked on a session that has just subscribed to tokens, zenoh answers
//! that there are none.
//!
//! The file is made as the socket is bound, an instant before the
//! router listens on it. A session refused with the file just made is
//! opened once more with zenoh told to keep trying, on a thread of its
//! own since that open holds its thread: the one place zenoh's timer is
//! leaned on, for an instant that 300 tries never hit.

#![expect(
    unsafe_code,
    reason = "tokio takes a descriptor to watch only by an unsafe call; the one here is of a descriptor the watch owns"
)]

use std::collections::HashSet;
use std::ffi::OsString;
use std::io;
use std::mem::MaybeUninit;
use std::os::fd::OwnedFd;
use std::os::unix::fs::DirBuilderExt;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use ctrlassist_protocol::caller::{Caller, MATCHING_DEADLINE};
use ctrlassist_protocol::{bootstrap, keys};
use rustix::fs::inotify;
use tokio::io::unix::AsyncFd;
use tokio::sync::{mpsc, oneshot, watch};
use tokio::task::AbortHandle;
use tracing::{debug, warn};
use zenoh::Session;
use zenoh::key_expr::KeyExpr;
use zenoh::sample::{Sample, SampleKind};

/// A session on the daemon's socket, and the rpcs' caller over it.
#[derive(Debug)]
pub(crate) struct Linked {
    pub(crate) session: Session,
    pub(crate) caller: Arc<Caller>,
    /// The liveliness tokens the daemon held as the session opened;
    /// none if that got no answer.
    held: Option<HashSet<String>>,
}

impl Linked {
    /// `session`, asked which tokens its daemon holds: before anything
    /// subscribes on it, see the module docs.
    async fn over(session: Session) -> Arc<Self> {
        let held = held_on(&session).await;
        Arc::new(Self {
            caller: Arc::new(Caller::new(session.clone())),
            session,
            held,
        })
    }

    /// Whether no token of `tokens`, a key or an expression of several,
    /// was there as the session opened. `false` where one was, and where
    /// nothing answered.
    pub(crate) fn lacked(&self, tokens: &str) -> bool {
        let Ok(tokens) = KeyExpr::try_from(tokens) else {
            return false;
        };
        self.held.as_ref().is_some_and(|held| {
            !held
                .iter()
                .any(|key| KeyExpr::try_from(key.as_str()).is_ok_and(|key| tokens.intersects(&key)))
        })
    }

    /// The tokens the daemon held as the session opened; none where
    /// nothing answered.
    pub(crate) fn held(&self) -> impl Iterator<Item = &str> {
        self.held.iter().flatten().map(String::as_str)
    }
}

/// The liveliness tokens `session`'s daemon holds now: it has said every
/// one when the replies end. None if the query got no answer.
async fn held_on(session: &Session) -> Option<HashSet<String>> {
    let replies = session.liveliness().get(keys::alive_wild()).await.ok()?;
    let mut held = HashSet::new();
    while let Ok(reply) = replies.recv_async().await {
        held.insert(reply.result().ok()?.key_expr().to_string());
    }
    Some(held)
}

/// The session a client has now, if it has one: see the module docs.
/// Every copy is the same link, which is let go with the last.
#[derive(Debug, Clone)]
pub(crate) struct Link {
    current: Arc<watch::Sender<Option<Arc<Linked>>>>,
    /// Whether a session has been tried for: from then on, none is no
    /// daemon listening.
    asked: Arc<watch::Sender<bool>>,
    /// The copies' hold on the task that follows the socket; none for a
    /// session the caller gave.
    _following: Option<Arc<Following>>,
}

/// A link's sessions as they come and go, and which kind of link it is.
pub(crate) struct Sessions {
    pub(crate) watch: watch::Receiver<Option<Arc<Linked>>>,
    /// Whether the link is a session its caller gave, which nothing
    /// follows with another.
    pub(crate) kept: bool,
}

/// Ends the task that follows the socket when dropped, and with it the
/// session the task holds.
#[derive(Debug)]
struct Following(AbortHandle);

impl Drop for Following {
    fn drop(&mut self) {
        self.0.abort();
    }
}

impl Link {
    /// The link at `socket`, there whenever a daemon is.
    ///
    /// # Errors
    ///
    /// Fails if the socket's directory can't be made or watched, or its
    /// path can't be a zenoh endpoint.
    pub(crate) fn following(socket: &Path) -> io::Result<Self> {
        // Refused here, once, where the client can be told.
        bootstrap::client_config(socket).map_err(io::Error::other)?;
        let appearing = Appearing::of(socket)?;
        let current = Arc::new(watch::Sender::new(None));
        let asked = Arc::new(watch::Sender::new(false));
        let task = tokio::spawn(follow(
            Zenoh {
                socket: socket.to_path_buf(),
            },
            appearing,
            Arc::clone(&current),
            Arc::clone(&asked),
        ));
        Ok(Self {
            current,
            asked,
            _following: Some(Arc::new(Following(task.abort_handle()))),
        })
    }

    /// A link that is `session` for as long as it is kept: the caller's
    /// own, which nothing here opens again. Given before anything
    /// subscribes to liveliness on it.
    pub(crate) async fn kept(session: Session) -> Self {
        Self {
            current: Arc::new(watch::Sender::new(Some(Linked::over(session).await))),
            asked: Arc::new(watch::Sender::new(true)),
            _following: None,
        }
    }

    /// Each session as it comes and goes.
    pub(crate) fn sessions(&self) -> watch::Receiver<Option<Arc<Linked>>> {
        self.current.subscribe()
    }

    /// As [`Self::sessions`], with which kind of link this is.
    pub(crate) fn clone_sessions(&self) -> Sessions {
        Sessions {
            watch: self.sessions(),
            kept: self._following.is_none(),
        }
    }

    /// Whether a session has been tried for yet. Once it has, no session
    /// is no daemon listening on the socket, and not one still to be
    /// found.
    pub(crate) fn asked(&self) -> watch::Receiver<bool> {
        self.asked.subscribe()
    }

    /// The session there is now.
    pub(crate) fn session(&self) -> Option<Session> {
        self.current
            .borrow()
            .as_ref()
            .map(|linked| linked.session.clone())
    }

    /// The session there is, or the one that comes within the time a
    /// call gives a service to be found in: a client that asks as the
    /// daemon starts is answered.
    pub(crate) async fn soon(&self) -> Option<Arc<Linked>> {
        let mut sessions = self.sessions();
        let waited =
            tokio::time::timeout(MATCHING_DEADLINE, sessions.wait_for(Option::is_some)).await;
        match waited {
            Ok(Ok(found)) => found.clone(),
            // None came in time, or the link was let go.
            _ => None,
        }
    }
}

/// How a session is opened, so the waiting can be tried without zenoh.
trait Opener {
    type Opened;

    /// One try; none if nothing let it in.
    async fn at_once(&self) -> Option<Self::Opened>;

    /// Tried until something lets it in; none if it can't be tried.
    async fn trying(&self) -> Option<Self::Opened>;
}

/// Sessions in client mode on the daemon's socket.
struct Zenoh {
    socket: PathBuf,
}

impl Opener for Zenoh {
    type Opened = Session;

    async fn at_once(&self) -> Option<Session> {
        let config = bootstrap::client_config(&self.socket).ok()?;
        zenoh::open(config).await.ok()
    }

    async fn trying(&self) -> Option<Session> {
        let config = bootstrap::client_config_trying(&self.socket).ok()?;
        let (opened, returns) = oneshot::channel();
        let runtime = tokio::runtime::Handle::current();
        // The open holds its thread until it is let in. A thread of its
        // own, and not one of the runtime's: a runtime waits for its
        // threads as it ends, and this one may never be let in.
        let spawned = std::thread::Builder::new()
            .name("ctrlassist-link".into())
            .spawn(move || {
                let session = runtime.block_on(async { zenoh::open(config).await });
                // Nobody is waiting once the client has gone.
                let _ = opened.send(session.ok());
            });
        if let Err(error) = spawned {
            warn!(%error, "no thread to wait for the daemon on");
            return None;
        }
        returns.await.ok().flatten()
    }
}

/// The socket's file being made, as it happens.
trait Appears {
    /// Returns as the file is made; `false` if that can't be heard any
    /// more.
    async fn appeared(&mut self) -> bool;

    /// Forgets every making heard so far and not waited for.
    fn forget(&mut self);
}

/// A watch on the socket's directory.
struct Appearing {
    watch: AsyncFd<OwnedFd>,
    name: OsString,
}

impl Appearing {
    /// Watches the directory `socket` is in, made if it isn't there, the
    /// user's alone as the daemon makes it: who can reach the socket is
    /// who can open its directory.
    fn of(socket: &Path) -> io::Result<Self> {
        let (Some(directory), Some(name)) = (socket.parent(), socket.file_name()) else {
            return Err(io::Error::other("the socket's path names no file"));
        };
        std::fs::DirBuilder::new()
            .recursive(true)
            .mode(0o700)
            .create(directory)?;
        let watch = inotify::init(inotify::CreateFlags::CLOEXEC | inotify::CreateFlags::NONBLOCK)?;
        inotify::add_watch(&watch, directory, inotify::WatchFlags::CREATE)?;
        // SAFETY: `watch` is an open descriptor this owns, and an
        // `OwnedFd` is the same descriptor until it is dropped, which the
        // `AsyncFd` it is moved into does.
        let watch = unsafe { AsyncFd::register(watch) }?;
        Ok(Self {
            watch,
            name: name.to_os_string(),
        })
    }

    /// Reads what the watch holds now, without waiting: whether the
    /// socket's file was among what was made.
    fn read(&self) -> io::Result<bool> {
        use std::os::unix::ffi::OsStrExt;

        let mut buffer = [MaybeUninit::<u8>::uninit(); 1024];
        let mut reader = inotify::Reader::new(self.watch.get_ref(), &mut buffer);
        let mut made = false;
        loop {
            match reader.next() {
                Ok(event) => {
                    made |= event
                        .file_name()
                        .is_some_and(|name| name.to_bytes() == self.name.as_bytes());
                }
                Err(rustix::io::Errno::AGAIN) => return Ok(made),
                Err(error) => return Err(error.into()),
            }
        }
    }
}

impl Appears for Appearing {
    async fn appeared(&mut self) -> bool {
        loop {
            let heard = async {
                let mut ready = self.watch.readable().await?;
                let made = self.read();
                ready.clear_ready();
                made
            };
            match heard.await {
                Ok(true) => return true,
                Ok(false) => {}
                Err(error) => {
                    warn!(%error, "the daemon's socket can't be watched for any more");
                    return false;
                }
            }
        }
    }

    fn forget(&mut self) {
        // What can't be read is said by the next wait.
        let _ = self.read();
    }
}

/// The next session: tried at once, then as the socket's file is made.
/// `made` is whether the file was made since a session was last had,
/// which a refusal then follows too closely: see the module docs.
/// `asked` is told as soon as a try has found nobody.
async fn next<O: Opener>(
    opener: &O,
    appearing: &mut impl Appears,
    mut made: bool,
    asked: &watch::Sender<bool>,
) -> O::Opened {
    loop {
        if let Some(opened) = opener.at_once().await {
            appearing.forget();
            return opened;
        }
        asked.send_replace(true);
        if made && let Some(opened) = opener.trying().await {
            appearing.forget();
            return opened;
        }
        // A watch that has failed leaves zenoh's own trying.
        made = true;
        appearing.appeared().await;
    }
}

/// Returns when the session whose daemon's token comes through `tokens`
/// is to be dropped: the token went, or the file was made anew with no
/// token shown. Says whether the file was made anew meanwhile.
async fn kept_while(
    tokens: &mut mpsc::UnboundedReceiver<bool>,
    appearing: &mut impl Appears,
) -> bool {
    let mut shown = false;
    let mut made = false;
    let mut watched = true;
    loop {
        tokio::select! {
            token = tokens.recv() => match token {
                Some(true) => shown = true,
                Some(false) if !shown => {}
                Some(false) | None => return made,
            },
            heard = appearing.appeared(), if watched => {
                if !heard {
                    watched = false;
                } else if shown {
                    made = true;
                } else {
                    return true;
                }
            }
        }
    }
}

/// Keeps `current` at the session there is, for as long as it is
/// polled.
async fn follow(
    opener: Zenoh,
    mut appearing: Appearing,
    current: Arc<watch::Sender<Option<Arc<Linked>>>>,
    asked: Arc<watch::Sender<bool>>,
) {
    let mut made = false;
    loop {
        let session = next(&opener, &mut appearing, made, &asked).await;
        // Before the subscription below.
        let linked = Linked::over(session.clone()).await;
        // Token edges are few: one each way for a daemon.
        let (edges, mut tokens) = mpsc::unbounded_channel();
        let subscriber = session
            .liveliness()
            .declare_subscriber(keys::daemon_alive())
            .callback(move |sample: Sample| {
                // Nobody is reading once the session is being dropped.
                let _ = edges.send(sample.kind() == SampleKind::Put);
            })
            .history(true)
            .await;
        let subscriber = match subscriber {
            Ok(subscriber) => subscriber,
            Err(error) => {
                warn!(%error, "a link to the daemon couldn't be told of its token; waiting for the next daemon");
                close(session);
                made = appearing.appeared().await;
                continue;
            }
        };
        debug!("linked to the daemon's socket");
        current.send_replace(Some(linked));
        asked.send_replace(true);
        made = kept_while(&mut tokens, &mut appearing).await;
        debug!("the link to the daemon's socket is let go");
        current.send_replace(None);
        drop(subscriber);
        close(session);
    }
}

/// Closes `session` beside whatever waits on the next one.
fn close(session: Session) {
    tokio::spawn(async move {
        if let Err(error) = session.close().await {
            debug!(%error, "a link to the daemon didn't close cleanly");
        }
    });
}

#[cfg(test)]
mod tests {
    use std::sync::Mutex;
    use std::sync::atomic::{AtomicUsize, Ordering};

    use super::*;

    /// An opener that lets in the tries a test says, and counts them.
    #[derive(Default)]
    struct Tries {
        /// Whether each try at once is let in, in order; refused past
        /// the last.
        at_once: Mutex<Vec<bool>>,
        tried_at_once: AtomicUsize,
        kept_trying: AtomicUsize,
    }

    impl Tries {
        fn letting_in(at_once: &[bool]) -> Self {
            Self {
                at_once: Mutex::new(at_once.iter().rev().copied().collect()),
                ..Self::default()
            }
        }
    }

    impl Opener for Tries {
        type Opened = &'static str;

        async fn at_once(&self) -> Option<&'static str> {
            self.tried_at_once.fetch_add(1, Ordering::Relaxed);
            self.at_once
                .lock()
                .unwrap()
                .pop()
                .unwrap_or(false)
                .then_some("at once")
        }

        async fn trying(&self) -> Option<&'static str> {
            self.kept_trying.fetch_add(1, Ordering::Relaxed);
            Some("trying")
        }
    }

    /// A file made each time a test says so.
    struct Made {
        makings: mpsc::UnboundedReceiver<()>,
        waited: usize,
    }

    fn made() -> (mpsc::UnboundedSender<()>, Made) {
        let (make, makings) = mpsc::unbounded_channel();
        (make, Made { makings, waited: 0 })
    }

    impl Appears for Made {
        async fn appeared(&mut self) -> bool {
            self.waited += 1;
            self.makings.recv().await.is_some()
        }

        fn forget(&mut self) {
            while self.makings.try_recv().is_ok() {}
        }
    }

    #[tokio::test]
    async fn a_daemon_already_there_is_linked_to_without_waiting() {
        let (_make, mut appearing) = made();
        let tries = Tries::letting_in(&[true]);
        let asked = watch::Sender::new(false);
        assert_eq!(next(&tries, &mut appearing, false, &asked).await, "at once");
        assert_eq!(appearing.waited, 0);
        assert_eq!(tries.kept_trying.load(Ordering::Relaxed), 0);
        assert!(!*asked.borrow(), "nobody was found missing");
    }

    #[tokio::test]
    async fn no_daemon_is_waited_for_by_its_socket_s_file() {
        let (make, mut appearing) = made();
        let tries = Tries::letting_in(&[false, true]);
        let asked = watch::Sender::new(false);
        make.send(()).unwrap();
        assert_eq!(next(&tries, &mut appearing, false, &asked).await, "at once");
        assert_eq!(appearing.waited, 1);
        assert_eq!(tries.tried_at_once.load(Ordering::Relaxed), 2);
        assert_eq!(tries.kept_trying.load(Ordering::Relaxed), 0);
    }

    /// Nothing is tried again until the file is made: no timer.
    #[tokio::test]
    async fn nothing_is_tried_while_no_file_is_made() {
        let (make, mut appearing) = made();
        let tries = Tries::letting_in(&[false, true]);
        let asked = watch::Sender::new(false);
        let waiting = next(&tries, &mut appearing, false, &asked);
        tokio::pin!(waiting);
        assert!(
            tokio::time::timeout(std::time::Duration::from_millis(50), &mut waiting)
                .await
                .is_err()
        );
        assert_eq!(tries.tried_at_once.load(Ordering::Relaxed), 1);
        assert!(*asked.borrow(), "nobody there is known while it waits");
        make.send(()).unwrap();
        assert_eq!(waiting.await, "at once");
    }

    #[tokio::test]
    async fn a_refusal_with_the_file_just_made_is_left_to_zenoh_s_trying() {
        let (make, mut appearing) = made();
        let tries = Tries::letting_in(&[false, false]);
        let asked = watch::Sender::new(false);
        make.send(()).unwrap();
        assert_eq!(next(&tries, &mut appearing, false, &asked).await, "trying");
        assert_eq!(tries.kept_trying.load(Ordering::Relaxed), 1);

        // And one made while the last session was had.
        let (_make, mut appearing) = made();
        let tries = Tries::letting_in(&[false]);
        let asked = watch::Sender::new(false);
        assert_eq!(next(&tries, &mut appearing, true, &asked).await, "trying");
        assert_eq!(appearing.waited, 0);
    }

    #[tokio::test]
    async fn a_watch_that_fails_leaves_zenoh_s_trying() {
        let (make, mut appearing) = made();
        drop(make);
        let tries = Tries::letting_in(&[false, false]);
        let asked = watch::Sender::new(false);
        assert_eq!(next(&tries, &mut appearing, false, &asked).await, "trying");
    }

    #[tokio::test]
    async fn a_session_is_kept_until_its_daemon_s_token_goes() {
        let (make, mut appearing) = made();
        let (token, mut tokens) = mpsc::unbounded_channel();
        token.send(true).unwrap();
        let kept = kept_while(&mut tokens, &mut appearing);
        tokio::pin!(kept);
        let brief = std::time::Duration::from_millis(50);
        assert!(tokio::time::timeout(brief, &mut kept).await.is_err());
        // Made anew while the token shows: kept, and remembered.
        make.send(()).unwrap();
        assert!(tokio::time::timeout(brief, &mut kept).await.is_err());
        token.send(false).unwrap();
        assert!(kept.await, "the file was made anew meanwhile");

        let (_make, mut appearing) = made();
        let (token, mut tokens) = mpsc::unbounded_channel();
        token.send(true).unwrap();
        token.send(false).unwrap();
        assert!(!kept_while(&mut tokens, &mut appearing).await);
    }

    #[tokio::test]
    async fn a_session_that_shows_no_token_goes_as_the_file_is_made_anew() {
        let (make, mut appearing) = made();
        let (token, mut tokens) = mpsc::unbounded_channel();
        // A token going that never showed says nothing.
        token.send(false).unwrap();
        make.send(()).unwrap();
        assert!(kept_while(&mut tokens, &mut appearing).await);

        // A watch that failed is listened to no more, and the token is.
        let (make, mut appearing) = made();
        drop(make);
        let (token, mut tokens) = mpsc::unbounded_channel();
        token.send(true).unwrap();
        token.send(false).unwrap();
        assert!(!kept_while(&mut tokens, &mut appearing).await);
    }

    /// The watch itself: only the socket's own file counts, and a
    /// directory that isn't there is made.
    #[tokio::test]
    async fn the_socket_s_file_is_heard_made_and_no_other() {
        let dir = tempfile::tempdir().unwrap();
        let socket = dir.path().join("made/zenoh.sock");
        let mut appearing = Appearing::of(&socket).unwrap();
        std::fs::write(socket.with_extension("sock.lock"), "").unwrap();
        {
            let waiting = appearing.appeared();
            tokio::pin!(waiting);
            assert!(
                tokio::time::timeout(std::time::Duration::from_millis(50), &mut waiting)
                    .await
                    .is_err()
            );
            std::fs::write(&socket, "").unwrap();
            assert!(waiting.await);
        }

        std::fs::remove_file(&socket).unwrap();
        std::fs::write(&socket, "").unwrap();
        appearing.forget();
        assert!(
            tokio::time::timeout(std::time::Duration::from_millis(50), appearing.appeared())
                .await
                .is_err(),
            "a making forgotten isn't waited for"
        );
    }

    /// The last copy of a link dropped ends its task, and with it the
    /// watch and any session.
    #[tokio::test(flavor = "multi_thread")]
    async fn a_link_dropped_while_it_waits_lets_go() {
        let dir = tempfile::tempdir().unwrap();
        let link = Link::following(&dir.path().join("zenoh.sock")).unwrap();
        let held = Arc::downgrade(&link.current);
        let copy = link.clone();
        drop(link);
        assert!(held.upgrade().is_some(), "a copy keeps it");
        drop(copy);
        let ended = tokio::time::timeout(std::time::Duration::from_secs(10), async {
            while held.upgrade().is_some() {
                tokio::time::sleep(std::time::Duration::from_millis(5)).await;
            }
        });
        assert!(
            ended.await.is_ok(),
            "the task that follows the socket outlived its link"
        );
    }
}
