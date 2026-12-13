//! What a game-streaming host and the daemon say to each other about a
//! stream's pads: the host asks of each pad a client connects whether a
//! setup has it, and hands the daemon the pad's nodes; the daemon
//! answers, and names the virtual pads it makes for the stream.
//!
//! The host connects to a socket in the user's runtime directory, which
//! only that user reaches. Each message is one JSON object on a line of
//! its own, with a `type` that says which it is. A [`FromHost::Node`]
//! has one open descriptor passed beside its line, as ancillary data. A
//! reader skips a message whose `type` it doesn't know, and a field it
//! doesn't know, so that either side can say more in a later release;
//! what a message means doesn't change within a [`VERSION`].

use std::path::PathBuf;

use serde::{Deserialize, Serialize};

/// The protocol's version, which a host says in its [`FromHost::Hello`].
/// It changes when a message's meaning does, not when one is added.
pub const VERSION: u32 = 1;

/// The socket's name in the daemon's runtime directory.
pub const SOCKET: &str = "moonshine.sock";

/// What a host says.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
#[serde(tag = "type", rename_all = "snake_case")]
#[non_exhaustive]
pub enum FromHost {
    /// First on a connection: the version the host speaks, and the tag
    /// the `phys` of each of the stream's devices starts with.
    Hello { version: u32, tag: String },
    /// A client's pad has come, the stream's `index`th, with the address
    /// its input device reports. The host keeps it from the stream's
    /// applications until it is answered with [`ToHost::Claim`] or
    /// [`ToHost::Keep`], or the connection ends.
    Pad { index: u8, address: String },
    /// A node of that pad, at `path` on the host, open: the descriptor
    /// passed beside this line is on it.
    Node { index: u8, path: PathBuf },
    /// That pad has gone.
    Gone { index: u8 },
}

/// What the daemon says.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
#[serde(tag = "type", rename_all = "snake_case")]
#[non_exhaustive]
pub enum ToHost {
    /// A setup has the pad: keep it from the stream's applications.
    Claim { index: u8 },
    /// No setup has the pad: it is the stream's. Said too of a pad that
    /// was claimed, once the setup that had it lets it go.
    Keep { index: u8 },
    /// A virtual pad made for the stream, by a node of it on the host:
    /// the stream's applications are to have every node of that device.
    Output { path: PathBuf },
    /// The host's [`FromHost::Hello`] said a version the daemon doesn't
    /// speak; `version` is the one it does. The daemon then ends the
    /// connection, and the stream keeps its pads.
    Unsupported { version: u32 },
}

/// A line read as a message: nothing for one whose `type` isn't known,
/// which a reader skips.
///
/// # Errors
///
/// Fails for a line that isn't a JSON object with a `type`, or whose
/// fields aren't those of its `type`.
pub fn read<'a, T: Deserialize<'a>>(line: &'a str) -> Result<Option<T>, serde_json::Error> {
    #[derive(Deserialize)]
    struct Typed<'a> {
        #[serde(rename = "type")]
        kind: &'a str,
    }
    match serde_json::from_str::<T>(line) {
        Ok(message) => Ok(Some(message)),
        Err(error) => {
            // Well formed, with a `type` this release doesn't know.
            let known = |kind: &str| KNOWN.contains(&kind);
            match serde_json::from_str::<Typed<'_>>(line) {
                Ok(typed) if !known(typed.kind) => Ok(None),
                _ => Err(error),
            }
        }
    }
}

/// Every `type` this release knows, from either side.
const KNOWN: [&str; 8] = [
    "hello",
    "pad",
    "node",
    "gone",
    "claim",
    "keep",
    "output",
    "unsupported",
];

/// A message as the line it is sent as, its newline with it.
#[must_use]
pub fn line<T: Serialize>(message: &T) -> String {
    let mut line = serde_json::to_string(message).unwrap_or_default();
    line.push('\n');
    line
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_message_is_one_object_on_a_line_with_its_type() {
        let said = [
            (
                line(&FromHost::Hello {
                    version: VERSION,
                    tag: "moonshine/1000/moonshine/".to_string(),
                }),
                r#"{"type":"hello","version":1,"tag":"moonshine/1000/moonshine/"}"#,
            ),
            (
                line(&FromHost::Pad {
                    index: 0,
                    address: "00:11:03:e8:00:00".to_string(),
                }),
                r#"{"type":"pad","index":0,"address":"00:11:03:e8:00:00"}"#,
            ),
            (
                line(&FromHost::Node {
                    index: 1,
                    path: PathBuf::from("/dev/input/event7"),
                }),
                r#"{"type":"node","index":1,"path":"/dev/input/event7"}"#,
            ),
            (
                line(&FromHost::Gone { index: 1 }),
                r#"{"type":"gone","index":1}"#,
            ),
            (
                line(&ToHost::Claim { index: 0 }),
                r#"{"type":"claim","index":0}"#,
            ),
            (
                line(&ToHost::Keep { index: 0 }),
                r#"{"type":"keep","index":0}"#,
            ),
            (
                line(&ToHost::Output {
                    path: PathBuf::from("/dev/input/event9"),
                }),
                r#"{"type":"output","path":"/dev/input/event9"}"#,
            ),
            (
                line(&ToHost::Unsupported { version: VERSION }),
                r#"{"type":"unsupported","version":1}"#,
            ),
        ];
        for (line, wanted) in said {
            assert_eq!(line, format!("{wanted}\n"));
        }
    }

    #[test]
    fn a_reader_skips_what_a_later_release_says_and_refuses_what_is_wrong() {
        let pad = r#"{"type":"pad","index":2,"address":"00:11:03:e8:02:00","battery":80}"#;
        assert_eq!(
            read::<FromHost>(pad).unwrap(),
            Some(FromHost::Pad {
                index: 2,
                address: "00:11:03:e8:02:00".to_string()
            }),
            "a field not known is skipped"
        );
        assert_eq!(
            read::<FromHost>(r#"{"type":"battery","index":2,"percent":80}"#).unwrap(),
            None,
            "a type not known is skipped"
        );
        // A known type without its fields, the other side's message, and
        // what is no message at all.
        for wrong in [
            r#"{"type":"pad","index":2}"#,
            r#"{"type":"pad","index":300,"address":"x"}"#,
            r#"{"type":"claim","index":0}"#,
            r#"{"index":0}"#,
            "pad 0 00:11:03:e8:00:00",
            "",
        ] {
            assert!(read::<FromHost>(wrong).is_err(), "{wrong}");
        }
        assert_eq!(
            read::<ToHost>(r#"{"type":"claim","index":0}"#).unwrap(),
            Some(ToHost::Claim { index: 0 })
        );
    }
}
