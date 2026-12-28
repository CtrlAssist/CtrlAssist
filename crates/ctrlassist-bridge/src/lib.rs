//! The bridge: how a client that can't open a zenoh session, a page in a
//! browser, reaches the daemon through one that can.
//!
//! It stands at the SDK's seam (`ctrlassist::seam`): [`Carrier`] carries
//! a client over the frames, and [`serve`] passes the frames on to
//! another client's sessions, so that the SDK knows nothing of it. It is
//! here until zenoh's own client builds for a browser, and can then go
//! with nothing taken out of the SDK.
//!
//! The page and the bridge exchange [`FromPage`] and [`FromBridge`], each
//! a frame of JSON. The bridge is a client on the daemon's socket and
//! passes on what the page asks by its key, without knowing what a key
//! means: a call, a subscription, a liveliness token. It tells the page
//! what a client's own connection would tell it: whether a session is
//! there and which, the liveliness tokens on it, and whether its link is
//! lost. A body crosses as the JSON it is on zenoh.
//!
//! Only keys under [`ROOT`] are passed on.

mod page;
#[cfg(feature = "service")]
mod serve;
#[cfg(target_family = "wasm")]
pub mod web;

use ctrlassist_protocol::error::WireError;
use serde::{Deserialize, Serialize};
use serde_json::Value;

pub use self::page::Carrier;
#[cfg(feature = "service")]
pub use self::serve::serve;

/// What every key the bridge passes on begins with.
pub const ROOT: &str = "ctrlassist/";

/// What the page asks of the bridge. Each names the session it is asked
/// on, as [`FromBridge::Connected`] gave it: one asked on a session that
/// has gone is not done.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "ask", rename_all = "kebab-case")]
pub enum FromPage {
    /// Call the rpc at `key`. Answered by [`FromBridge::Replied`].
    Call {
        /// The page's number for the call, which its reply carries.
        id: u64,
        /// The session it is asked on.
        session: String,
        /// The rpc's key.
        key: String,
        /// The request.
        body: Value,
        /// Whether the rpc may take as long as its work takes.
        untimed: bool,
        /// Whether the rpc is asked once more if it ends with no reply.
        reissue: bool,
    },
    /// Subscribe to `key`. Answered by [`FromBridge::Declared`] or
    /// [`FromBridge::Undeclared`], and by a [`FromBridge::Sample`] for
    /// each sample, which may begin before either.
    Subscribe {
        /// The page's number for the subscription.
        id: u64,
        /// The session it is asked on.
        session: String,
        /// The key expression.
        key: String,
        /// Whether it begins with what was published before, and asks
        /// again for what it misses.
        from_start: bool,
    },
    /// Declare the liveliness token `key` as the page's own. Answered
    /// by [`FromBridge::Declared`] or [`FromBridge::Undeclared`].
    Token {
        /// The page's number for the token.
        id: u64,
        /// The session it is asked on.
        session: String,
        /// The token's key.
        key: String,
    },
    /// End the subscription or withdraw the token `id`.
    Drop {
        /// The number it was asked under.
        id: u64,
    },
}

/// What the bridge tells the page.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "say", rename_all = "kebab-case")]
pub enum FromBridge {
    /// The bridge is looking for the daemon's socket. What was declared
    /// on a session before is gone with it.
    Connecting,
    /// There is no daemon to connect to.
    NoDaemon,
    /// The bridge has a session on the daemon's socket, told from any
    /// other by `session`.
    Connected {
        /// The session's id.
        session: String,
    },
    /// The liveliness tokens on the session, whole, at each change.
    Tokens {
        /// The session they are on.
        session: String,
        /// The tokens' keys, or `None` until all of them have arrived.
        keys: Option<Vec<String>>,
    },
    /// Whether the session's link to the daemon is lost.
    Link {
        /// The session.
        session: String,
        /// Whether the link is lost now.
        lost: bool,
    },
    /// How the call `id` ended.
    Replied {
        /// The page's number for the call.
        id: u64,
        /// What came of it.
        outcome: Outcome,
    },
    /// The subscription or the token `id` is declared.
    Declared {
        /// The number it was asked under.
        id: u64,
    },
    /// The subscription or the token `id` wasn't declared, or is no
    /// longer, and why.
    Undeclared {
        /// The number it was asked under.
        id: u64,
        /// Why, for a log.
        why: String,
    },
    /// A sample of the subscription `id`.
    Sample {
        /// The page's number for the subscription.
        id: u64,
        /// The key it is on.
        key: String,
        /// What was put, or `None` for a delete.
        body: Option<Value>,
    },
}

/// How a call the bridge passed on ended: as a call on zenoh ends.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "as", content = "with", rename_all = "kebab-case")]
pub enum Outcome {
    /// The service answered.
    Answered(Value),
    /// The service refused.
    Refused(WireError),
    /// No service took the call in time.
    Unavailable,
    /// The service didn't answer in time.
    Timeout,
    /// The service dropped the call without a reply.
    NoReply,
    /// The call wasn't made, and why: the session failed it, the key
    /// isn't one the bridge passes on, or the session it was asked on
    /// has gone.
    Failed(String),
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A frame is JSON a page's script could write by hand, with a word
    /// for its kind.
    #[test]
    fn frames_are_json_with_a_word_for_their_kind() {
        let call = FromPage::Call {
            id: 7,
            session: "ab".to_string(),
            key: "ctrlassist/rpc/daemon/info".to_string(),
            body: Value::Null,
            untimed: false,
            reissue: true,
        };
        let text = serde_json::to_string(&call).unwrap();
        assert_eq!(
            text,
            r#"{"ask":"call","id":7,"session":"ab","key":"ctrlassist/rpc/daemon/info","body":null,"untimed":false,"reissue":true}"#
        );
        assert_eq!(serde_json::from_str::<FromPage>(&text).unwrap(), call);

        let replied = FromBridge::Replied {
            id: 7,
            outcome: Outcome::Refused(WireError::bad_request("no")),
        };
        let text = serde_json::to_string(&replied).unwrap();
        assert_eq!(
            text,
            r#"{"say":"replied","id":7,"outcome":{"as":"refused","with":{"code":"bad-request","message":"no"}}}"#
        );
        assert_eq!(serde_json::from_str::<FromBridge>(&text).unwrap(), replied);
        let gone = serde_json::to_string(&FromBridge::Sample {
            id: 1,
            key: "ctrlassist/daemon".to_string(),
            body: None,
        });
        assert_eq!(
            gone.unwrap(),
            r#"{"say":"sample","id":1,"key":"ctrlassist/daemon","body":null}"#
        );
    }
}
