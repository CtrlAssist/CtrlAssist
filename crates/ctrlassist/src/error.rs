//! The SDK's error type. Its variants are named for what a caller can
//! act on. Errors from dependencies are carried as boxed sources and
//! never appear in a signature.

use std::fmt;

#[cfg(feature = "client")]
use ctrlassist_protocol::caller::RpcError;
use ctrlassist_protocol::error::ErrorCode;

/// A boxed cause, kept for `source()` chains and logs.
pub type BoxError = Box<dyn std::error::Error + Send + Sync>;

/// The reason an SDK call failed.
#[non_exhaustive]
#[derive(Debug)]
pub enum Error {
    /// The service refused the request. Nothing was applied, except
    /// for a setup's update: where it needed a restart and the new
    /// start was refused, the setup is stopped, and where the setup
    /// failed as it took up the change, it is left failed. Branch on
    /// `code`.
    Rpc {
        /// The reason for the refusal, for a caller to branch on. It is
        /// [`ErrorCode::Unknown`] for a code added in a later release,
        /// in which case only `message` gives the reason.
        code: ErrorCode,
        /// The service's explanation, in English, for a person to read.
        message: String,
    },
    /// The service isn't running, or isn't reachable yet. Nothing took
    /// the call before the deadline, so a write wasn't applied.
    ///
    /// Retry once the client's `is_available` returns true. A socket
    /// this process has no permission to open gives the same error.
    Unavailable {
        /// The service that was called.
        service: Service,
    },
    /// The service didn't answer: the call timed out, or the service
    /// dropped it. For a write, the outcome is unknown.
    Timeout {
        /// The service that was called.
        service: Service,
    },
    /// The service went away before it answered. For a write, the
    /// outcome is unknown.
    ///
    /// Either the link to the service was lost, as when the daemon is
    /// killed, or the service's liveliness token was gone. The token
    /// matters only to a call that waits for as long as the service is
    /// there: the call fails if the token goes before the answer
    /// arrives, or is absent once the service's version has been
    /// checked. With no service there at all, a call fails with
    /// [`Self::Unavailable`].
    Gone {
        /// The service that was called.
        service: Service,
    },
    /// The service was stopping, and gave this answer in place of the
    /// one requested.
    ///
    /// The call was either one the service held when it began to stop,
    /// such as a start waiting on the hiding service, or one that
    /// reached it while it was stopping. A start or an update that had
    /// begun is undone as the service stops, and a setup that was being
    /// stopped is stopped with it. The service goes away next.
    Stopping {
        /// The service that was called.
        service: Service,
    },
    /// The client's own side failed: the socket's path can't be a zenoh
    /// endpoint, the client's liveliness token couldn't be declared, or
    /// its session failed a call.
    Transport {
        /// What the SDK was doing when it failed.
        what: &'static str,
        /// The underlying failure, if there is one.
        source: Option<BoxError>,
    },
    /// The service runs a version this client can't talk to: one with a
    /// different `major.minor`, or, if either is a pre-release, any
    /// other version. Restart the service or upgrade so that the two
    /// match.
    VersionMismatch {
        /// The service whose version doesn't match.
        service: Service,
        /// The protocol version this SDK speaks.
        ours: String,
        /// The service's version.
        theirs: String,
    },
    /// A reply couldn't be decoded as its rpc's response type.
    Protocol {
        /// The service that sent the reply.
        service: Service,
        /// The decoding failure, which names the rpc.
        source: BoxError,
    },
}

/// A service that the SDK calls.
#[non_exhaustive]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Service {
    /// The daemon, which owns the pads, the profiles and the setups.
    /// [`DaemonClient`](crate::DaemonClient) is its client.
    Daemon,
    /// The tray's settings service, which owns the tray's notification
    /// switches. [`TrayClient`](crate::TrayClient) is its client.
    Tray,
}

impl fmt::Display for Service {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::Daemon => "daemon",
            Self::Tray => "tray",
        })
    }
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Rpc { code, message } => write!(f, "{message} ({code})"),
            Self::Unavailable { service } => write!(f, "the {service} is unavailable"),
            Self::Timeout { service } => write!(f, "the {service} didn't answer"),
            Self::Gone { service } => write!(f, "the {service} went away before it answered"),
            Self::Stopping { service } => {
                write!(
                    f,
                    "the {service} was stopping, and didn't finish what was asked"
                )
            }
            Self::Transport { what, .. } => f.write_str(what),
            Self::VersionMismatch {
                service,
                ours,
                theirs,
            } => write!(
                f,
                "the {service} runs version {theirs}, which this client ({ours}) can't talk to"
            ),
            Self::Protocol { service, .. } => write!(f, "malformed reply from the {service}"),
        }
    }
}

impl std::error::Error for Error {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::Transport {
                source: Some(source),
                ..
            }
            | Self::Protocol { source, .. } => Some(source.as_ref()),
            _ => None,
        }
    }
}

/// The result type of the SDK's calls.
pub type Result<T> = std::result::Result<T, Error>;

impl Error {
    /// Returns the service's refusal code, if the service refused the
    /// request.
    #[must_use]
    pub fn rpc_code(&self) -> Option<ErrorCode> {
        match self {
            Self::Rpc { code, .. } => Some(code.clone()),
            _ => None,
        }
    }

    /// Creates an [`Error::Transport`], a failure of the client's own
    /// side, with its cause.
    #[cfg(feature = "client")]
    pub(crate) fn transport(what: &'static str, source: impl Into<BoxError>) -> Self {
        Self::Transport {
            what,
            source: Some(source.into()),
        }
    }

    /// Converts a failed rpc call's error to the SDK's error, naming the
    /// service. For a transport or decoding failure, the call's error is
    /// kept as the source, with its key and the cause from zenoh or
    /// serde.
    #[cfg(feature = "client")]
    pub(crate) fn from_rpc(service: Service, error: RpcError) -> Self {
        match error {
            RpcError::Service(refusal) if refusal.code == ErrorCode::DaemonShuttingDown => {
                Self::Stopping { service }
            }
            RpcError::Service(refusal) => Self::Rpc {
                code: refusal.code,
                message: refusal.message,
            },
            RpcError::Unavailable { .. } => Self::Unavailable { service },
            RpcError::Timeout { .. } | RpcError::NoReply { .. } => Self::Timeout { service },
            error @ RpcError::Undecodable { .. } => Self::Protocol {
                service,
                source: Box::new(error),
            },
            // A transport failure, or one the protocol added later: keep
            // it as the source.
            error => Self::Transport {
                what: "the zenoh session failed the rpc",
                source: Some(Box::new(error)),
            },
        }
    }
}

// What is tested here is how a call's error reads, which only a client
// has.
#[cfg(all(test, feature = "client"))]
mod tests {
    use ctrlassist_protocol::error::WireError;

    use super::*;

    #[test]
    fn transport_keeps_its_cause_in_source() {
        let cause = std::io::Error::new(std::io::ErrorKind::NotFound, "no such socket");
        let error = Error::transport("connect to the daemon socket", cause);
        assert_eq!(error.to_string(), "connect to the daemon socket");
        let source = std::error::Error::source(&error).expect("transport carries its cause");
        assert_eq!(source.to_string(), "no such socket");
    }

    #[test]
    fn call_outcomes_map_onto_what_a_caller_can_act_on() {
        let key = || "ctrlassist/rpc/daemon/info".to_string();
        let from_rpc = |error| Error::from_rpc(Service::Daemon, error);
        let refusal = from_rpc(RpcError::Service(WireError::bad_request("no")));
        assert_eq!(refusal.rpc_code(), Some(ErrorCode::BadRequest));
        assert_eq!(refusal.to_string(), "no (bad-request)");
        assert!(std::error::Error::source(&refusal).is_none());
        // A code added in a later release is still a refusal.
        let newer: WireError =
            serde_json::from_str(r#"{"code":"pad-on-fire","message":"it's on fire"}"#).unwrap();
        let newer = from_rpc(RpcError::Service(newer));
        assert!(matches!(newer.rpc_code(), Some(ErrorCode::Unknown(_))));
        assert_eq!(newer.to_string(), "it's on fire (pad-on-fire)");

        let dropped = from_rpc(RpcError::NoReply { key: key() });
        assert!(matches!(
            dropped,
            Error::Timeout {
                service: Service::Daemon
            }
        ));
        assert_eq!(dropped.to_string(), "the daemon didn't answer");
        let slow = from_rpc(RpcError::Timeout { key: key() });
        assert!(matches!(slow, Error::Timeout { .. }));
        let gone = Error::Gone {
            service: Service::Daemon,
        };
        assert_eq!(gone.to_string(), "the daemon went away before it answered");
        // A daemon that answers that it is stopping is distinguished
        // from one that went away.
        let stopping = from_rpc(RpcError::Service(WireError::daemon_shutting_down()));
        assert!(matches!(
            stopping,
            Error::Stopping {
                service: Service::Daemon
            }
        ));
        assert_eq!(stopping.rpc_code(), None);
        assert_eq!(
            stopping.to_string(),
            "the daemon was stopping, and didn't finish what was asked"
        );

        let absent = from_rpc(RpcError::Unavailable { key: key() });
        assert_eq!(absent.rpc_code(), None);
        assert_eq!(absent.to_string(), "the daemon is unavailable");
        let no_tray = Error::from_rpc(Service::Tray, RpcError::Unavailable { key: key() });
        assert_eq!(no_tray.to_string(), "the tray is unavailable");

        let malformed = from_rpc(RpcError::Undecodable {
            key: key(),
            source: serde_json::from_str::<u8>("\"x\"").unwrap_err(),
        });
        assert!(matches!(malformed, Error::Protocol { .. }));
        // The chain names the rpc and serde's reason, for the log line a
        // version-skewed client produces.
        let mut chain = malformed.to_string();
        let mut source = std::error::Error::source(&malformed);
        while let Some(cause) = source {
            chain.push_str(": ");
            chain.push_str(&cause.to_string());
            source = cause.source();
        }
        assert!(chain.contains("malformed reply"), "{chain}");
        assert!(chain.contains("daemon/info"), "{chain}");
        assert!(chain.contains("invalid type"), "{chain}");

        let broken = from_rpc(RpcError::Transport {
            key: key(),
            source: "the session closed".into(),
        });
        assert_eq!(broken.to_string(), "the zenoh session failed the rpc");
        assert!(matches!(broken, Error::Transport { .. }));
        let cause = std::error::Error::source(&broken).expect("the call's error is kept");
        assert!(cause.to_string().contains("daemon/info"), "{cause}");

        let mismatch = Error::VersionMismatch {
            service: Service::Daemon,
            ours: "0.5.0".into(),
            theirs: "9.0.0".into(),
        };
        assert_eq!(
            mismatch.to_string(),
            "the daemon runs version 9.0.0, which this client (0.5.0) can't talk to"
        );
    }
}
