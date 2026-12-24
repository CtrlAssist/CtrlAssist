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
//! there already, and then the daemon is asked which it holds; the two
//! are taken together once the answer has ended. That is for what zenoh
//! does, which the architecture's "A router and its clients" has in
//! full:
//!
//! - A subscription's history doesn't say when it has all arrived. The
//!   answer to the question does end, and it comes on the same link
//!   after the history, so its end is the history's too.
//! - What the answer itself holds can't be gone by. zenoh, in the
//!   client's own process, passes over a token it has already handed
//!   that session, so a session that is being sent its tokens as
//!   history is answered with none of them, some or all.
//! - Only a token that came by the subscription is one whose going is
//!   said when the session is lost, as when the daemon is killed: one
//!   learned from an answer alone is forgotten by zenoh, and would stay.
//!
//! An answer that ends in an error, as one a stalled daemon is late
//! with, is taken with what did come, and the subscription brings the
//! rest as the daemon sends it. The set is kept by the subscription's
//! own callback, so it is as current as what the session has been sent.
//! A session's tokens are over once its daemon's has gone: none is held
//! from then, whatever comes after, the session being one the link lets
//! go of.
//!
//! Everything in the SDK that reads a token reads it here, and nothing
//! else subscribes to one.

mod appearing;
mod opening;

use std::collections::BTreeSet;
use std::future::Future;
use std::path::Path;
use std::sync::Arc;

use ctrlassist_protocol::caller::{Caller, MATCHING_DEADLINE, RpcError};
use ctrlassist_protocol::endpoint::Unary;
use ctrlassist_protocol::keys;
use ctrlassist_protocol::payload::ClientKind;
use tokio::sync::watch;
use tracing::{debug, error, warn};
use zenoh::Session;
use zenoh::pubsub::Subscriber;
use zenoh::sample::{Sample, SampleKind};
use zenoh::session::LinkEventsListener;

use self::appearing::{Appearing, Appears};
use self::opening::{SessionOpener, next_session};
use crate::task::Task;
use crate::{Error, Result, Service};

/// Whether the liveliness token `key` is `service`'s: the daemon's own,
/// or a tray's, read as the list of clients reads it, so that what isn't
/// a client's token is no tray.
fn is_token_of(service: Service, key: &str) -> bool {
    match service {
        Service::Daemon => key == keys::daemon_alive(),
        Service::Tray => keys::parse_client_alive(key)
            .is_some_and(|(kind, ..)| kind == ClientKind::Tray.as_str()),
    }
}

/// A token's coming or going.
#[derive(Debug, PartialEq, Eq)]
pub(crate) enum Edge {
    Came(String),
    Went(String),
}

/// The liveliness tokens a session's daemon holds, as the session's
/// subscription keeps them: see the module docs.
#[derive(Debug, PartialEq, Eq)]
pub(crate) enum Tokens {
    /// Until the daemon has answered which it holds: what has come and
    /// gone meanwhile, in order.
    Asking(Vec<Edge>),
    /// Every token the daemon holds.
    Whole(BTreeSet<String>),
    /// The daemon's own went, or the subscription did, with its session.
    Over,
}

impl Tokens {
    /// The tokens held: none until they are whole, and none once over.
    pub(crate) fn keys(&self) -> impl Iterator<Item = &String> {
        let whole = match self {
            Self::Whole(keys) => Some(keys),
            Self::Asking(_) | Self::Over => None,
        };
        whole.into_iter().flatten()
    }

    /// Whether a token of `service`'s is held.
    pub(crate) fn has(&self, service: Service) -> bool {
        self.keys().any(|key| is_token_of(service, key))
    }

    /// The tokens held that are `service`'s.
    pub(crate) fn of(&self, service: Service) -> BTreeSet<String> {
        self.keys()
            .filter(|key| is_token_of(service, key))
            .cloned()
            .collect()
    }

    /// Takes in what the subscription heard; whether what is held
    /// changed. The daemon's own going is the tokens over.
    fn hear(&mut self, edge: Edge) -> bool {
        match (&mut *self, edge) {
            (Self::Asking(edges), edge) => {
                edges.push(edge);
                false
            }
            (Self::Whole(keys), Edge::Came(key)) => keys.insert(key),
            (Self::Whole(_), Edge::Went(key)) if key == keys::daemon_alive() => self.end(),
            (Self::Whole(keys), Edge::Went(key)) => keys.remove(&key),
            (Self::Over, _) => false,
        }
    }

    /// The daemon has answered with `answered`: with what was heard
    /// meanwhile, taken in after it and in order, that is every token it
    /// holds. Whether what is held changed.
    fn answered(&mut self, answered: BTreeSet<String>) -> bool {
        let Self::Asking(edges) = self else {
            // Over already, the session having gone as it was asked.
            return false;
        };
        let edges = std::mem::take(edges);
        *self = Self::Whole(answered);
        for edge in edges {
            self.hear(edge);
        }
        true
    }

    /// Ends them; whether they weren't over already.
    fn end(&mut self) -> bool {
        !matches!(std::mem::replace(self, Self::Over), Self::Over)
    }
}

/// Returns as `tokens` change, and never once they can't any more: their
/// sender gone is the session let go of, which its link has said or says
/// next.
pub(crate) async fn changed(tokens: &mut watch::Receiver<Tokens>) {
    if tokens.changed().await.is_err() {
        std::future::pending::<()>().await;
    }
}

/// Returns once `tokens` are over.
async fn over(tokens: &mut watch::Receiver<Tokens>) {
    // Their sender gone is the subscription gone, which ended them.
    let _ = tokens
        .wait_for(|tokens| matches!(tokens, Tokens::Over))
        .await;
}

/// A session on the daemon's socket, with the rpcs' caller over it and
/// the liveliness tokens its daemon holds.
#[derive(Debug)]
pub(crate) struct Linked {
    pub(crate) session: Session,
    caller: Caller,
    tokens: watch::Receiver<Tokens>,
    /// Whether the session's link to its daemon is lost, as zenoh says
    /// it: before it ends what was asked on the session, and before it
    /// takes the session's tokens back.
    link_lost: watch::Receiver<bool>,
}

impl Linked {
    /// The tokens the daemon holds, as they come and go.
    pub(crate) fn tokens(&self) -> watch::Receiver<Tokens> {
        self.tokens.clone()
    }

    /// Whether `service`'s token is there now.
    pub(crate) fn has(&self, service: Service) -> bool {
        self.tokens.borrow().has(service)
    }

    /// Returns once `service`'s token isn't there: at once if it isn't
    /// now.
    async fn until_gone(&self, service: Service) {
        // An error is the sender gone, with the session.
        let _ = self.tokens().wait_for(|tokens| !tokens.has(service)).await;
    }

    /// Returns once the session's link to its daemon is lost.
    async fn until_link_lost(&self) {
        if self.link_lost.clone().wait_for(|lost| *lost).await.is_err() {
            // Its sender gone is the session let go of, with nothing
            // said of its link.
            std::future::pending::<()>().await;
        }
    }

    /// Calls `service`'s rpc `R` on this session, and fails with
    /// [`Error::Gone`] where the service went before it answered:
    ///
    /// - The session's link was lost, as when the daemon is killed.
    ///   zenoh says so before it ends what was asked on the session, so
    ///   a call that ends there with no answer is told from one the
    ///   service let drop, which is [`Error::Timeout`].
    /// - For an [`untimed`](Unary::UNTIMED) rpc, the service's
    ///   liveliness token went from the session, or isn't there as the
    ///   call is made: a service already going isn't asked what it may
    ///   not finish.
    ///
    /// An answer that is there as either happens is the answer. An rpc
    /// the service holds is answered once: the daemon, as it stops,
    /// answers what it holds and has queued that it is stopping
    /// ([`Error::Stopping`]) before its token goes. One that reaches it
    /// after that, and before the token goes, finds nothing to answer
    /// it, and a server that ends otherwise, as by a panic, drops what
    /// it holds: either ends the call with no answer, as
    /// [`Error::Timeout`]. An untimed rpc otherwise waits for as long
    /// as the protocol's caller does, six hours, a limit there so that
    /// zenoh's task for the query ends; every other rpc for the
    /// protocol's own time.
    pub(crate) async fn call<R: Unary<Target = ()>>(
        &self,
        service: Service,
        request: &R::Request,
    ) -> Result<R::Response> {
        let gone = Error::Gone { service };
        if R::UNTIMED && !self.has(service) {
            return Err(gone);
        }
        let went = async {
            tokio::select! {
                () = self.until_link_lost() => {}
                () = self.until_gone(service), if R::UNTIMED => {}
            }
        };
        tokio::select! {
            biased;
            outcome = self.caller.call::<R>(&(), request) => outcome.map_err(|error| {
                // Nothing answered, on a link that is lost: nothing was
                // there to.
                let unanswered = matches!(error, RpcError::NoReply { .. } | RpcError::Unavailable { .. });
                if unanswered && *self.link_lost.borrow() {
                    gone
                } else {
                    Error::from_rpc(service, error)
                }
            }),
            () = went => Err(gone),
        }
    }
}

/// What a link has of the daemon now.
#[derive(Debug, Clone)]
pub(crate) enum Current {
    /// Not found out yet: a session is being tried for.
    Looking,
    /// Nobody is listening on the socket, or a session a caller gave is
    /// over.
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
    current: watch::Sender<Current>,
    /// What keeps `current`: the task that follows the socket, or the
    /// one that waits for a caller's own session to be over.
    _task: Arc<Task>,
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
        let opener = SessionOpener::on(socket)
            .map_err(|e| Error::transport("name the daemon's socket", e))?;
        let current = watch::Sender::new(Current::Looking);
        let task = Task::spawn(follow(opener, Appearing::of(socket), current.clone()));
        Ok(Self {
            current,
            _task: Arc::new(task),
        })
    }

    /// A link that is `session` for as long as it is kept, and nobody
    /// once that session's tokens are over: the caller's own, which
    /// nothing here opens again.
    pub(crate) async fn on(session: Session) -> Self {
        let subscribed = Subscribed::to(&session)
            .await
            .inspect_err(|error| warn!(%error, "the session given can't be told of the daemon's tokens: no daemon is taken to be behind it"))
            .ok();
        let current = watch::Sender::new(match &subscribed {
            Some(subscribed) => Current::Linked(subscribed.linked(session)),
            None => Current::Nobody,
        });
        let ended = current.clone();
        let task = Task::spawn(async move {
            if let Some(subscribed) = subscribed {
                over(&mut subscribed.tokens.subscribe()).await;
                ended.send_replace(Current::Nobody);
            }
        });
        Self {
            current,
            _task: Arc::new(task),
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

/// Ends a session's tokens as its subscription's callback is dropped,
/// which zenoh does as the subscription or its session goes.
struct Ending(watch::Sender<Tokens>);

impl Drop for Ending {
    fn drop(&mut self) {
        self.0.send_if_modified(Tokens::end);
    }
}

/// A session's subscription to its daemon's liveliness tokens, and the
/// tokens it keeps.
struct Subscribed {
    tokens: watch::Sender<Tokens>,
    link_lost: watch::Sender<bool>,
    _subscriber: Subscriber<()>,
    _link_events: LinkEventsListener<()>,
}

impl Subscribed {
    /// Subscribes to every token on `session`, then asks its daemon
    /// which it holds, and has them whole once that is answered: see the
    /// module docs.
    async fn to(session: &Session) -> zenoh::Result<Self> {
        let link_lost = watch::Sender::new(false);
        let link_events = session
            .info()
            .link_events_listener()
            .callback({
                let link_lost = link_lost.clone();
                // A session in client mode has the one link, which zenoh
                // dials again by itself.
                move |event| {
                    link_lost.send_replace(event.kind() == SampleKind::Delete);
                }
            })
            .await?;
        let tokens = watch::Sender::new(Tokens::Asking(Vec::new()));
        let ending = Ending(tokens.clone());
        let subscriber = session
            .liveliness()
            .declare_subscriber(keys::alive_wild())
            .history(true)
            .callback(move |sample: Sample| {
                let key = sample.key_expr().to_string();
                let edge = match sample.kind() {
                    SampleKind::Put => Edge::Came(key),
                    SampleKind::Delete => Edge::Went(key),
                };
                ending.0.send_if_modified(|tokens| tokens.hear(edge));
            })
            .await?;
        let replies = session.liveliness().get(keys::alive_wild()).await?;
        let mut answered = BTreeSet::new();
        while let Ok(reply) = replies.recv_async().await {
            match reply.result() {
                Ok(sample) => {
                    answered.insert(sample.key_expr().to_string());
                }
                // The session is kept: the subscription brings what the
                // answer didn't, and a session let go of here would be
                // waited for by a file its running daemon never makes
                // again.
                Err(error) => {
                    warn!(
                        ?error,
                        "the daemon wasn't heard out on its tokens: they come as it sends them"
                    );
                }
            }
        }
        tokens.send_if_modified(|tokens| tokens.answered(answered));
        Ok(Self {
            tokens,
            link_lost,
            _subscriber: subscriber,
            _link_events: link_events,
        })
    }

    /// `session` with these tokens, for the link to have.
    fn linked(&self, session: Session) -> Arc<Linked> {
        Arc::new(Linked {
            caller: Caller::new(session.clone()),
            session,
            tokens: self.tokens.subscribe(),
            link_lost: self.link_lost.subscribe(),
        })
    }
}

/// Returns when the session of `tokens` is to be let go of: its tokens
/// are over, or the socket's file was made anew while its daemon held
/// no token, as by the daemon that comes after one that was stopping.
async fn until_let_go(tokens: &mut watch::Receiver<Tokens>, appearing: &mut impl Appears) {
    loop {
        tokio::select! {
            () = over(tokens) => return,
            made = appearing.appeared() => {
                if !made {
                    // The file can't be heard made any more.
                    return over(tokens).await;
                }
                if !tokens.borrow().has(Service::Daemon) {
                    return;
                }
            }
        }
    }
}

/// Keeps `current` at what there is of the daemon, for as long as it is
/// polled.
async fn follow(opener: SessionOpener, mut appearing: Appearing, current: watch::Sender<Current>) {
    loop {
        let session = next_session(&opener, &mut appearing, &current).await;
        let subscribed = match Subscribed::to(&session).await {
            Ok(subscribed) => subscribed,
            // Only a session that has closed refuses a subscription or a
            // question, and none closes that this has just opened.
            Err(error) => {
                warn!(%error, "a session on the daemon's socket took no subscription to its tokens; waiting for the next daemon");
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
        current.send_replace(Current::Linked(subscribed.linked(session.clone())));
        until_let_go(&mut subscribed.tokens.subscribe(), &mut appearing).await;
        debug!("the session on the daemon's socket is let go of");
        // Let go of, and not closed: a call that took the session a
        // moment ago is answered on it, or ends as its daemon does, and
        // the session closes as the last to hold it lets go.
        current.send_replace(Current::Looking);
        drop((subscribed, session));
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

    fn whole(held: &[&str]) -> Tokens {
        Tokens::Whole(held.iter().map(ToString::to_string).collect())
    }

    fn came(key: &str) -> Edge {
        Edge::Came(key.to_string())
    }

    fn went(key: &str) -> Edge {
        Edge::Went(key.to_string())
    }

    /// What a subscription's callback does with what it hears.
    fn hear(tokens: &watch::Sender<Tokens>, edge: Edge) {
        tokens.send_if_modified(|tokens| tokens.hear(edge));
    }

    const TUI: &str = "ctrlassist/alive/client/tui/a1/0.6.0";
    const TRAY: &str = "ctrlassist/alive/client/tray/b2/0.6.0";

    /// What is heard before the daemon's answer is put by, and taken in
    /// after it, in order: a token that went meanwhile is gone, one that
    /// came is there, and one only the answer has is there too.
    #[test]
    fn what_is_heard_before_the_answer_comes_after_it() {
        let daemon = keys::daemon_alive();
        let mut tokens = Tokens::Asking(Vec::new());
        assert!(!tokens.hear(came(&daemon)));
        tokens.hear(came(TUI));
        tokens.hear(went(TUI));
        assert_eq!(tokens.keys().count(), 0, "not whole yet");
        assert!(tokens.answered(BTreeSet::from([TUI.to_string(), TRAY.to_string()])));
        assert_eq!(tokens, whole(&[&daemon, TRAY]));

        // From then on, as it is heard, and said only where it changes
        // what is held.
        assert!(tokens.hear(went(TRAY)));
        assert!(!tokens.hear(went("ctrlassist/alive/client/gui/never/0.6.0")));
        assert!(!tokens.hear(came(&daemon)));
        assert_eq!(tokens, whole(&[&daemon]));
    }

    /// The daemon's token going is the session's tokens over: none is
    /// held from then, whatever comes after, a daemon's token on the
    /// same session among it. So a daemon that dies and one that comes
    /// in its place are never taken for one.
    #[test]
    fn a_session_s_tokens_are_over_once_its_daemon_s_has_gone() {
        let daemon = keys::daemon_alive();
        let mut tokens = whole(&[&daemon, TUI]);
        assert!(tokens.hear(went(&daemon)));
        assert_eq!(tokens, Tokens::Over);
        assert!(!tokens.hear(came(&daemon)));
        assert!(!tokens.hear(came(TRAY)));
        assert_eq!(tokens.keys().count(), 0, "over stays over");

        // Gone before it answered, with what it then answers.
        let mut tokens = Tokens::Asking(Vec::new());
        tokens.hear(came(&daemon));
        tokens.hear(went(&daemon));
        tokens.answered(BTreeSet::from([TUI.to_string()]));
        assert_eq!(tokens, Tokens::Over);

        // And as the subscription goes, with its session: before the
        // answer, which then changes nothing, or after it.
        for held in [Tokens::Asking(vec![came(&daemon)]), whole(&[&daemon])] {
            let tokens = watch::Sender::new(held);
            let mut heard = tokens.subscribe();
            drop(Ending(tokens.clone()));
            assert!(heard.has_changed().unwrap());
            assert!(
                !tokens.send_if_modified(|tokens| {
                    tokens.answered(BTreeSet::from([TUI.to_string()]))
                })
            );
            assert_eq!(*heard.borrow_and_update(), Tokens::Over);
            drop(Ending(tokens));
            assert!(
                !heard.has_changed().is_ok_and(|changed| changed),
                "over once"
            );
        }
    }

    #[tokio::test]
    async fn a_session_is_kept_until_its_tokens_are_over() {
        let daemon = keys::daemon_alive();
        let (make, mut appearing) = made();
        let tokens = watch::Sender::new(whole(&[&daemon]));
        let mut held = tokens.subscribe();
        let kept = until_let_go(&mut held, &mut appearing);
        tokio::pin!(kept);
        assert!(tokio::time::timeout(BRIEF, &mut kept).await.is_err());
        // The file made anew while the daemon's token is there is its
        // own, heard late: kept.
        make.send(()).unwrap();
        hear(&tokens, came(TUI));
        assert!(tokio::time::timeout(BRIEF, &mut kept).await.is_err());
        hear(&tokens, went(&daemon));
        kept.await;
    }

    #[tokio::test]
    async fn a_session_whose_daemon_holds_no_token_goes_as_the_file_is_made_anew() {
        let daemon = keys::daemon_alive();
        let (make, mut appearing) = made();
        let tokens = watch::Sender::new(whole(&[]));
        make.send(()).unwrap();
        until_let_go(&mut tokens.subscribe(), &mut appearing).await;

        // A watch that failed is listened to no more, and the tokens
        // are: the daemon's, which comes after all, and then goes.
        let (make, mut appearing) = made();
        drop(make);
        let mut held = tokens.subscribe();
        let kept = until_let_go(&mut held, &mut appearing);
        tokio::pin!(kept);
        assert!(tokio::time::timeout(BRIEF, &mut kept).await.is_err());
        hear(&tokens, came(&daemon));
        assert!(tokio::time::timeout(BRIEF, &mut kept).await.is_err());
        hear(&tokens, went(&daemon));
        kept.await;
    }

    /// Tokens whose sender has gone change no more, and say so to
    /// nobody: the link says what comes next.
    #[tokio::test]
    async fn tokens_that_can_change_no_more_are_waited_on_for_good() {
        let tokens = watch::Sender::new(whole(&[]));
        let mut held = tokens.subscribe();
        hear(&tokens, came(TUI));
        changed(&mut held).await;
        drop(tokens);
        assert!(
            tokio::time::timeout(BRIEF, changed(&mut held))
                .await
                .is_err()
        );
    }

    #[test]
    fn a_tray_s_token_is_one_that_reads_as_a_tray_s() {
        assert!(is_token_of(Service::Daemon, &keys::daemon_alive()));
        assert!(!is_token_of(Service::Daemon, TRAY));
        assert!(is_token_of(Service::Tray, TRAY));
        assert!(!is_token_of(Service::Tray, TUI));
        assert!(!is_token_of(
            Service::Tray,
            "ctrlassist/alive/client/tray/NOT-AN-ID/0.6.0"
        ));
        let held = whole(&[&keys::daemon_alive(), TRAY, TUI]);
        assert!(held.has(Service::Tray) && held.has(Service::Daemon));
        assert_eq!(held.of(Service::Tray), BTreeSet::from([TRAY.to_string()]));
        assert!(!Tokens::Over.has(Service::Daemon));
    }

    /// The last copy of a link dropped ends its task, and with it the
    /// watch and any session.
    #[tokio::test(flavor = "multi_thread")]
    async fn a_link_dropped_while_it_waits_lets_go() {
        let dir = tempfile::tempdir().unwrap();
        let link = Link::following(&dir.path().join("zenoh.sock")).unwrap();
        let mut sessions = link.sessions();
        let copy = link.clone();
        drop(link);
        // Nobody is found there, and no more is said while a copy keeps
        // the link.
        sessions
            .wait_for(|current| matches!(current, Current::Nobody))
            .await
            .unwrap();
        assert!(
            tokio::time::timeout(BRIEF, sessions.changed())
                .await
                .is_err()
        );
        drop(copy);
        let ended = tokio::time::timeout(Duration::from_secs(10), sessions.changed());
        assert!(
            ended.await.expect("the task outlived its link").is_err(),
            "the task that follows the socket says no more"
        );
    }
}
