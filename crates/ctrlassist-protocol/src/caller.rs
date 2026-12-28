//! The client half of an rpc: calls that are sent only once a service
//! is known to match.
//!
//! A [`Caller`] holds one declared querier for each exact rpc key, and
//! every call waits for the querier's matching status before it sends
//! the query. A query sent while no queryable matches would end at once
//! without a reply; waiting rules out that race, because a queryable
//! that matches is one the query can be routed to. The test
//! `a_call_waits_for_its_service_and_is_answered_once_it_is_there` in
//! `tests/it/wire.rs` holds this rule.
//!
//! A service that is still absent at the deadline fails the call with
//! [`RpcError::Unavailable`]. Liveliness tokens are only for
//! *displaying* which services are present; whether an rpc can be sent
//! is for the querier to say.

use std::collections::HashMap;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use serde::Serialize;
use serde::de::DeserializeOwned;
use zenoh::Session;
use zenoh::bytes::Encoding;
use zenoh::query::Querier;

use crate::endpoint::Unary;
use crate::error::WireError;

/// The time limit on a call's reply once a matched queryable has the
/// query. It applies to every rpc except an
/// [`untimed`](crate::endpoint::Unary::UNTIMED) one.
pub const RPC_TIMEOUT: Duration = Duration::from_secs(5);

/// The time limit an untimed rpc's query is declared with: six hours.
/// zenoh has no query without a limit. The caller normally ends the
/// wait because the service has gone, and not because of this limit.
///
/// The limit is finite because zenoh's session spawns a task for each
/// query, which sleeps for the query's whole limit whatever becomes of
/// the query. The session holds the task until then or until the
/// session closes. With an unlimited query, a long-lived client such as
/// the tray or the window would keep one task for every start, stop,
/// update and change it ever made.
///
/// Six hours is far longer than anything such a write waits for (a
/// driver's re-bind, the kernel making a virtual pad, the disk). The
/// limit is therefore reached only by a service that is still there and
/// will never answer, and a client holds at most the tasks for the last
/// six hours of writes.
const UNTIMED_LIMIT: Duration = Duration::from_secs(6 * 60 * 60);

/// How long a call waits for a matching queryable to become routable
/// before it fails with [`RpcError::Unavailable`].
///
/// Route propagation on a fresh link completes in tens of milliseconds.
/// The margin covers a service that is still starting.
pub const MATCHING_DEADLINE: Duration = Duration::from_secs(2);

/// The reasons an rpc call can end without a typed reply.
#[derive(Debug)]
#[non_exhaustive]
pub enum RpcError {
    /// The service refused the request.
    Service(WireError),
    /// No service matched the key within [`MATCHING_DEADLINE`].
    Unavailable {
        /// The rpc key that no queryable matched.
        key: String,
    },
    /// A service had the query but didn't reply within [`RPC_TIMEOUT`],
    /// or within six hours for an untimed rpc.
    Timeout {
        /// The rpc key the query was sent on.
        key: String,
    },
    /// The query closed without a reply after a service had matched,
    /// because the service dropped it mid-call. For a write, the
    /// outcome is unknown.
    NoReply {
        /// The rpc key the query was sent on.
        key: String,
    },
    /// The local zenoh session failed the call.
    Transport {
        /// The rpc key the call addressed.
        key: String,
        /// The zenoh failure, from declaring the querier, tracking its
        /// matching status, or sending the query.
        source: zenoh::Error,
    },
    /// The reply isn't the rpc's response type, or the error payload
    /// isn't a [`WireError`].
    Undecodable {
        /// The rpc key the reply came from.
        key: String,
        /// The JSON decoding failure.
        source: serde_json::Error,
    },
}

impl std::fmt::Display for RpcError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Service(error) => write!(f, "{} ({})", error.message, error.code),
            Self::Unavailable { key } => {
                write!(f, "no rpc service for {key} within {MATCHING_DEADLINE:?}")
            }
            Self::Timeout { key } => write!(f, "rpc {key} wasn't answered in time"),
            Self::NoReply { key } => write!(f, "the service dropped rpc {key} without a reply"),
            Self::Transport { key, .. } => write!(f, "the zenoh session failed rpc {key}"),
            Self::Undecodable { key, .. } => {
                write!(f, "the reply to rpc {key} couldn't be decoded")
            }
        }
    }
}

impl std::error::Error for RpcError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::Transport { source, .. } => Some(source.as_ref()),
            Self::Undecodable { source, .. } => Some(source),
            _ => None,
        }
    }
}

/// Makes rpc calls over one zenoh session, sending each only once a
/// service matches its key.
///
/// Queriers are cached by key, so a repeated call doesn't declare one
/// again and its matching status is already resolved. The cache is
/// never evicted: a long-lived client keeps a querier for each rpc it
/// has called, which is a few dozen, each of them cheap.
#[derive(Debug)]
pub struct Caller {
    session: Session,
    queriers: Mutex<HashMap<String, Arc<Querier<'static>>>>,
}

impl Caller {
    /// Creates a caller over `session`. Nothing is declared yet: each
    /// key's querier is declared on the first call to it.
    pub fn new(session: Session) -> Self {
        Self {
            session,
            queriers: Mutex::new(HashMap::new()),
        }
    }

    /// Calls the rpc `R` and returns its one typed reply. The query is
    /// sent once a service matches the rpc's key.
    ///
    /// If the query closes without a reply, it is sent once more only
    /// if `R::REISSUE` is set, as it is for reads. A write may have
    /// created state before its reply was lost, so it returns an error
    /// instead of risking creating that state twice.
    ///
    /// A call to an [`untimed`](Unary::UNTIMED) rpc waits until the
    /// service replies or drops the query, or until the link to the
    /// service goes. It gives up only after six hours, a limit that
    /// exists so that zenoh's task for the query ends. A caller that
    /// must not keep waiting for a service that is still there but
    /// stopping drops the call when the service's liveliness token
    /// goes, as the SDK's clients do.
    ///
    /// # Errors
    ///
    /// - [`RpcError::Service`] if the service refuses the request.
    /// - [`RpcError::Unavailable`] if no service matches the key within
    ///   [`MATCHING_DEADLINE`].
    /// - [`RpcError::Timeout`] if the service doesn't reply within the
    ///   rpc's time limit.
    /// - [`RpcError::NoReply`] if the query closes without a reply, for
    ///   a read on the second attempt too.
    /// - [`RpcError::Transport`] if the local zenoh session fails the
    ///   call.
    /// - [`RpcError::Undecodable`] if the reply can't be decoded.
    pub async fn call<R: Unary>(
        &self,
        target: &R::Target,
        request: &R::Request,
    ) -> Result<R::Response, RpcError> {
        let key = R::key(target);
        let bytes = self
            .call_raw(&key, &encode(request), R::UNTIMED, R::REISSUE)
            .await?;
        decode(&key, &bytes)
    }

    /// Calls the rpc at `key` with the encoded request `body`, and
    /// returns the reply as it came, still encoded: for a caller that
    /// passes a call on for another and doesn't know its types.
    /// `untimed` and `reissue` are the rpc's own
    /// [`UNTIMED`](Unary::UNTIMED) and [`REISSUE`](Unary::REISSUE).
    ///
    /// # Errors
    ///
    /// As [`call`](Self::call), but never with
    /// [`RpcError::Undecodable`], the reply being decoded by whoever
    /// the call is passed on for.
    pub async fn call_raw(
        &self,
        key: &str,
        body: &[u8],
        untimed: bool,
        reissue: bool,
    ) -> Result<Vec<u8>, RpcError> {
        let timeout = if untimed { UNTIMED_LIMIT } else { RPC_TIMEOUT };
        let querier = self.querier(key, timeout).await?;
        self.wait_matching(&querier).await?;
        match query_once(&querier, body).await {
            Err(RpcError::NoReply { .. }) if reissue => {
                self.wait_matching(&querier).await?;
                query_once(&querier, body).await
            }
            outcome => outcome,
        }
    }

    /// Returns the cached querier for `key`, declaring it if there is
    /// none yet. Its queries take a single reply and wait `timeout` for
    /// it. A key belongs to one rpc, so its timeout is always the same.
    async fn querier(
        &self,
        key: &str,
        timeout: Duration,
    ) -> Result<Arc<Querier<'static>>, RpcError> {
        if let Some(querier) = self
            .queriers
            .lock()
            .expect("no code panics while the querier cache lock is held, so it is never poisoned")
            .get(key)
        {
            return Ok(Arc::clone(querier));
        }
        let declared = Arc::new(
            self.session
                .declare_querier(key.to_string())
                .timeout(timeout)
                .await
                .map_err(|source| transport(key, source))?,
        );
        // A concurrent first call for this key may have declared a
        // querier too. The one cached first is kept, and the other is
        // undeclared when it is dropped.
        Ok(Arc::clone(
            self.queriers
                .lock()
                .expect(
                    "no code panics while the querier cache lock is held, so it is never poisoned",
                )
                .entry(key.to_string())
                .or_insert(declared),
        ))
    }

    /// Waits, for at most [`MATCHING_DEADLINE`], until the querier has
    /// a matching queryable that a query can be routed to.
    ///
    /// Liveliness tokens can't tell this, because a token's arrival
    /// races the propagation of the queryable's route.
    async fn wait_matching(&self, querier: &Querier<'static>) -> Result<(), RpcError> {
        let key = querier.key_expr().as_str();
        if matching_status(querier).await?.matching() {
            return Ok(());
        }
        let listener = querier
            .matching_listener()
            .await
            .map_err(|source| transport(key, source))?;
        // Check again now that the listener exists: a service may have
        // started to match between the status read and the listener's
        // declaration.
        if matching_status(querier).await?.matching() {
            return Ok(());
        }
        tokio::time::timeout(MATCHING_DEADLINE, async {
            while let Ok(status) = listener.recv_async().await {
                if status.matching() {
                    return Ok(());
                }
            }
            Err(transport(key, "matching listener closed".into()))
        })
        .await
        .map_err(|_| RpcError::Unavailable {
            key: key.to_string(),
        })?
    }
}

async fn matching_status(
    querier: &Querier<'static>,
) -> Result<zenoh::matching::MatchingStatus, RpcError> {
    querier
        .matching_status()
        .await
        .map_err(|source| transport(querier.key_expr().as_str(), source))
}

/// Sends one query and returns the payload of its first reply.
async fn query_once(querier: &Querier<'static>, body: &[u8]) -> Result<Vec<u8>, RpcError> {
    let key = querier.key_expr().as_str().to_string();
    let replies = querier
        .get()
        .payload(body.to_vec())
        .encoding(Encoding::APPLICATION_JSON)
        .await
        .map_err(|source| transport(&key, source))?;
    match replies.recv_async().await {
        Ok(reply) => reply_bytes(&key, reply),
        // The channel closed empty, so the query ended with no replies.
        // A service had matched, so this is the rare case of a query
        // dropped mid-call, and not the routing race.
        Err(_) => Err(RpcError::NoReply { key }),
    }
}

fn transport(key: &str, source: zenoh::Error) -> RpcError {
    RpcError::Transport {
        key: key.to_string(),
        source,
    }
}

fn encode<T: Serialize + ?Sized>(body: &T) -> Vec<u8> {
    serde_json::to_vec(body)
        .expect("rpc bodies are structs and string-keyed maps, which always encode as JSON")
}

fn decode<T: DeserializeOwned>(key: &str, bytes: &[u8]) -> Result<T, RpcError> {
    serde_json::from_slice(bytes).map_err(|source| RpcError::Undecodable {
        key: key.to_string(),
        source,
    })
}

/// Returns a reply's payload, or the call's failure: the service's
/// [`WireError`], or the synthetic reply zenoh makes when a query times
/// out.
fn reply_bytes(key: &str, reply: zenoh::query::Reply) -> Result<Vec<u8>, RpcError> {
    match reply.result() {
        Ok(sample) => Ok(sample.payload().to_bytes().into_owned()),
        Err(err) => {
            let bytes = err.payload().to_bytes();
            match serde_json::from_slice::<WireError>(&bytes) {
                Ok(error) => Err(RpcError::Service(error)),
                // zenoh reports a query's timeout as a synthetic
                // `ReplyError("Timeout")`, which isn't a `WireError`. It
                // gets its own error so that a slow service can be told
                // apart from one that reported an error. The whole
                // payload is compared, so that a newer service's refusal
                // that merely mentions a timeout is reported as
                // undecodable and not as a timeout.
                Err(_) if *bytes == *b"Timeout" => Err(RpcError::Timeout {
                    key: key.to_string(),
                }),
                Err(source) => Err(RpcError::Undecodable {
                    key: key.to_string(),
                    source,
                }),
            }
        }
    }
}
