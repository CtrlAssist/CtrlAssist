//! The seam between the clients and what carries them to the daemon.
//!
//! **Not part of what this crate promises.** It is public so that this
//! project's own crates can give a client another carrier than zenoh, as
//! the bridge does for a page in a browser, and it changes without
//! notice.
//!
//! A [`Session`] is what the clients ask of one lifetime of the daemon:
//! a call by its key, a subscription, the liveliness tokens there are, a
//! token of the client's own, and whether the link is lost. Whatever
//! finds the daemon and loses it says so as [`State`]s, and a client is
//! made on those with `DaemonClient::with_states`.

use std::any::Any;
use std::fmt;
use std::future::Future;
use std::pin::Pin;
use std::sync::Arc;

pub use ctrlassist_protocol::call::RpcError;
use tokio::sync::watch;

use crate::BoxError;
pub use crate::connection::{LivelinessTokens as Tokens, takes_in};

/// What is on a key now, as a subscription delivers it: what was put
/// there, or nothing for a key whose value was deleted.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Sample {
    /// The key it is on.
    pub key: String,
    /// What was put, or `None` for a delete.
    pub body: Option<Vec<u8>>,
}

/// What a subscription is given each sample by.
pub type OnSample = Box<dyn Fn(Sample) + Send + Sync>;

/// A subscription or a token, for as long as it is kept: dropping it
/// undeclares it.
pub type Held = Box<dyn Any + Send + Sync>;

/// What a session's own work answers with.
pub type Doing<'a, T> = Pin<Box<dyn Future<Output = T> + Send + 'a>>;

/// One lifetime of the daemon, as the clients reach it.
pub trait Session: fmt::Debug + Send + Sync + 'static {
    /// Returns what tells this session from any other, in a form that
    /// can be a segment of a key.
    fn id(&self) -> String;

    /// Returns a receiver for the liveliness tokens there are on it.
    fn tokens(&self) -> watch::Receiver<Tokens>;

    /// Returns a receiver for whether its link to the daemon is lost,
    /// which is said before the calls pending on it end and before its
    /// tokens are said to be gone.
    fn link_lost(&self) -> watch::Receiver<bool>;

    /// Subscribes to `key`: from what was published on it before, asking
    /// again for what is missed, if `from_start`, and else from now on.
    /// `on_sample` is given each sample in order, and may be given some
    /// before this answers.
    fn subscribe(
        &self,
        key: String,
        from_start: bool,
        on_sample: OnSample,
    ) -> Doing<'_, Result<Held, BoxError>>;

    /// Declares the liveliness token `key` as this session's own.
    fn declare_token(&self, key: String) -> Doing<'_, Result<Held, BoxError>>;

    /// Calls the rpc at `key` with the encoded request `body`, and
    /// answers with the reply as it came. `untimed` and `reissue` are
    /// the rpc's own.
    fn call(
        &self,
        key: String,
        body: Vec<u8>,
        untimed: bool,
        reissue: bool,
    ) -> Doing<'_, Result<Vec<u8>, RpcError>>;
}

/// A client's sessions as they come and go, read as [`State`]s.
#[derive(Debug)]
pub struct States(pub(crate) watch::Receiver<crate::connection::ConnectionState>);

impl States {
    /// Returns the state now, and marks it seen.
    pub fn now(&mut self) -> State {
        match &*self.0.borrow_and_update() {
            crate::connection::ConnectionState::Connecting => State::Connecting,
            crate::connection::ConnectionState::NoDaemon => State::NoDaemon,
            crate::connection::ConnectionState::Connected(session) => {
                State::Connected(Arc::clone(session.carrier()))
            }
        }
    }

    /// Waits for a state that hasn't been seen. Returns `false` once
    /// the client is gone, and no state will come.
    pub async fn wait_changed(&mut self) -> bool {
        self.0.changed().await.is_ok()
    }
}

/// Whether there is a session, as whatever finds the daemon says it.
#[derive(Clone, Debug)]
pub enum State {
    /// Not known yet: a session is being opened.
    Connecting,
    /// There is no daemon to have a session on.
    NoDaemon,
    /// There is a session.
    Connected(Arc<dyn Session>),
}
