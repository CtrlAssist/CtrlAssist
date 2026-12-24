//! The error an rpc is refused with. Every `reply_err` payload has this
//! shape: clients branch on `code` and show `message`.

use serde::{Deserialize, Deserializer, Serialize, Serializer};

/// Declares the error codes of rpc replies. One line per code generates
/// the enum (serialized as the kebab-case string), `as_str`, `ALL`, and
/// the parsing of a code read from the wire.
macro_rules! error_codes {
        ($( $(#[$meta:meta])* $name:ident = $code:literal, )*) => {
            /// The reason a service refused an rpc: the `code` of
            /// every [`WireError`]. Serialized as its kebab-case
            /// string.
            ///
            /// A code this version doesn't know, which a later release
            /// of the daemon may add, is read as [`ErrorCode::Unknown`]
            /// holding the code as received, so the refusal and its
            /// message still reach the caller.
            #[non_exhaustive]
            #[derive(Debug, Clone, PartialEq, Eq, Hash)]
            pub enum ErrorCode {
                $( $(#[$meta])* $name, )*
                /// A code this version doesn't know, from a daemon of a
                /// later release. The request was still refused, for a
                /// reason that only the message gives.
                Unknown(UnknownCode),
            }

            impl ErrorCode {
                /// Every code this version knows, in declaration order.
                pub const ALL: &[Self] = &[$(Self::$name),*];

                /// Returns the code as it is written on the wire.
                #[must_use]
                pub fn as_str(&self) -> &str {
                    match self {
                        $( Self::$name => $code, )*
                        Self::Unknown(code) => code.as_str(),
                    }
                }

                /// Returns the code that `wire` names: one this version
                /// knows, or otherwise [`ErrorCode::Unknown`] holding
                /// it.
                fn from_wire(wire: String) -> Self {
                    match wire.as_str() {
                        $( $code => Self::$name, )*
                        _ => Self::Unknown(UnknownCode(wire.into_boxed_str())),
                    }
                }
            }
        };
    }

/// A refusal code this version doesn't know, as received on the wire.
/// One is created only by reading a reply, so it never holds a code
/// that [`ErrorCode`] names.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct UnknownCode(Box<str>);

impl UnknownCode {
    /// Returns the code as received on the wire.
    #[must_use]
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl Serialize for ErrorCode {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.serialize_str(self.as_str())
    }
}

impl<'de> Deserialize<'de> for ErrorCode {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        String::deserialize(deserializer).map(Self::from_wire)
    }
}

error_codes! {
    /// The request body doesn't decode as the rpc's request type, or a
    /// value in it was refused.
    BadRequest = "bad-request",
    /// The query's key names no rpc of the family it reached.
    UnknownRpc = "unknown-rpc",
    /// No known pad matches the given name.
    UnknownPad = "unknown-pad",
    /// More than one known pad matches the given name.
    AmbiguousPad = "ambiguous-pad",
    /// The pad is known but not connected, and the request needs it to
    /// be. Also a pad whose setup is starting or taking up a change,
    /// which can't be reached until it has.
    PadDisconnected = "pad-disconnected",
    /// The pad is connected, and the request is only for one that
    /// isn't.
    PadConnected = "pad-connected",
    /// The pad has no rumble motors that the kernel can drive.
    PadWithoutRumble = "pad-without-rumble",
    /// Nothing `identify` was asked to use can be used on the pad now.
    /// Either the buzz wasn't asked for and nothing else asked for can
    /// be used: the pad lacks it, the daemon has no audio to play a
    /// tone with, or a setup has the pad without hiding it, which
    /// leaves only a USB pad's speaker. Or the pad isn't buzzed,
    /// because that wasn't asked for or it has no rumble, and its
    /// lights and speaker are reached by a raw node that can't be
    /// opened.
    NothingToIdentifyBy = "nothing-to-identify-by",
    /// The pad couldn't be opened, it refused the operation, or it is
    /// away while its driver is re-bound or another program holds its
    /// raw node. Also a virtual pad whose setup is taking up a change to
    /// its profile.
    PadRefused = "pad-refused",
    /// The profile is invalid. The message says where and why.
    InvalidProfile = "invalid-profile",
    /// No profile is kept under the given name.
    UnknownProfile = "unknown-profile",
    /// A setup with that name already exists.
    SetupExists = "setup-exists",
    /// No setup has the given name.
    UnknownSetup = "unknown-setup",
    /// The setup can't take the request in the state it is in, for one
    /// of these reasons:
    ///
    /// - it is starting, stopping or taking up a change to its profile,
    ///   and the request can be made again once it has;
    /// - it stopped before the change that was requested could be made;
    /// - it has failed, and so selects nothing until it is started
    ///   again.
    SetupBusy = "setup-busy",
    /// The setup couldn't be started, or couldn't take up a change to
    /// its profile. The message says why.
    SetupFailed = "setup-failed",
    /// A pad the request needs is in use by a setup.
    PadInUse = "pad-in-use",
    /// The profile is the reserved default, which is always kept and
    /// can't be deleted.
    ProfileReserved = "profile-reserved",
    /// A settings file is missing or can't be read as settings. The
    /// message says why.
    SettingsUnreadable = "settings-unreadable",
    /// A settings file couldn't be written, so the requested change
    /// wasn't made. The message says which file and why.
    SettingsUnwritable = "settings-unwritable",
    /// The daemon is stopping. It answers the requests it held or had
    /// queued with this code instead of finishing them.
    DaemonShuttingDown = "daemon-shutting-down",
    /// The daemon failed on its side. The request itself may be valid.
    Internal = "internal",
}

impl std::fmt::Display for ErrorCode {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.as_str())
    }
}

/// The typed reason a request was refused, serialized as the payload of
/// zenoh's `reply_err`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct WireError {
    /// Why the service refused. Clients branch on this.
    pub code: ErrorCode,
    /// The refusal as text for a person to read.
    pub message: String,
}

impl WireError {
    /// Creates the error for a request that is malformed or contains a
    /// refused value. `message` says which, for a person to read.
    pub fn bad_request(message: impl Into<String>) -> Self {
        Self {
            code: ErrorCode::BadRequest,
            message: message.into(),
        }
    }

    /// Creates the error for a query that no rpc of the family answers.
    /// `verb` is the query's verb, or its whole key when no verb can be
    /// split out of it.
    pub fn unknown_rpc(verb: &str) -> Self {
        Self {
            code: ErrorCode::UnknownRpc,
            message: format!("no such rpc: {verb}"),
        }
    }

    /// Creates an error with the given code and message.
    pub fn refusal(code: ErrorCode, message: impl Into<String>) -> Self {
        Self {
            code,
            message: message.into(),
        }
    }

    /// Creates the error for a request that is abandoned because the
    /// daemon is stopping.
    pub fn daemon_shutting_down() -> Self {
        Self {
            code: ErrorCode::DaemonShuttingDown,
            message: "the daemon is shutting down".into(),
        }
    }

    /// Creates the error for a failure on the daemon's side, such as a
    /// task it needs being gone or a reply it built being malformed.
    /// The request itself may be valid.
    pub fn internal(message: impl Into<String>) -> Self {
        Self {
            code: ErrorCode::Internal,
            message: message.into(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_code_travels_as_its_kebab_case_string() {
        for code in ErrorCode::ALL {
            let wire = serde_json::to_string(code).unwrap();
            assert_eq!(wire, format!("\"{}\"", code.as_str()));
            assert_eq!(serde_json::from_str::<ErrorCode>(&wire).unwrap(), *code);
            assert_eq!(code.to_string(), code.as_str());
        }
    }

    /// Checks that a refusal with a code that a later release added can
    /// still be read. It keeps its message and its code as they were
    /// sent, and is written back unchanged.
    #[test]
    fn a_code_this_version_does_not_know_keeps_the_refusal() {
        let wire = r#"{"code":"pad-on-fire","message":"the pad is on fire"}"#;
        let refusal: WireError = serde_json::from_str(wire).unwrap();
        assert!(matches!(refusal.code, ErrorCode::Unknown(_)));
        assert_eq!(refusal.code.as_str(), "pad-on-fire");
        assert_eq!(refusal.code.to_string(), "pad-on-fire");
        assert_eq!(refusal.message, "the pad is on fire");
        assert!(!ErrorCode::ALL.contains(&refusal.code));
        assert_eq!(serde_json::to_string(&refusal).unwrap(), wire);
        // Only a string is read as a code.
        assert!(serde_json::from_str::<ErrorCode>("7").is_err());
    }

    #[test]
    fn each_refusal_carries_its_code() {
        assert_eq!(WireError::bad_request("x").code, ErrorCode::BadRequest);
        assert_eq!(WireError::unknown_rpc("x").message, "no such rpc: x");
        assert_eq!(
            WireError::daemon_shutting_down().code,
            ErrorCode::DaemonShuttingDown
        );
        assert_eq!(WireError::internal("x").code, ErrorCode::Internal);
        let refusal = WireError::refusal(ErrorCode::UnknownPad, "no pad is called x");
        assert_eq!(refusal.code.as_str(), "unknown-pad");
        assert_eq!(refusal.message, "no pad is called x");
    }
}
