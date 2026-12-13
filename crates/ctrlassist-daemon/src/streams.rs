//! A Moonshine stream asking which of its pads a setup has.
//!
//! Spike code, for the plan's second spike: see `docs/plans/moonshine.md`.
//!
//! Moonshine, changed to, connects to a socket beside the daemon's own as
//! it makes a stream's sandbox, and from then asks of each pad a client
//! connects whether to keep it out of the stream. The daemon answers
//! `claim` for a pad a setup uses, whose virtual pad the stream gets
//! instead, and `keep` for one no setup has, and says so again when that
//! changes. A stream whose daemon isn't there, or has gone, keeps its
//! pads, as Moonshine does unchanged.
//!
//! The socket is in the user's runtime directory, which only that user
//! reaches, and nothing but words passes over it: one line a message.
//!
//! | From | Line | Says |
//! |---|---|---|
//! | Moonshine | `hello 1 <tag>` | A stream, and the tag its devices carry. |
//! | Moonshine | `pad <index> <address>` | A client's pad has come, and is held back until answered. |
//! | Moonshine | `gone <index>` | That pad has gone. |
//! | daemon | `claim <index>` | A setup has the pad: keep it out of the stream. |
//! | daemon | `keep <index>` | No setup has it: the stream has it. |

use std::collections::BTreeMap;
use std::path::PathBuf;

use tokio::io::{AsyncBufReadExt as _, AsyncWriteExt as _, BufReader};
use tokio::net::UnixListener;
use tokio::sync::mpsc::{UnboundedReceiver, UnboundedSender, unbounded_channel};
use tracing::{info, warn};

/// What a stream's connection said, or that it came or went.
pub(crate) enum Said {
    /// A stream connected: what to send it lines by.
    Connected(u64, UnboundedSender<String>),
    /// A line from it.
    Line(u64, String),
    /// It has gone.
    Closed(u64),
}

/// Listens at `path` for streams, each connection read on a task of its
/// own: what they say comes back on the channel.
pub(crate) fn listen(path: PathBuf) -> UnboundedReceiver<Said> {
    let (said, heard) = unbounded_channel();
    tokio::spawn(async move {
        // One left by a daemon that died.
        let _ = std::fs::remove_file(&path);
        let listener = match UnixListener::bind(&path) {
            Ok(listener) => listener,
            Err(error) => {
                warn!(path = %path.display(), %error, "no socket for Moonshine's streams");
                return;
            }
        };
        let mut next = 0_u64;
        loop {
            let Ok((stream, _)) = listener.accept().await else {
                continue;
            };
            next += 1;
            let id = next;
            let (read, mut write) = stream.into_split();
            let (lines, mut to_send) = unbounded_channel::<String>();
            if said.send(Said::Connected(id, lines)).is_err() {
                return;
            }
            tokio::spawn(async move {
                while let Some(line) = to_send.recv().await {
                    if write.write_all(line.as_bytes()).await.is_err() {
                        break;
                    }
                }
            });
            let said = said.clone();
            tokio::spawn(async move {
                let mut lines = BufReader::new(read).lines();
                while let Ok(Some(line)) = lines.next_line().await {
                    if said.send(Said::Line(id, line)).is_err() {
                        return;
                    }
                }
                let _ = said.send(Said::Closed(id));
            });
        }
    });
    heard
}

/// A pad a stream asked about.
struct Asked {
    /// The pad as the book knows it.
    id: String,
    /// What the stream was last told: whether a setup has it.
    told: Option<bool>,
}

/// One stream's connection.
struct Stream {
    say: UnboundedSender<String>,
    tag: String,
    /// The pads it has asked about, by their index in the stream.
    pads: BTreeMap<String, Asked>,
}

/// The streams connected now.
#[derive(Default)]
pub(crate) struct Streams {
    streams: BTreeMap<u64, Stream>,
}

impl Streams {
    /// Takes what a stream said.
    pub(crate) fn said(&mut self, said: Said) {
        match said {
            Said::Connected(id, say) => {
                self.streams.insert(
                    id,
                    Stream {
                        say,
                        tag: String::new(),
                        pads: BTreeMap::new(),
                    },
                );
            }
            Said::Closed(id) => {
                if let Some(stream) = self.streams.remove(&id) {
                    info!(stream = stream.tag, "a Moonshine stream has gone");
                }
            }
            Said::Line(id, line) => {
                let Some(stream) = self.streams.get_mut(&id) else {
                    return;
                };
                let mut words = line.split_whitespace();
                match (words.next(), words.next(), words.next()) {
                    (Some("hello"), Some("1"), Some(tag)) => {
                        stream.tag = tag.to_string();
                        info!(stream = stream.tag, "a Moonshine stream connected");
                    }
                    (Some("pad"), Some(index), Some(address)) => {
                        let pad = format!("address:{}", address.to_ascii_lowercase());
                        info!(stream = stream.tag, index, pad, "a stream asks about a pad");
                        stream.pads.insert(
                            index.to_string(),
                            Asked {
                                id: pad,
                                told: None,
                            },
                        );
                    }
                    (Some("gone"), Some(index), None) => {
                        stream.pads.remove(index);
                    }
                    _ => warn!(
                        stream = stream.tag,
                        line, "a stream said what isn't understood"
                    ),
                }
            }
        }
    }

    /// Tells each stream what it hasn't been told of its pads. `has` says
    /// whether a setup has a pad, or nothing while that can't be said.
    pub(crate) fn answer(&mut self, has: impl Fn(&str) -> Option<bool>) {
        for stream in self.streams.values_mut() {
            for (index, asked) in &mut stream.pads {
                let Some(taken) = has(&asked.id) else {
                    continue;
                };
                if asked.told == Some(taken) {
                    continue;
                }
                let word = if taken { "claim" } else { "keep" };
                info!(
                    stream = stream.tag,
                    index,
                    pad = asked.id,
                    word,
                    "a stream is told of a pad"
                );
                // A stream that has gone is taken out when its reader says so.
                let _ = stream.say.send(format!("{word} {index}\n"));
                asked.told = Some(taken);
            }
        }
    }
}
