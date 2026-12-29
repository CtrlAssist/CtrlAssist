//! What a game-streaming host and the daemon say to each other about a
//! stream's pads: the host asks of each pad a client connects whether a
//! setup has it, and hands the daemon the pad's nodes; the daemon
//! answers, and names the virtual pads it makes for the stream.
//!
//! The daemon is a [Varlink](https://varlink.org) service at a socket in
//! the user's runtime directory, which only that user reaches, with the
//! interface [`INTERFACE`]:
//!
//! ```varlink
//! interface io.github.ctrlassist.Remapper
//!
//! # A stream, and the tag the phys of each of its devices starts with. It
//! # lasts as long as the connection it was begun on, which the three
//! # calls below are made on. sound, where the host has one, is the
//! # socket of the PipeWire its session's applications play to.
//! method Begin(tag: string, sound: ?string) -> ()
//! # A client's pad has come, with the address its input device reports.
//! # The host keeps it from the stream's applications until Watch says
//! # whose it is.
//! method Pad(index: int, address: string) -> ()
//! # A node of that pad, at a path on the host, open: the fd'th
//! # descriptor passed beside the call is on it.
//! method Node(index: int, path: string, fd: int) -> ()
//! # That pad has gone.
//! method Gone(index: int) -> ()
//! # What changes for the stream with that tag, a reply for each change:
//! # a pad, by its index in the stream, that a setup has or has no more,
//! # or a node of a virtual pad made for the stream, every node of which
//! # its applications are to have.
//! # [Supports 'more' flag]
//! method Watch(tag: string) -> (pad: ?(index: int, claimed: bool), output: ?string)
//!
//! # No stream was begun on the connection, or none has the tag.
//! error NoSession ()
//! ```
//!
//! A connection whose replies stream takes no further call, so a host
//! makes two: one it calls `Begin`, `Pad`, `Node` and `Gone` on, the last
//! three one way, and one for `Watch`. Descriptors are passed as
//! systemd's services pass them, as ancillary data with the first byte
//! of their call. The types here are what the daemon makes of the calls
//! and of what it has to say.

use std::path::PathBuf;

/// The interface's name.
pub const INTERFACE: &str = "io.github.ctrlassist.Remapper";

/// The socket's name in the daemon's runtime directory.
pub const SOCKET: &str = "moonshine.sock";

/// What a host says of a stream it has begun.
#[derive(Clone, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum FromHost {
    /// A client's pad has come, the stream's `index`th, with the address
    /// its input device reports. The host keeps it from the stream's
    /// applications until it is answered with [`ToHost::Claim`] or
    /// [`ToHost::Keep`], or the stream ends.
    Pad { index: u8, address: String },
    /// A node of that pad, at `path` on the host, open: the descriptor
    /// passed beside the call is on it.
    Node { index: u8, path: PathBuf },
    /// That pad has gone.
    Gone { index: u8 },
}

/// What the daemon says, each a reply of `Watch`.
#[derive(Clone, Debug, PartialEq, Eq)]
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
}
