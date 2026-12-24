//! A client's link to the daemon: what it reaches the daemon by for as
//! long as it lives, which is one zenoh session in client mode for each
//! lifetime of the daemon.
//!
//! The daemon is a router on one socket and its clients are zenoh's
//! clients, whose every declaration the router relays. A session in
//! client mode can't be opened before the router is there, so the link
//! waits for the daemon on something that isn't zenoh: the socket's file
//! being made, by the protocol's watch
//! ([`Watched`]). With no session,
//! one that gives up at once is tried, and where nobody is listening the
//! file's being made is waited for and it is tried again.
//!
//! A session is let go of as the daemon's liveliness token goes from it,
//! closing once whatever was asked on it has ended, and the wait begins
//! again. One let in by a daemon that holds no token, as one that is
//! stopping, is let go of as the socket's file is made anew, by the
//! daemon that comes next.
//!
//! zenoh's own retry, which tries again after a second and then at
//! longer waits up to four, is leaned on where no event says when to
//! try: where something is at the socket and didn't let the session in,
//! as a daemon that is stalled; where the file was only just made, as in
//! the instant between a socket bound and listened on; and where the
//! socket can't be watched for. That open holds its thread until it is
//! let in, so it has a thread of its own.
//!
//! Each session holds the liveliness tokens the daemon has, kept whole
//! from the moment it is the link's: the daemon's own and every
//! client's. One subscription to them is declared, asking for none
//! there already, and then the daemon is asked which it holds, whose
//! answer ends, where a subscription's history doesn't say it has all
//! arrived; what the subscription hears from then on is in order with
//! that answer. Asked the other way round, of a session that has just
//! been sent tokens as a subscription's history, zenoh answers that
//! there are none: its router takes each for already sent on that
//! session. So everything that reads a token reads it here, and nothing
//! else subscribes to one.

#![expect(
    unsafe_code,
    reason = "tokio takes a descriptor to wait on only by an unsafe call; the one here is of a descriptor the watch owns"
)]

use std::collections::BTreeSet;
use std::future::Future;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use ctrlassist_protocol::caller::{Caller, MATCHING_DEADLINE};
use ctrlassist_protocol::socket_watch::Watched;
use ctrlassist_protocol::{bootstrap, keys};
use tokio::io::unix::AsyncFd;
use tokio::sync::{mpsc, oneshot, watch};
use tracing::{debug, error, warn};
use zenoh::Session;
use zenoh::pubsub::Subscriber;
use zenoh::sample::{Sample, SampleKind};

use crate::task::Task;

/// A session on the daemon's socket, with the rpcs' caller over it and
/// the liveliness tokens its daemon holds.
#[derive(Debug)]
pub(crate) struct Linked {
    pub(crate) session: Session,
    pub(crate) caller: Arc<Caller>,
    /// Every token the daemon holds, whole and kept current: see the
    /// module docs. Its sender goes as the session is let go of.
    tokens: watch::Receiver<BTreeSet<String>>,
}

impl Linked {
    /// The tokens the daemon holds, as they come and go.
    pub(crate) fn tokens(&self) -> watch::Receiver<BTreeSet<String>> {
        self.tokens.clone()
    }

    /// Whether a token that `says` so is there now.
    pub(crate) fn has(&self, says: impl Fn(&str) -> bool) -> bool {
        any(&self.tokens.borrow(), says)
    }

    /// Returns once no token that `says` so is there, or the session has
    /// been let go of: at once if none is there now.
    pub(crate) async fn lacks(&self, says: impl Fn(&str) -> bool) {
        let mut held = self.tokens();
        // An error is the sender gone, with the session.
        let _ = held.wait_for(|held| !any(held, &says)).await;
    }
}

/// Whether `held` has a token that `says` so.
pub(crate) fn any(held: &BTreeSet<String>, says: impl Fn(&str) -> bool) -> bool {
    held.iter().any(|key| says(key))
}

/// What a link has of the daemon now.
#[derive(Debug, Clone)]
pub(crate) enum Current {
    /// Not found out yet: a session is being tried for.
    Looking,
    /// Nobody is listening on the socket.
    Nobody,
    /// A session.
    Linked(Arc<Linked>),
}

/// A client's link: see the module docs. Every copy is the same link,
/// which is let go with the last.
#[derive(Debug, Clone)]
pub(crate) struct Link {
    current: Arc<watch::Sender<Current>>,
    /// What keeps `current`: the task that follows the socket, or the
    /// one that keeps a caller's own session's tokens.
    _keeping: Arc<Task>,
}

impl Link {
    /// The link at `socket`, with a session whenever a daemon is there.
    /// Called on a runtime.
    ///
    /// # Errors
    ///
    /// Fails if `socket` can't be a zenoh endpoint.
    pub(crate) fn following(socket: &Path) -> Result<Self, bootstrap::ConfigError> {
        // Refused here, once, where the client can be told.
        bootstrap::client_config(socket)?;
        let current = Arc::new(watch::Sender::new(Current::Looking));
        let keeping = Task::spawn(follow(
            Zenoh {
                socket: socket.to_path_buf(),
            },
            Appearing::of(socket),
            Arc::clone(&current),
        ));
        Ok(Self {
            current,
            _keeping: Arc::new(keeping),
        })
    }

    /// A link that is `session` for as long as it is kept: the caller's
    /// own, which nothing here opens again. Its daemon's tokens are
    /// whole only if nothing has subscribed to any on it.
    pub(crate) async fn kept(session: Session) -> Self {
        let current = match Tokens::of(&session).await {
            Ok(mut tokens) => {
                let linked = tokens.linked(session);
                let keeping = Task::spawn(async move {
                    while let Some(edge) = tokens.edges.recv().await {
                        tokens.take(&edge);
                    }
                });
                (Current::Linked(linked), keeping)
            }
            Err(error) => {
                warn!(%error, "the session given can't be told of the daemon's tokens: no daemon is taken to be behind it");
                (Current::Nobody, Task::spawn(async {}))
            }
        };
        Self {
            current: Arc::new(watch::Sender::new(current.0)),
            _keeping: Arc::new(current.1),
        }
    }

    /// What the link has, as it changes.
    pub(crate) fn sessions(&self) -> watch::Receiver<Current> {
        self.current.subscribe()
    }

    /// The session there is now.
    pub(crate) fn now(&self) -> Option<Arc<Linked>> {
        match &*self.current.borrow() {
            Current::Linked(linked) => Some(Arc::clone(linked)),
            Current::Looking | Current::Nobody => None,
        }
    }

    /// The session there is, and none where nobody is listening. While
    /// that isn't found out yet it is waited for, for as long as a call
    /// gives a service to be found in: a session being opened to a
    /// daemon that is slow to let it in is zenoh's to give up on.
    pub(crate) async fn soon(&self) -> Option<Arc<Linked>> {
        let mut sessions = self.sessions();
        let found = tokio::time::timeout(
            MATCHING_DEADLINE,
            sessions.wait_for(|current| !matches!(current, Current::Looking)),
        )
        .await;
        match found {
            Ok(Ok(current)) => match &*current {
                Current::Linked(linked) => Some(Arc::clone(linked)),
                Current::Looking | Current::Nobody => None,
            },
            // Not found out in time, or the link let go.
            _ => None,
        }
    }

    /// Keeps what `declare` makes on each session the link has, dropped
    /// as that session goes: a subscription or a token, which is one
    /// session's and is made again on the next. Ends with the link;
    /// whoever keeps the task keeps a copy of the link beside it for it
    /// to outlast the client it came from.
    pub(crate) fn on_each<T, F, Fut>(&self, mut declare: F) -> Task
    where
        T: Send + 'static,
        F: FnMut(Arc<Linked>) -> Fut + Send + 'static,
        Fut: Future<Output = Option<T>> + Send + 'static,
    {
        let mut sessions = self.sessions();
        Task::spawn(async move {
            loop {
                let current = sessions.borrow_and_update().clone();
                let declared = match current {
                    Current::Linked(linked) => declare(linked).await,
                    Current::Looking | Current::Nobody => None,
                };
                // Held until the link has something else, or is let go.
                let there = sessions.changed().await.is_ok();
                drop(declared);
                if !there {
                    return;
                }
            }
        })
    }
}

/// A session's liveliness tokens, as its one subscription keeps them.
struct Tokens {
    held: watch::Sender<BTreeSet<String>>,
    /// Each token's coming (`true`) and going since the daemon was
    /// asked, in order.
    edges: mpsc::UnboundedReceiver<(bool, String)>,
    _subscriber: Subscriber<()>,
}

impl Tokens {
    /// Subscribes to every token on `session`, then asks its daemon
    /// which it holds: in that order, see the module docs.
    async fn of(session: &Session) -> zenoh::Result<Self> {
        let (heard, edges) = mpsc::unbounded_channel();
        let subscriber = session
            .liveliness()
            .declare_subscriber(keys::alive_wild())
            .callback(move |sample: Sample| {
                // Nobody is reading once the session is let go of.
                let _ = heard.send((
                    sample.kind() == SampleKind::Put,
                    sample.key_expr().to_string(),
                ));
            })
            .await?;
        let mut held = BTreeSet::new();
        // No answer is a daemon that went as it was asked: it holds none.
        if let Ok(replies) = session.liveliness().get(keys::alive_wild()).await {
            while let Ok(reply) = replies.recv_async().await {
                if let Ok(sample) = reply.result() {
                    held.insert(sample.key_expr().to_string());
                }
            }
        }
        let mut tokens = Self {
            held: watch::Sender::new(held),
            edges,
            _subscriber: subscriber,
        };
        // What was heard while the daemon answered comes after its answer.
        while let Ok(edge) = tokens.edges.try_recv() {
            tokens.take(&edge);
        }
        Ok(tokens)
    }

    /// `session` with these tokens, for the link to have.
    fn linked(&self, session: Session) -> Arc<Linked> {
        Arc::new(Linked {
            caller: Arc::new(Caller::new(session.clone())),
            session,
            tokens: self.held.subscribe(),
        })
    }

    /// Takes in a token's coming or going.
    fn take(&self, (came, key): &(bool, String)) {
        self.held.send_if_modified(|held| {
            if *came {
                held.insert(key.clone())
            } else {
                held.remove(key)
            }
        });
    }

    fn has_the_daemons(&self) -> bool {
        self.held.borrow().contains(&keys::daemon_alive())
    }
}

/// What a try for a session came to.
enum Tried<S> {
    Opened(S),
    /// Nobody is listening: there is no socket, or none behind its file.
    Nobody,
    /// Something is there and didn't let the session in, or the try
    /// failed some other way.
    Unanswered,
}

/// How a session is opened, so the waiting can be tried without zenoh.
trait Opener {
    type Opened;

    /// One try.
    async fn at_once(&self) -> Tried<Self::Opened>;

    /// Tried until something lets it in; none if it can't be tried.
    async fn trying(&self) -> Option<Self::Opened>;
}

/// Sessions in client mode on the daemon's socket.
struct Zenoh {
    socket: PathBuf,
}

impl Opener for Zenoh {
    type Opened = Session;

    async fn at_once(&self) -> Tried<Session> {
        let Ok(config) = bootstrap::client_config(&self.socket) else {
            return Tried::Unanswered;
        };
        if let Ok(session) = zenoh::open(config).await {
            return Tried::Opened(session);
        }
        // zenoh says only that it failed. Whether anybody is there is
        // the socket's own to say: a connection taken or left waiting is
        // somebody, as a daemon that is stalled, and one refused or with
        // no file to go to is nobody.
        match std::os::unix::net::UnixStream::connect(&self.socket) {
            Err(error)
                if matches!(
                    error.kind(),
                    std::io::ErrorKind::NotFound | std::io::ErrorKind::ConnectionRefused
                ) =>
            {
                Tried::Nobody
            }
            Ok(_) | Err(_) => Tried::Unanswered,
        }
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
    /// Returns as the file is made; `false` if that can't be heard, now
    /// or any more.
    async fn appeared(&mut self) -> bool;
}

/// The protocol's watch for the socket, waited on by the runtime; none
/// where it couldn't be made or has failed.
struct Appearing(Option<AsyncFd<Watched>>);

impl Appearing {
    /// Watches for `socket`. Where it can't be, that is said once, and
    /// the daemon is waited for by zenoh's own trying.
    fn of(socket: &Path) -> Self {
        let watched = Watched::new(socket)
            .map_err(|error| error.to_string())
            .and_then(|watched| {
                // SAFETY: the descriptor is the watch's own, open for as
                // long as the watch is and never another, and the watch
                // is moved into the `AsyncFd`, which drops it.
                unsafe { AsyncFd::register(watched) }.map_err(|error| error.to_string())
            });
        match watched {
            Ok(watched) if watched.get_ref().is_placed() => Self(Some(watched)),
            // Said by the watch itself.
            Ok(_) => Self(None),
            Err(error) => {
                warn!(error, socket = %socket.display(), "the daemon's socket can't be watched for: a daemon that comes is found on zenoh's own retry");
                Self(None)
            }
        }
    }
}

impl Appears for Appearing {
    async fn appeared(&mut self) -> bool {
        let Some(watched) = &mut self.0 else {
            return false;
        };
        let failed = loop {
            let mut ready = match watched.readable_mut().await {
                Ok(ready) => ready,
                Err(error) => break error,
            };
            // Read until there is no more, so no readiness is left
            // behind for the clearing to lose.
            let made = ready.get_inner_mut().read();
            ready.clear_ready();
            match made {
                Ok(true) => return true,
                Ok(false) => {}
                Err(error) => break error,
            }
        };
        warn!(error = %failed, "the daemon's socket can't be watched for any more: a daemon that comes is found on zenoh's own retry");
        self.0 = None;
        false
    }
}

/// The next session. `made` is whether the socket's file was made since
/// a session was last had, which a refusal then follows too closely for
/// nobody to be there. `nobody` is told each time nobody was found.
async fn next<O: Opener>(
    opener: &O,
    appearing: &mut impl Appears,
    mut made: bool,
    nobody: impl Fn(),
) -> O::Opened {
    loop {
        let wait = match opener.at_once().await {
            Tried::Opened(opened) => return opened,
            Tried::Unanswered => true,
            Tried::Nobody => made,
        };
        if wait && let Some(opened) = opener.trying().await {
            return opened;
        }
        nobody();
        made = appearing.appeared().await;
        if !made {
            // Nothing says when to try: zenoh's own trying, then.
            match opener.trying().await {
                Some(opened) => return opened,
                None => {
                    error!(
                        "the daemon can't be waited for, by its socket's file or by zenoh: this client stays without one"
                    );
                    std::future::pending::<()>().await;
                }
            }
        }
    }
}

/// Keeps `tokens` current until its session is to be let go of: its
/// daemon's token went, or the socket's file was made anew with no such
/// token there. Says whether the file was made anew meanwhile.
async fn kept_while(tokens: &mut Tokens, appearing: &mut impl Appears) -> bool {
    let daemon = keys::daemon_alive();
    let mut shown = tokens.has_the_daemons();
    let mut made = false;
    let mut watched = true;
    loop {
        tokio::select! {
            edge = tokens.edges.recv() => {
                let Some(edge) = edge else {
                    return made;
                };
                tokens.take(&edge);
                if edge.1 == daemon {
                    if !edge.0 && shown {
                        return made;
                    }
                    shown = edge.0;
                }
            }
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

/// Keeps `current` at what there is of the daemon, for as long as it is
/// polled.
async fn follow(opener: Zenoh, mut appearing: Appearing, current: Arc<watch::Sender<Current>>) {
    let mut made = false;
    loop {
        let session = next(&opener, &mut appearing, made, || {
            current.send_if_modified(|current| {
                let found = !matches!(current, Current::Nobody);
                *current = Current::Nobody;
                found
            });
        })
        .await;
        let mut tokens = match Tokens::of(&session).await {
            Ok(tokens) => tokens,
            Err(error) => {
                warn!(%error, "a session on the daemon's socket couldn't be told of its tokens; waiting for the next daemon");
                drop(session);
                current.send_replace(Current::Nobody);
                made = appearing.appeared().await;
                if !made {
                    // Neither an event nor a session that works: trying
                    // again now would only do the same.
                    error!("this client's link to the daemon has ended");
                    return;
                }
                continue;
            }
        };
        debug!("linked to the daemon's socket");
        current.send_replace(Current::Linked(tokens.linked(session.clone())));
        made = kept_while(&mut tokens, &mut appearing).await;
        debug!("the session on the daemon's socket is let go of");
        // Let go of, and not closed: a call that took the session a
        // moment ago is answered on it, or ends as its daemon does, and
        // the session closes as the last to hold it lets go.
        current.send_replace(Current::Looking);
        drop((tokens, session));
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Mutex;
    use std::sync::atomic::{AtomicUsize, Ordering};
    use std::time::Duration;

    use super::*;

    const BRIEF: Duration = Duration::from_millis(50);

    /// An opener that answers each try at once as a test says, and
    /// counts the tries.
    #[derive(Default)]
    struct Tries {
        /// What each try at once comes to, in order; nobody past the
        /// last.
        at_once: Mutex<Vec<Tried<&'static str>>>,
        tried_at_once: AtomicUsize,
        kept_trying: AtomicUsize,
    }

    const LET_IN: Tried<&str> = Tried::Opened("at once");

    impl Tries {
        fn answering(at_once: impl IntoIterator<Item = Tried<&'static str>>) -> Self {
            let mut at_once: Vec<_> = at_once.into_iter().collect();
            at_once.reverse();
            Self {
                at_once: Mutex::new(at_once),
                ..Self::default()
            }
        }
    }

    impl Opener for Tries {
        type Opened = &'static str;

        async fn at_once(&self) -> Tried<&'static str> {
            self.tried_at_once.fetch_add(1, Ordering::Relaxed);
            self.at_once.lock().unwrap().pop().unwrap_or(Tried::Nobody)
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
    }

    /// How often nobody was found.
    fn counting() -> (Arc<AtomicUsize>, impl Fn()) {
        let nobody = Arc::new(AtomicUsize::new(0));
        let count = Arc::clone(&nobody);
        (nobody, move || {
            count.fetch_add(1, Ordering::Relaxed);
        })
    }

    #[tokio::test]
    async fn a_daemon_already_there_is_linked_to_without_waiting() {
        let (_make, mut appearing) = made();
        let tries = Tries::answering([LET_IN]);
        let (nobody, told) = counting();
        assert_eq!(next(&tries, &mut appearing, false, told).await, "at once");
        assert_eq!(appearing.waited, 0);
        assert_eq!(tries.kept_trying.load(Ordering::Relaxed), 0);
        assert_eq!(nobody.load(Ordering::Relaxed), 0, "nobody was missing");
    }

    #[tokio::test]
    async fn no_daemon_is_waited_for_by_its_socket_s_file() {
        let (make, mut appearing) = made();
        let tries = Tries::answering([Tried::Nobody, LET_IN]);
        let (nobody, told) = counting();
        make.send(()).unwrap();
        assert_eq!(next(&tries, &mut appearing, false, told).await, "at once");
        assert_eq!(appearing.waited, 1);
        assert_eq!(tries.tried_at_once.load(Ordering::Relaxed), 2);
        assert_eq!(tries.kept_trying.load(Ordering::Relaxed), 0);
        assert_eq!(nobody.load(Ordering::Relaxed), 1);
    }

    /// Nothing is tried again until the file is made: no timer.
    #[tokio::test]
    async fn nothing_is_tried_while_no_file_is_made() {
        let (make, mut appearing) = made();
        let tries = Tries::answering([Tried::Nobody, LET_IN]);
        let (nobody, told) = counting();
        let waiting = next(&tries, &mut appearing, false, told);
        tokio::pin!(waiting);
        assert!(tokio::time::timeout(BRIEF, &mut waiting).await.is_err());
        assert_eq!(tries.tried_at_once.load(Ordering::Relaxed), 1);
        assert_eq!(
            nobody.load(Ordering::Relaxed),
            1,
            "known while it is waited for"
        );
        make.send(()).unwrap();
        assert_eq!(waiting.await, "at once");
    }

    #[tokio::test]
    async fn a_refusal_with_the_file_just_made_is_left_to_zenoh_s_trying() {
        let (make, mut appearing) = made();
        let tries = Tries::answering([]);
        make.send(()).unwrap();
        assert_eq!(next(&tries, &mut appearing, false, || {}).await, "trying");
        assert_eq!(tries.kept_trying.load(Ordering::Relaxed), 1);

        // And one made while the last session was had.
        let (_make, mut appearing) = made();
        let tries = Tries::answering([]);
        assert_eq!(next(&tries, &mut appearing, true, || {}).await, "trying");
        assert_eq!(appearing.waited, 0);
    }

    /// Somebody at the socket who doesn't let the session in, as a
    /// daemon that is stalled, makes no file for anybody to hear: it is
    /// tried for until it does, and never taken for nobody.
    #[tokio::test]
    async fn somebody_there_who_does_not_answer_is_left_to_zenoh_s_trying() {
        let (_make, mut appearing) = made();
        let tries = Tries::answering([Tried::Unanswered]);
        let (nobody, told) = counting();
        assert_eq!(next(&tries, &mut appearing, false, told).await, "trying");
        assert_eq!(appearing.waited, 0, "no file is waited for");
        assert_eq!(nobody.load(Ordering::Relaxed), 0, "somebody is there");
    }

    #[tokio::test]
    async fn a_watch_that_fails_leaves_zenoh_s_trying() {
        let (make, mut appearing) = made();
        drop(make);
        let tries = Tries::answering([]);
        assert_eq!(next(&tries, &mut appearing, false, || {}).await, "trying");
    }

    /// Tokens over a subscription that is never fed: what a test sends
    /// stands for what it would hear.
    async fn tokens(held: &[&str]) -> (mpsc::UnboundedSender<(bool, String)>, Tokens, Session) {
        let dir = tempfile::tempdir().unwrap();
        let socket = dir.path().join("zenoh.sock");
        let router = zenoh::open(bootstrap::router_config(&socket).unwrap())
            .await
            .unwrap();
        let (hear, edges) = mpsc::unbounded_channel();
        let subscriber = router
            .liveliness()
            .declare_subscriber("ctrlassist/alive/nothing")
            .callback(|_| {})
            .await
            .unwrap();
        let tokens = Tokens {
            held: watch::Sender::new(held.iter().map(ToString::to_string).collect()),
            edges,
            _subscriber: subscriber,
        };
        (hear, tokens, router)
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn a_session_is_kept_until_its_daemon_s_token_goes() {
        let daemon = keys::daemon_alive();
        let (make, mut appearing) = made();
        let (hear, mut tokens, _router) = tokens(&[&daemon]).await;
        let held = tokens.held.subscribe();
        {
            let kept = kept_while(&mut tokens, &mut appearing);
            tokio::pin!(kept);
            assert!(tokio::time::timeout(BRIEF, &mut kept).await.is_err());
            // Made anew while the token is there: kept, and remembered.
            make.send(()).unwrap();
            // Another's token coming and going is taken in, and no more.
            hear.send((true, "ctrlassist/alive/client/tui/a1/0.6.0".into()))
                .unwrap();
            assert!(tokio::time::timeout(BRIEF, &mut kept).await.is_err());
            assert_eq!(held.borrow().len(), 2);
            hear.send((false, daemon.clone())).unwrap();
            assert!(kept.await, "the file was made anew meanwhile");
        }
        assert!(!held.borrow().contains(&daemon), "taken in as it went");

        let (_make, mut appearing) = made();
        let (hear, mut tokens, _router) = self::tokens(&[&daemon]).await;
        hear.send((false, daemon)).unwrap();
        assert!(!kept_while(&mut tokens, &mut appearing).await);
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn a_session_whose_daemon_holds_no_token_goes_as_the_file_is_made_anew() {
        let daemon = keys::daemon_alive();
        let (make, mut appearing) = made();
        let (hear, mut tokens, _router) = tokens(&[]).await;
        // A token going that was never there says nothing.
        hear.send((false, daemon.clone())).unwrap();
        make.send(()).unwrap();
        assert!(kept_while(&mut tokens, &mut appearing).await);

        // A watch that failed is listened to no more, and the token is:
        // one that comes after all, and then goes.
        let (make, mut appearing) = made();
        drop(make);
        let (hear, mut tokens, _router) = self::tokens(&[]).await;
        hear.send((true, daemon.clone())).unwrap();
        hear.send((false, daemon)).unwrap();
        assert!(!kept_while(&mut tokens, &mut appearing).await);
    }

    /// The watch as the link waits on it: the socket's file made is
    /// heard, by a directory that wasn't there, and a watch that can't
    /// be placed is said not to hear.
    #[tokio::test]
    async fn the_socket_s_file_made_is_waited_for_on_the_runtime() {
        let dir = tempfile::tempdir().unwrap();
        let socket = dir.path().join("later/zenoh.sock");
        let mut appearing = Appearing::of(&socket);
        {
            let waiting = appearing.appeared();
            tokio::pin!(waiting);
            assert!(tokio::time::timeout(BRIEF, &mut waiting).await.is_err());
            assert!(!socket.parent().unwrap().exists(), "nothing is made by it");
            std::fs::create_dir(socket.parent().unwrap()).unwrap();
            std::fs::write(&socket, "").unwrap();
            assert!(waiting.await);
        }

        // Nothing above this one is there to watch.
        let mut deaf = Appearing(None);
        assert!(!deaf.appeared().await);
    }

    /// The real trying: a session opened before any router is let in
    /// once one comes, and a client that went meanwhile is waited for by
    /// nothing.
    #[tokio::test(flavor = "multi_thread")]
    async fn zenoh_s_own_trying_is_let_in_once_a_router_comes() {
        let dir = tempfile::Builder::new()
            .prefix("ca")
            .tempdir_in("/tmp")
            .unwrap();
        let socket = dir.path().join("zenoh.sock");
        let opener = Zenoh {
            socket: socket.clone(),
        };
        assert!(matches!(opener.at_once().await, Tried::Nobody));
        // A file with nobody behind it is nobody too.
        drop(std::os::unix::net::UnixListener::bind(&socket).unwrap());
        assert!(matches!(opener.at_once().await, Tried::Nobody));
        // Somebody who takes a connection and says nothing is somebody.
        std::fs::remove_file(&socket).unwrap();
        let silent = std::os::unix::net::UnixListener::bind(&socket).unwrap();
        let abandoned = opener.trying();
        tokio::pin!(abandoned);
        assert!(tokio::time::timeout(BRIEF, &mut abandoned).await.is_err());
        drop(silent);
        std::fs::remove_file(&socket).unwrap();

        let trying = opener.trying();
        tokio::pin!(trying);
        assert!(tokio::time::timeout(BRIEF, &mut trying).await.is_err());
        let _router = zenoh::open(bootstrap::router_config(&socket).unwrap())
            .await
            .unwrap();
        let session = tokio::time::timeout(Duration::from_secs(20), trying)
            .await
            .expect("let in at zenoh's next try");
        assert!(session.is_some());
        assert!(matches!(opener.at_once().await, Tried::Opened(_)));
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
        let ended = tokio::time::timeout(Duration::from_secs(10), async {
            while held.upgrade().is_some() {
                tokio::time::sleep(Duration::from_millis(5)).await;
            }
        });
        assert!(
            ended.await.is_ok(),
            "the task that follows the socket outlived its link"
        );
    }

    /// A path that can't be an endpoint is refused as the link is made.
    #[tokio::test]
    async fn a_socket_path_that_is_no_endpoint_is_refused() {
        use std::os::unix::ffi::OsStrExt;

        let path = Path::new(std::ffi::OsStr::from_bytes(b"/tmp/\xff.sock"));
        assert!(Link::following(path).is_err());
    }
}
