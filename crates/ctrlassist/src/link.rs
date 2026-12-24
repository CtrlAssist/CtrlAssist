//! A client's link to the daemon: what it reaches the daemon by for as
//! long as it lives, which is one zenoh session in client mode for each
//! lifetime of the daemon.
//!
//! The daemon is a router on one socket and its clients are zenoh's
//! clients, whose every declaration the router relays. A session in
//! client mode can't be opened before the router is there, so the link
//! waits for the daemon on something that isn't zenoh: the socket's file
//! being made, by the protocol's watch. How a session is tried for, and
//! where zenoh's own retry is leaned on, is [`opening`]'s.
//!
//! A session is let go of as the daemon's liveliness token goes from it,
//! closing once whatever was asked on it has ended, and the wait begins
//! again. One let in by a daemon that holds no token, as one that is
//! stopping, is let go of as the socket's file is made anew, by the
//! daemon that comes next.
//!
//! Each session holds the liveliness tokens the daemon has, kept whole
//! from the moment it is the link's: the daemon's own and every
//! client's. One subscription to them is declared, asking for those
//! there already, and then the daemon is asked which it holds. A
//! subscription's history doesn't say when it has all arrived; the
//! answer to the question does end, and it comes on the same link after
//! the history, so its end is the history's too. What the answer itself
//! holds can't be gone by: zenoh, in the client's own process, passes
//! over a token it has already handed that session, so the answer to a
//! session that has just been sent its tokens as history is that there
//! are none. And only a token that came by the subscription is one whose
//! going is said when the session is lost, as when the daemon is killed:
//! one learned from an answer alone is forgotten by zenoh, and would
//! stay. The set is kept by the subscription's own callback, so it is as
//! current as what the session has been sent. A session's tokens are
//! over once its daemon's has gone: none is held from then, whatever
//! comes after, the session being one the link lets go of.
//!
//! Everything in the SDK that reads a token reads it here, and nothing
//! else subscribes to one.

mod appearing;
mod opening;

use std::collections::BTreeSet;
use std::future::Future;
use std::path::Path;
use std::sync::{Arc, Mutex};

use ctrlassist_protocol::caller::{Caller, MATCHING_DEADLINE};
use ctrlassist_protocol::keys;
use ctrlassist_protocol::payload::{Client, ClientKind};
use tokio::sync::watch;
use tracing::{debug, error, warn};
use zenoh::Session;
use zenoh::pubsub::Subscriber;
use zenoh::sample::{Sample, SampleKind};

use self::appearing::{Appearing, Appears};
use self::opening::{Zenoh, next};
use crate::task::Task;
use crate::{Error, Result, Service};

/// Whether the liveliness token `key` says `service` is there: the
/// daemon's own, or a tray's, read as the list of clients reads it, so
/// that what isn't a client's token is no tray.
pub(crate) fn says(service: Service, key: &str) -> bool {
    match service {
        Service::Daemon => key == keys::daemon_alive(),
        Service::Tray => {
            Client::of_key(key).is_some_and(|client| client.kind == ClientKind::Tray.as_str())
        }
    }
}

/// The tokens among `held` that say `service` is there.
pub(crate) fn of(held: &BTreeSet<String>, service: Service) -> BTreeSet<String> {
    held.iter()
        .filter(|key| says(service, key))
        .cloned()
        .collect()
}

/// A session on the daemon's socket, with the rpcs' caller over it and
/// the liveliness tokens its daemon holds.
#[derive(Debug)]
pub(crate) struct Linked {
    pub(crate) session: Session,
    pub(crate) caller: Arc<Caller>,
    /// Every token the daemon holds, whole and kept current: see the
    /// module docs. None once its daemon's has gone, or the session has.
    tokens: watch::Receiver<BTreeSet<String>>,
}

impl Linked {
    /// The tokens the daemon holds, as they come and go.
    pub(crate) fn tokens(&self) -> watch::Receiver<BTreeSet<String>> {
        self.tokens.clone()
    }

    /// Whether `service`'s token is there now.
    pub(crate) fn has(&self, service: Service) -> bool {
        self.tokens.borrow().iter().any(|key| says(service, key))
    }

    /// Returns once `service`'s token isn't there: at once if it isn't
    /// now.
    pub(crate) async fn gone(&self, service: Service) {
        let mut held = self.tokens();
        // An error is the sender gone, with the session.
        let _ = held
            .wait_for(|held| !held.iter().any(|key| says(service, key)))
            .await;
    }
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

impl Current {
    /// The session, if there is one.
    pub(crate) fn linked(&self) -> Option<Arc<Linked>> {
        match self {
            Self::Linked(linked) => Some(Arc::clone(linked)),
            Self::Looking | Self::Nobody => None,
        }
    }
}

/// A client's link: see the module docs. Every copy is the same link,
/// which is let go with the last.
#[derive(Debug, Clone)]
pub(crate) struct Link {
    current: Arc<watch::Sender<Current>>,
    /// What keeps `current`: the task that follows the socket, or the
    /// one that waits for a caller's own session to be over.
    _keeping: Arc<Task>,
}

impl Link {
    /// The link at `socket`, with a session whenever a daemon is there.
    /// Called on a runtime.
    ///
    /// # Errors
    ///
    /// Fails with [`Error::Transport`] if `socket` can't be a zenoh
    /// endpoint.
    pub(crate) fn following(socket: &Path) -> Result<Self> {
        let opener =
            Zenoh::on(socket).map_err(|e| Error::transport("name the daemon's socket", e))?;
        let current = Arc::new(watch::Sender::new(Current::Looking));
        let keeping = Task::spawn(follow(opener, Appearing::of(socket), Arc::clone(&current)));
        Ok(Self {
            current,
            _keeping: Arc::new(keeping),
        })
    }

    /// A link that is `session` for as long as it is kept, and nobody
    /// once that session's tokens are over: the caller's own, which
    /// nothing here opens again.
    pub(crate) async fn kept(session: Session) -> Self {
        let (current, keeping) = match Tokens::of(&session).await {
            Ok(tokens) => {
                let current = Arc::new(watch::Sender::new(Current::Linked(tokens.linked(session))));
                let over = Arc::clone(&current);
                let keeping = Task::spawn(async move {
                    tokens.over().await;
                    over.send_replace(Current::Nobody);
                });
                (current, keeping)
            }
            Err(error) => {
                warn!(%error, "the session given can't be told of the daemon's tokens: no daemon is taken to be behind it");
                (
                    Arc::new(watch::Sender::new(Current::Nobody)),
                    Task::spawn(async {}),
                )
            }
        };
        Self {
            current,
            _keeping: Arc::new(keeping),
        }
    }

    /// What the link has, as it changes.
    pub(crate) fn sessions(&self) -> watch::Receiver<Current> {
        self.current.subscribe()
    }

    /// The session there is now.
    pub(crate) fn now(&self) -> Option<Arc<Linked>> {
        self.current.borrow().linked()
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
            Ok(Ok(current)) => current.linked(),
            // Not found out in time, or the link let go.
            _ => None,
        }
    }

    /// Keeps what `declare` makes on each session the link has, dropped
    /// as that session goes: a subscription or a token, which is one
    /// session's and is made again on the next. For as long as the
    /// [`Each`] is kept.
    pub(crate) fn on_each<T, F, Fut>(&self, mut declare: F) -> Each
    where
        T: Send + 'static,
        F: FnMut(Arc<Linked>) -> Fut + Send + 'static,
        Fut: Future<Output = Option<T>> + Send + 'static,
    {
        let mut sessions = self.sessions();
        let declaring = Task::spawn(async move {
            loop {
                let linked = sessions.borrow_and_update().linked();
                let declared = match linked {
                    Some(linked) => declare(linked).await,
                    None => None,
                };
                // Held until the link has something else, or is let go.
                let there = sessions.changed().await.is_ok();
                drop(declared);
                if !there {
                    return;
                }
            }
        });
        Each {
            _declaring: declaring,
            _link: self.clone(),
        }
    }
}

/// Something kept on each session of a link, for as long as this is.
#[derive(Debug)]
#[must_use = "dropping it lets go of what it keeps on each session"]
pub(crate) struct Each {
    _declaring: Task,
    /// Kept so that the keeping outlasts the client it was asked of: the
    /// task has only the link's sessions, which end with the link.
    _link: Link,
}

/// A token's coming or going.
#[derive(Debug)]
enum Edge {
    Came(String),
    Went(String),
}

/// A session's tokens, as its subscription's callback keeps them.
#[derive(Debug)]
struct Keeping {
    /// Where the session is: until the daemon has answered, what the
    /// subscription hears is put by for after its answer.
    heard: Mutex<Heard>,
    held: watch::Sender<BTreeSet<String>>,
    /// Whether the session's tokens are over: its daemon's went, or the
    /// subscription did, with the session.
    over: watch::Sender<bool>,
}

#[derive(Debug)]
enum Heard {
    /// What has come and gone, in order, before the daemon's answer.
    Before(Vec<Edge>),
    During,
    Over,
}

impl Keeping {
    fn new(heard: Heard, held: BTreeSet<String>) -> Self {
        Self {
            heard: Mutex::new(heard),
            held: watch::Sender::new(held),
            over: watch::Sender::new(false),
        }
    }

    fn lock(&self) -> std::sync::MutexGuard<'_, Heard> {
        self.heard
            .lock()
            .expect("nothing panics while a session's tokens are held")
    }

    /// Takes in what the subscription heard.
    fn hear(&self, edge: Edge) {
        let mut heard = self.lock();
        match &mut *heard {
            Heard::Before(edges) => edges.push(edge),
            Heard::During => self.take(&mut heard, edge),
            Heard::Over => {}
        }
    }

    /// The daemon has answered with `answered`: with what was heard
    /// before, that is every token it holds.
    fn answered(&self, answered: BTreeSet<String>) {
        let mut heard = self.lock();
        let Heard::Before(edges) = std::mem::replace(&mut *heard, Heard::During) else {
            // Over already, the session having gone as it was asked.
            *heard = Heard::Over;
            return;
        };
        self.held.send_modify(|held| held.extend(answered));
        for edge in edges {
            self.take(&mut heard, edge);
        }
    }

    /// Takes in one coming or going, under the lock, so that none is
    /// taken out of order. The daemon's own going is the session's
    /// tokens over.
    fn take(&self, heard: &mut Heard, edge: Edge) {
        if matches!(heard, Heard::Over) {
            return;
        }
        match edge {
            Edge::Came(key) => {
                self.held.send_if_modified(|held| held.insert(key));
            }
            Edge::Went(key) if key == keys::daemon_alive() => self.end(heard),
            Edge::Went(key) => {
                self.held.send_if_modified(|held| held.remove(&key));
            }
        }
    }

    fn end(&self, heard: &mut Heard) {
        *heard = Heard::Over;
        self.held.send_if_modified(|held| {
            let any = !held.is_empty();
            held.clear();
            any
        });
        self.over.send_replace(true);
    }
}

/// Ends a session's tokens as its subscription's callback is dropped,
/// which zenoh does as the subscription or its session goes.
struct Ending(Arc<Keeping>);

impl Drop for Ending {
    fn drop(&mut self) {
        let keeping = &self.0;
        keeping.end(&mut keeping.lock());
    }
}

/// A session's liveliness tokens, and the subscription that keeps them.
struct Tokens<S = Subscriber<()>> {
    keeping: Arc<Keeping>,
    _subscriber: S,
}

impl Tokens {
    /// Subscribes to every token on `session`, then asks its daemon
    /// which it holds, and has them whole once that is answered: see the
    /// module docs.
    async fn of(session: &Session) -> zenoh::Result<Self> {
        let keeping = Arc::new(Keeping::new(Heard::Before(Vec::new()), BTreeSet::new()));
        let ending = Ending(Arc::clone(&keeping));
        let subscriber = session
            .liveliness()
            .declare_subscriber(keys::alive_wild())
            .history(true)
            .callback(move |sample: Sample| {
                let key = sample.key_expr().to_string();
                ending.0.hear(match sample.kind() {
                    SampleKind::Put => Edge::Came(key),
                    SampleKind::Delete => Edge::Went(key),
                });
            })
            .await?;
        let replies = session.liveliness().get(keys::alive_wild()).await?;
        let mut answered = BTreeSet::new();
        while let Ok(reply) = replies.recv_async().await {
            match reply.result() {
                Ok(sample) => {
                    answered.insert(sample.key_expr().to_string());
                }
                // Not an answer that ended: what was heard may not be all.
                Err(error) => {
                    return Err(
                        format!("the daemon wasn't heard out on its tokens: {error:?}").into(),
                    );
                }
            }
        }
        keeping.answered(answered);
        Ok(Self {
            keeping,
            _subscriber: subscriber,
        })
    }
}

impl<S> Tokens<S> {
    /// `session` with these tokens, for the link to have.
    fn linked(&self, session: Session) -> Arc<Linked> {
        Arc::new(Linked {
            caller: Arc::new(Caller::new(session.clone())),
            session,
            tokens: self.keeping.held.subscribe(),
        })
    }

    fn has_the_daemons(&self) -> bool {
        self.keeping.held.borrow().contains(&keys::daemon_alive())
    }

    /// Returns once the session's tokens are over.
    async fn over(&self) {
        let mut over = self.keeping.over.subscribe();
        // The sender is kept with these tokens, which are borrowed.
        let _ = over.wait_for(|over| *over).await;
    }
}

/// Returns when the session of `tokens` is to be let go of: its tokens
/// are over, or the socket's file was made anew while its daemon held
/// no token, as by the daemon that comes after one that was stopping.
async fn kept_while<S>(tokens: &Tokens<S>, appearing: &mut impl Appears) {
    let mut heard = true;
    loop {
        tokio::select! {
            () = tokens.over() => return,
            made = appearing.appeared(), if heard => {
                if !made {
                    heard = false;
                } else if !tokens.has_the_daemons() {
                    return;
                }
            }
        }
    }
}

/// Keeps `current` at what there is of the daemon, for as long as it is
/// polled.
async fn follow(opener: Zenoh, mut appearing: Appearing, current: Arc<watch::Sender<Current>>) {
    loop {
        let session = next(&opener, &mut appearing, &current).await;
        let tokens = match Tokens::of(&session).await {
            Ok(tokens) => tokens,
            Err(error) => {
                warn!(%error, "a session on the daemon's socket couldn't be told of its tokens; waiting for the next daemon");
                drop(session);
                current.send_replace(Current::Nobody);
                if !appearing.appeared().await {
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
        kept_while(&tokens, &mut appearing).await;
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
    use std::time::Duration;

    use tokio::sync::mpsc;

    use super::*;

    const BRIEF: Duration = Duration::from_millis(50);

    /// A file made each time a test says so.
    struct Made(mpsc::UnboundedReceiver<()>);

    impl Appears for Made {
        async fn appeared(&mut self) -> bool {
            self.0.recv().await.is_some()
        }
    }

    fn made() -> (mpsc::UnboundedSender<()>, Made) {
        let (make, makings) = mpsc::unbounded_channel();
        (make, Made(makings))
    }

    /// Tokens the daemon has answered with `held`, fed by a test in
    /// place of a subscription.
    fn fed(held: &[&str]) -> Tokens<()> {
        Tokens {
            keeping: Arc::new(Keeping::new(
                Heard::During,
                held.iter().map(ToString::to_string).collect(),
            )),
            _subscriber: (),
        }
    }

    fn came(key: &str) -> Edge {
        Edge::Came(key.to_string())
    }

    fn went(key: &str) -> Edge {
        Edge::Went(key.to_string())
    }

    const TUI: &str = "ctrlassist/alive/client/tui/a1/0.6.0";
    const TRAY: &str = "ctrlassist/alive/client/tray/b2/0.6.0";

    /// What is heard before the daemon's answer is put by, and taken in
    /// after it, in order: a token that went meanwhile is gone, one that
    /// came is there, and one only the answer has is there too.
    #[test]
    fn what_is_heard_before_the_answer_comes_after_it() {
        let daemon = keys::daemon_alive();
        let keeping = Keeping::new(Heard::Before(Vec::new()), BTreeSet::new());
        keeping.hear(came(&daemon));
        keeping.hear(came(TUI));
        keeping.hear(went(TUI));
        assert!(keeping.held.borrow().is_empty(), "not the link's yet");
        keeping.answered(BTreeSet::from([TUI.to_string(), TRAY.to_string()]));
        assert_eq!(
            *keeping.held.borrow(),
            BTreeSet::from([daemon.clone(), TRAY.to_string()])
        );
        assert!(!*keeping.over.borrow());

        // From then on, as it is heard.
        keeping.hear(went(TRAY));
        keeping.hear(went("ctrlassist/alive/client/gui/never/0.6.0"));
        assert_eq!(*keeping.held.borrow(), BTreeSet::from([daemon]));
    }

    /// The daemon's token going is the session's tokens over: none is
    /// held from then, whatever comes after, a daemon's token on the
    /// same session among it. So a daemon that dies and one that comes
    /// in its place are never taken for one.
    #[test]
    fn a_session_s_tokens_are_over_once_its_daemon_s_has_gone() {
        let daemon = keys::daemon_alive();
        let tokens = fed(&[&daemon, TUI]);
        let held = tokens.keeping.held.subscribe();
        tokens.keeping.hear(went(&daemon));
        assert!(held.borrow().is_empty());
        assert!(*tokens.keeping.over.borrow());
        tokens.keeping.hear(came(&daemon));
        tokens.keeping.hear(came(TRAY));
        assert!(held.borrow().is_empty(), "over stays over");

        // Gone before it answered, with what it then answers.
        let keeping = Keeping::new(Heard::Before(Vec::new()), BTreeSet::new());
        keeping.hear(came(&daemon));
        keeping.hear(went(&daemon));
        keeping.answered(BTreeSet::from([TUI.to_string()]));
        assert!(keeping.held.borrow().is_empty() && *keeping.over.borrow());

        // And as the subscription goes, with its session.
        let keeping = Arc::new(Keeping::new(Heard::During, BTreeSet::from([daemon])));
        drop(Ending(Arc::clone(&keeping)));
        assert!(keeping.held.borrow().is_empty() && *keeping.over.borrow());
        keeping.answered(BTreeSet::from([TUI.to_string()]));
        assert!(keeping.held.borrow().is_empty());
    }

    #[tokio::test]
    async fn a_session_is_kept_until_its_tokens_are_over() {
        let daemon = keys::daemon_alive();
        let (make, mut appearing) = made();
        let tokens = fed(&[&daemon]);
        let kept = kept_while(&tokens, &mut appearing);
        tokio::pin!(kept);
        assert!(tokio::time::timeout(BRIEF, &mut kept).await.is_err());
        // The file made anew while the daemon's token is there is its
        // own, heard late: kept.
        make.send(()).unwrap();
        tokens.keeping.hear(came(TUI));
        assert!(tokio::time::timeout(BRIEF, &mut kept).await.is_err());
        tokens.keeping.hear(went(&daemon));
        kept.await;
    }

    #[tokio::test]
    async fn a_session_whose_daemon_holds_no_token_goes_as_the_file_is_made_anew() {
        let daemon = keys::daemon_alive();
        let (make, mut appearing) = made();
        let tokens = fed(&[]);
        make.send(()).unwrap();
        kept_while(&tokens, &mut appearing).await;

        // A watch that failed is listened to no more, and the tokens
        // are: the daemon's, which comes after all, and then goes.
        let (make, mut appearing) = made();
        drop(make);
        let tokens = fed(&[]);
        let kept = kept_while(&tokens, &mut appearing);
        tokio::pin!(kept);
        assert!(tokio::time::timeout(BRIEF, &mut kept).await.is_err());
        tokens.keeping.hear(came(&daemon));
        assert!(tokio::time::timeout(BRIEF, &mut kept).await.is_err());
        tokens.keeping.hear(went(&daemon));
        kept.await;
    }

    #[test]
    fn a_tray_s_token_is_one_that_reads_as_a_tray_s() {
        assert!(says(Service::Daemon, &keys::daemon_alive()));
        assert!(!says(Service::Daemon, TRAY));
        assert!(says(Service::Tray, TRAY));
        assert!(!says(Service::Tray, TUI));
        assert!(!says(
            Service::Tray,
            "ctrlassist/alive/client/tray/NOT-AN-ID/0.6.0"
        ));
        let held = BTreeSet::from([keys::daemon_alive(), TRAY.to_string(), TUI.to_string()]);
        assert_eq!(of(&held, Service::Tray), BTreeSet::from([TRAY.to_string()]));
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
}
