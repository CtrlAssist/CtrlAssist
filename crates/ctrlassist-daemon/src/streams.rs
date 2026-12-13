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

use std::collections::{BTreeMap, BTreeSet, VecDeque};
use std::mem::MaybeUninit;
use std::os::fd::{AsFd as _, BorrowedFd, OwnedFd};
use std::path::{Path, PathBuf};
use std::sync::Mutex;

use rustix::io::IoSliceMut;
use rustix::net::{RecvAncillaryBuffer, RecvAncillaryMessage, RecvFlags, recvmsg};
use tokio::io::{AsyncWriteExt as _, Interest};
use tokio::net::UnixListener;
use tokio::sync::mpsc::{UnboundedReceiver, UnboundedSender, unbounded_channel};
use tracing::{info, warn};

/// The nodes a stream handed over open, which are closed to this user:
/// the pads of a stream whose Moonshine keeps them to a group of its own.
static HANDED: Mutex<BTreeMap<PathBuf, OwnedFd>> = Mutex::new(BTreeMap::new());

fn hand(node: PathBuf, descriptor: OwnedFd) {
    HANDED
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
        .insert(node, descriptor);
}

fn unhand(node: &Path) {
    HANDED
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
        .remove(node);
}

/// A descriptor of its own on `node`, where a stream handed that node
/// over: what opening the node would give, were it this user's to open.
pub(crate) fn handed(node: &Path) -> Option<OwnedFd> {
    HANDED
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
        .get(node)
        .and_then(|descriptor| descriptor.try_clone().ok())
}

/// Reads what has come on a stream's connection: bytes, and the
/// descriptors passed beside them.
fn receive(socket: BorrowedFd<'_>) -> std::io::Result<(Vec<u8>, Vec<OwnedFd>)> {
    let mut bytes = [0_u8; 1024];
    let mut space = [MaybeUninit::uninit(); rustix::cmsg_space!(ScmRights(8))];
    let mut control = RecvAncillaryBuffer::new(&mut space);
    let got = recvmsg(
        socket,
        &mut [IoSliceMut::new(&mut bytes)],
        &mut control,
        RecvFlags::CMSG_CLOEXEC | RecvFlags::DONTWAIT,
    )?;
    let mut descriptors = Vec::new();
    for message in control.drain() {
        if let RecvAncillaryMessage::ScmRights(passed) = message {
            descriptors.extend(passed);
        }
    }
    Ok((bytes[..got.bytes].to_vec(), descriptors))
}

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
        // Bound beside its place and moved there once it listens: a stream
        // connects when it sees the socket appear, and one bound in place
        // appears before it listens, refusing whoever is that quick. The
        // move also takes the place of one left by a daemon that died.
        let beside = path.with_extension("sock.new");
        let _ = std::fs::remove_file(&beside);
        let bound = UnixListener::bind(&beside)
            .and_then(|listener| std::fs::rename(&beside, &path).map(|()| listener));
        let listener = match bound {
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
                // What was read and not yet a whole line, and the
                // descriptors that came beside lines not yet read: each
                // `node` line has the next one.
                let (mut pending, mut passed) = (Vec::new(), VecDeque::new());
                let mut mine = Vec::new();
                'reading: loop {
                    if read.readable().await.is_err() {
                        break;
                    }
                    let got = read
                        .as_ref()
                        .try_io(Interest::READABLE, || receive(read.as_ref().as_fd()));
                    let (bytes, descriptors) = match got {
                        Ok((bytes, _)) if bytes.is_empty() => break,
                        Ok(got) => got,
                        Err(error) if error.kind() == std::io::ErrorKind::WouldBlock => continue,
                        Err(_) => break,
                    };
                    pending.extend_from_slice(&bytes);
                    passed.extend(descriptors);
                    while let Some(end) = pending.iter().position(|&byte| byte == b'\n') {
                        let line: Vec<u8> = pending.drain(..=end).collect();
                        let line = String::from_utf8_lossy(&line).trim().to_string();
                        if let Some(node) = line
                            .strip_prefix("node ")
                            .and_then(|rest| rest.split_whitespace().nth(1))
                            && let Some(descriptor) = passed.pop_front()
                        {
                            mine.push(PathBuf::from(node));
                            hand(PathBuf::from(node), descriptor);
                        }
                        if said.send(Said::Line(id, line)).is_err() {
                            break 'reading;
                        }
                    }
                }
                // What this stream handed over is its own to take back.
                for node in mine {
                    unhand(&node);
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
    /// The virtual pads it has been told are for it, by their nodes.
    named: BTreeSet<String>,
    /// The pads it has asked about, by their index in the stream.
    pads: BTreeMap<String, Asked>,
}

/// The streams connected now.
#[derive(Default)]
pub(crate) struct Streams {
    streams: BTreeMap<u64, Stream>,
}

impl Streams {
    /// Takes what a stream said. Says back a pad a node of which the stream
    /// has just handed over, or asked about: one a setup may be waiting to
    /// open.
    pub(crate) fn said(&mut self, said: Said) -> Option<String> {
        match said {
            Said::Connected(id, say) => {
                self.streams.insert(
                    id,
                    Stream {
                        say,
                        tag: String::new(),
                        pads: BTreeMap::new(),
                        named: BTreeSet::new(),
                    },
                );
            }
            Said::Closed(id) => {
                if let Some(stream) = self.streams.remove(&id) {
                    info!(stream = stream.tag, "a Moonshine stream has gone");
                }
            }
            Said::Line(id, line) => {
                let stream = self.streams.get_mut(&id)?;
                let mut words = line.split_whitespace();
                match (words.next(), words.next(), words.next()) {
                    (Some("hello"), Some("1"), Some(tag)) => {
                        stream.tag = tag.to_string();
                        info!(stream = stream.tag, "a Moonshine stream connected");
                    }
                    (Some("pad"), Some(index), Some(address)) => {
                        let pad = format!("address:{}", address.to_ascii_lowercase());
                        info!(stream = stream.tag, index, pad, "a stream asks about a pad");
                        let waited = pad.clone();
                        stream.pads.insert(
                            index.to_string(),
                            Asked {
                                id: pad,
                                told: None,
                            },
                        );
                        return Some(waited);
                    }
                    (Some("node"), Some(index), Some(_node)) => {
                        return stream.pads.get(index).map(|asked| asked.id.clone());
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
        None
    }

    /// Tells each stream what it hasn't been told of its pads. `has` says
    /// whether a setup has a pad, or nothing while that can't be said.
    /// `made` says the nodes of the virtual pads of the setups that have
    /// any of the pads given: each is named to the stream, once, as a pad
    /// for it to take in.
    pub(crate) fn answer(
        &mut self,
        has: impl Fn(&str) -> Option<bool>,
        made: impl Fn(&[&str]) -> Vec<String>,
    ) {
        for stream in self.streams.values_mut() {
            let pads: Vec<&str> = stream
                .pads
                .values()
                .map(|asked| asked.id.as_str())
                .collect();
            // A node is named afresh each time a virtual pad is made on it:
            // the kernel gives a freed node to the next device.
            let now: BTreeSet<String> = made(&pads).into_iter().collect();
            for node in now.difference(&stream.named) {
                info!(stream = stream.tag, node, "a stream is named a virtual pad");
                let _ = stream.say.send(format!("output {node}\n"));
            }
            stream.named = now;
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
