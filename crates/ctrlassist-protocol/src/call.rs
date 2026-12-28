//! How a call can end without a reply of its type, and the time limits
//! a call goes by: what a caller and whoever it calls for share,
//! whatever carries the call.

use std::time::Duration;

use crate::error::WireError;

/// The time limit on a call's reply once a matched queryable has the
/// query. It applies to every rpc except an
/// [`untimed`](crate::endpoint::Unary::UNTIMED) one.
pub const RPC_TIMEOUT: Duration = Duration::from_secs(5);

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
    /// What carries the call, the local zenoh session, failed it.
    Transport {
        /// The rpc key the call addressed.
        key: String,
        /// The failure of what carried the call: zenoh's, from declaring
        /// the querier, tracking its matching status, or sending the
        /// query.
        source: Box<dyn std::error::Error + Send + Sync>,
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
