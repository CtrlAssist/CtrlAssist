//! Typed rpc endpoints. Each rpc is declared once, in this module, as a
//! key with its request and response types, and both the client and the
//! server derive from that declaration.
//!
//! Clients call an rpc through [`Caller`](crate::caller::Caller) with
//! its marker type. Servers receive a query as their family's
//! `Incoming` enum and match it exhaustively. Each variant carries the
//! decoded request and a [`Responder`](crate::serve::Responder) typed
//! by that rpc. An rpc of the family without a handler, a handler given
//! the wrong body type, and a reply of another rpc's type therefore
//! don't compile.

use serde::Serialize;
use serde::de::DeserializeOwned;

#[cfg(feature = "transport")]
use crate::error::WireError;
use crate::{keys, rpc};

/// An rpc: its key, and the types it carries.
pub trait Rpc {
    /// The type that addresses a call: `()` where the key is the verb's
    /// alone.
    type Target: ?Sized;
    /// The request body, sent as JSON: `()` for an rpc that takes none.
    type Request: Serialize + DeserializeOwned;
    /// The reply body.
    type Response: Serialize + DeserializeOwned;
    /// The rpc's name within its family, for logs.
    const NAME: &'static str;
    /// Returns the rpc's key.
    fn key(target: &Self::Target) -> String;
}

/// An rpc that is answered by exactly one reply.
pub trait Unary: Rpc {
    /// Whether the query is safe to send again when a matched one
    /// closes without a reply. This is so for reads, which neither
    /// create state nor apply a relative effect.
    const REISSUE: bool;
    /// Whether the rpc is a write whose call has no practical time
    /// limit, because its reply waits on work that no fixed limit fits:
    /// the hiding service, the kernel making or dropping a virtual pad,
    /// the input thread handing a setup back, or the disk.
    ///
    /// The call waits for the reply for as long as the service is
    /// there, which the service's liveliness token tells. The service
    /// answers each rpc it holds once: when it stops, it answers with
    /// [`DaemonShuttingDown`] before its token goes. Two kinds of query
    /// are dropped unanswered, which ends their calls too:
    ///
    /// - one that reaches the service after that answer and before its
    ///   token goes;
    /// - one held by a service that ends in another way, such as by a
    ///   panic.
    ///
    /// The query itself is declared with a limit of six hours, only so
    /// that zenoh's task for it ends. A call to any other rpc gives up
    /// after [`RPC_TIMEOUT`](crate::caller::RPC_TIMEOUT).
    ///
    /// [`DaemonShuttingDown`]: crate::error::ErrorCode::DaemonShuttingDown
    const UNTIMED: bool;
}

/// The result of a family's key parser: the verb, and the target for a
/// family whose keys carry one.
#[cfg(feature = "transport")]
pub(crate) trait ParsedKey<'a> {
    type Target;
    fn split(self) -> (Self::Target, &'a str);
}

#[cfg(feature = "transport")]
impl<'a> ParsedKey<'a> for &'a str {
    type Target = ();
    fn split(self) -> ((), &'a str) {
        ((), self)
    }
}

/// Decodes an rpc body. An absent payload is read as JSON `null`.
#[cfg(feature = "transport")]
fn decode_body<T: DeserializeOwned>(payload: &[u8]) -> Result<T, WireError> {
    let payload = if payload.is_empty() {
        b"null".as_slice()
    } else {
        payload
    };
    serde_json::from_slice(payload).map_err(|e| WireError::bad_request(e.to_string()))
}

/// Declares one family of rpcs, each named by a verb. It generates:
///
/// - a marker type for each rpc, implementing [`Rpc`] and [`Unary`].
///   The rpc's kind is `read`, `write`, or `untimed` for a write whose
///   call waits on the service's presence and not on a time limit (see
///   [`Unary::UNTIMED`]);
/// - the family's `Call` enum, which carries each rpc's decoded
///   request;
/// - its `Incoming` enum, which pairs that request with the rpc's
///   [`Responder`](crate::serve::Responder).
///
/// `key` builds an rpc's key, `parse` splits a key back into its target
/// and verb, and `wild` is the wildcard the family's queryable
/// declares. The `key` form reads like a closure but is spliced into
/// each marker's [`Rpc::key`], with `verb` bound to that rpc's verb
/// string.
macro_rules! family {
    (
        $(#[$family_meta:meta])*
        target: $target:ty,
        key: |$tgt:ident, $verb:ident| $key:expr,
        parse: $parse:path,
        wild: $wild:path,
        rpcs: {
            $(
                $(#[$meta:meta])*
                $name:ident = $verb_str:literal ($request:ty) -> $response:ty, $kind:ident;
            )*
        }
    ) => {
        $(
            $(#[$meta])*
            #[derive(Debug, Clone, Copy)]
            pub struct $name;

            impl $crate::endpoint::Rpc for $name {
                type Target = $target;
                type Request = $request;
                type Response = $response;
                const NAME: &'static str = $verb_str;
                fn key($tgt: &$target) -> String {
                    let $verb = $verb_str;
                    $key
                }
            }

            family!(@kind $name $kind);
        )*

        $(#[$family_meta])*
        #[cfg(feature = "transport")]
        #[derive(Debug)]
        pub(crate) enum Call {
            $(
                #[doc = concat!("[`", stringify!($name), "`]'s decoded request.")]
                $name($request),
            )*
        }

        #[cfg(feature = "transport")]
        impl Call {
            /// Decodes a query's verb and body into the rpc the verb
            /// names.
            pub(crate) fn decode(verb: &str, payload: &[u8]) -> Result<Self, $crate::error::WireError> {
                match verb {
                    $( $verb_str => $crate::endpoint::decode_body(payload).map(Self::$name), )*
                    other => Err($crate::error::WireError::unknown_rpc(other)),
                }
            }
        }

        /// A received rpc of this family: its decoded request, and the
        /// responder for the reply it is owed.
        #[cfg(feature = "transport")]
        #[derive(Debug)]
        pub enum Incoming {
            $(
                #[doc = concat!(
                    "[`", stringify!($name), "`]'s decoded request and the responder that owes its reply."
                )]
                $name($request, $crate::serve::Responder<$name>),
            )*
        }

        #[cfg(feature = "transport")]
        impl Incoming {
            /// Returns the wildcard this family's queryable declares.
            pub fn wild() -> String {
                $wild()
            }

            /// Decodes a query received on this family. Returns `None`
            /// for a key that names no rpc of the family or a body that
            /// doesn't decode, after refusing the query.
            pub async fn receive(query: zenoh::query::Query) -> Option<($target, Self)> {
                let parsed = $parse(query.key_expr().as_str())
                    .map($crate::endpoint::ParsedKey::split)
                    .map(|(target, verb)| (target, verb.to_string()));
                let Some((target, verb)) = parsed else {
                    let error = $crate::error::WireError::unknown_rpc(query.key_expr().as_str());
                    $crate::serve::reply_err(&query, &error).await;
                    return None;
                };
                match Call::decode(&verb, &$crate::serve::payload(&query)) {
                    Ok(call) => Some((target, Self::with_responder(call, query))),
                    Err(error) => {
                        $crate::serve::reply_err(&query, &error).await;
                        None
                    }
                }
            }

            fn with_responder(call: Call, query: zenoh::query::Query) -> Self {
                match call {
                    $( Call::$name(request) => {
                        Self::$name(request, $crate::serve::Responder::new(query))
                    } )*
                }
            }
        }
    };
    (@kind $name:ident read) => {
        impl $crate::endpoint::Unary for $name {
            const REISSUE: bool = true;
            const UNTIMED: bool = false;
        }
    };
    (@kind $name:ident write) => {
        impl $crate::endpoint::Unary for $name {
            const REISSUE: bool = false;
            const UNTIMED: bool = false;
        }
    };
    (@kind $name:ident untimed) => {
        impl $crate::endpoint::Unary for $name {
            const REISSUE: bool = false;
            const UNTIMED: bool = true;
        }
    };
}

/// The daemon's own rpcs: `ctrlassist/rpc/daemon/<verb>`.
pub mod daemon {
    use super::{keys, rpc};

    family! {
        /// A decoded daemon rpc.
        target: (),
        key: |_target, verb| keys::daemon_rpc(verb),
        parse: keys::parse_daemon_rpc,
        wild: keys::daemon_rpc_wild,
        rpcs: {
            /// Returns the daemon's version.
            Info = "info" (()) -> rpc::ServiceInfo, read;
            /// Returns the daemon's report of its host: the machine, and
            /// what the daemon may do with the pads' nodes.
            Host = "host" (()) -> rpc::HostReport, read;
            /// Rereads the profiles' files from disk, updates the setups
            /// whose profiles changed, and starts each new or changed
            /// profile that is managed, has no setup and can start.
            Reload = "reload" (()) -> rpc::ReloadReport, untimed;
        }
    }
}

/// The tray's settings rpcs: `ctrlassist/rpc/tray/<verb>`. The tray
/// serves them, not the daemon.
pub mod tray {
    use super::{keys, rpc};

    family! {
        /// A decoded tray rpc.
        target: (),
        key: |_target, verb| keys::tray_rpc(verb),
        parse: keys::parse_tray_rpc,
        wild: keys::tray_rpc_wild,
        rpcs: {
            /// Returns the tray's notification switches.
            Get = "get" (()) -> rpc::NotificationSettings, read;
            /// Sets some of the switches, and replies with all of them.
            Update = "update" (rpc::NotificationSettingsPatch) -> rpc::NotificationSettings, write;
            /// Shows a test notification, whatever the switches are set
            /// to.
            Test = "test" (()) -> rpc::Ack, write;
            /// Returns the tray's version and the path of its settings
            /// file.
            Info = "info" (()) -> rpc::ServiceInfo, read;
            /// Applies a hand edit of the tray's settings file.
            Reload = "reload" (()) -> rpc::SettingsReloadReport, write;
        }
    }
}

/// The profile rpcs: `ctrlassist/rpc/profile/<verb>`.
pub mod profile {
    use super::{keys, rpc};

    family! {
        /// A decoded profile rpc.
        target: (),
        key: |_target, verb| keys::profile_rpc(verb),
        parse: keys::parse_profile_rpc,
        wild: keys::profile_rpc_wild,
        rpcs: {
            /// Checks a profile and reports where it is wrong. Nothing
            /// is kept.
            Validate = "validate" (rpc::ValidateRequest) -> rpc::Validation, read;
            /// Returns the presets' fields, for a client's form.
            Schema = "schema" (()) -> rpc::PresetForm, read;
            /// Keeps a profile durably, once it has been checked: one that
            /// could run, or a preset whose pads are still to choose. One
            /// over 64 KiB is refused.
            Put = "put" (rpc::PutProfileRequest) -> rpc::PutReport, untimed;
            /// Deletes a kept profile.
            Delete = "delete" (rpc::ProfileRequest) -> rpc::Ack, untimed;
        }
    }
}

/// The setup rpcs: `ctrlassist/rpc/setup/<verb>`.
pub mod setup {
    use super::{keys, rpc};

    family! {
        /// A decoded setup rpc.
        target: (),
        key: |_target, verb| keys::setup_rpc(verb),
        parse: keys::parse_setup_rpc,
        wild: keys::setup_rpc_wild,
        rpcs: {
            /// Runs a kept profile. Replies once its virtual pads
            /// exist and it is running or held, or with the reason it
            /// couldn't start.
            Start = "start" (rpc::SetupRequest) -> rpc::Ack, untimed;
            /// Stops a setup. Replies once its virtual pads are gone.
            Stop = "stop" (rpc::SetupRequest) -> rpc::Ack, untimed;
            /// Makes a node select another input or output. Replies
            /// once the input thread has been asked; the setup's state
            /// shows when the change has been made.
            Select = "select" (rpc::SelectRequest) -> rpc::Ack, write;
        }
    }
}

/// The pad rpcs: `ctrlassist/rpc/pad/<verb>`.
pub mod pad {
    use super::{keys, rpc};

    family! {
        /// A decoded pad rpc.
        target: (),
        key: |_target, verb| keys::pad_rpc(verb),
        parse: keys::parse_pad_rpc,
        wild: keys::pad_rpc_wild,
        rpcs: {
            /// Points out a pad by its rumble motors, its lights and
            /// its speaker, whichever are requested and it has, so that
            /// a person can tell which one it is. Replies once that has
            /// started.
            Identify = "identify" (rpc::IdentifyRequest) -> rpc::Ack, write;
            /// Forgets a remembered pad that isn't connected.
            Forget = "forget" (rpc::PadRequest) -> rpc::Ack, untimed;
        }
    }
}
