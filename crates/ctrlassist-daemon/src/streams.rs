//! A game-streaming host's streams, asking which of their pads a setup
//! has.
//!
//! Moonshine, with the changes offered to it, connects to a socket beside
//! the daemon's own as it makes a stream's sandbox, and from then asks of
//! each pad a client connects whether to keep it out of the stream. The
//! daemon answers that a setup has the pad, whose virtual pad the stream
//! gets instead, or that none does, and says so again when that changes.
//! A stream whose daemon isn't there, or has gone, keeps its pads, as
//! Moonshine does unchanged. What passes over the socket is
//! [`ctrlassist_protocol::stream`]'s.
//!
//! Each connection is read on a task of its own and written on another,
//! so nothing a host does or fails to do is waited for by the reactor,
//! which takes what was said from a queue.

use std::collections::{BTreeMap, BTreeSet, VecDeque};
use std::mem::MaybeUninit;
use std::os::fd::{AsFd as _, BorrowedFd, OwnedFd};
use std::path::{Path, PathBuf};
use std::sync::Mutex;

use ctrlassist_protocol::stream::{self, FromHost, ToHost};
use rustix::io::IoSliceMut;
use rustix::net::{RecvAncillaryBuffer, RecvAncillaryMessage, RecvFlags, recvmsg};
use tokio::io::{AsyncWriteExt as _, Interest};
use tokio::net::UnixListener;
use tokio::sync::mpsc::{UnboundedReceiver, UnboundedSender, unbounded_channel};
use tracing::{debug, info, warn};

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
    /// A stream connected: what to send it messages by.
    Connected(u64, UnboundedSender<ToHost>),
    /// A message from it.
    Message(u64, FromHost),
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
            let (messages, mut to_send) = unbounded_channel::<ToHost>();
            if said.send(Said::Connected(id, messages)).is_err() {
                return;
            }
            tokio::spawn(async move {
                while let Some(message) = to_send.recv().await {
                    if write
                        .write_all(stream::line(&message).as_bytes())
                        .await
                        .is_err()
                    {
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
                        let line = String::from_utf8_lossy(&line);
                        let message = match stream::read::<FromHost>(line.trim()) {
                            Ok(Some(message)) => message,
                            // What a later release of the protocol says.
                            Ok(None) => {
                                debug!(stream = id, %line, "a stream said what this release doesn't know");
                                continue;
                            }
                            Err(error) => {
                                warn!(stream = id, %error, "a stream said what isn't understood");
                                continue;
                            }
                        };
                        // Each node's line has the next descriptor passed.
                        if let FromHost::Node { path, .. } = &message
                            && let Some(descriptor) = passed.pop_front()
                        {
                            mine.push(path.clone());
                            hand(path.clone(), descriptor);
                        }
                        if said.send(Said::Message(id, message)).is_err() {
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
    say: UnboundedSender<ToHost>,
    /// The tag its devices carry, once it has said so: nothing is taken
    /// from a stream before that.
    tag: Option<String>,
    /// The virtual pads it has been told are for it, by their nodes.
    named: BTreeSet<PathBuf>,
    /// The pads it has asked about, by their index in the stream.
    pads: BTreeMap<u8, Asked>,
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
                        tag: None,
                        pads: BTreeMap::new(),
                        named: BTreeSet::new(),
                    },
                );
            }
            Said::Closed(id) => {
                if let Some(Stream { tag: Some(tag), .. }) = self.streams.remove(&id) {
                    info!(stream = tag, "a Moonshine stream has gone");
                }
            }
            Said::Message(id, FromHost::Hello { version, tag }) => {
                if version == stream::VERSION {
                    info!(stream = tag, "a Moonshine stream connected");
                    self.streams.get_mut(&id)?.tag = Some(tag);
                } else {
                    warn!(
                        stream = tag,
                        version, "a stream speaks a version this release doesn't"
                    );
                    // Told, and then nothing more is said to it or taken
                    // from it: dropped, its writer ends.
                    let stream = self.streams.remove(&id)?;
                    let _ = stream.say.send(ToHost::Unsupported {
                        version: stream::VERSION,
                    });
                }
            }
            Said::Message(id, message) => {
                let stream = self.streams.get_mut(&id)?;
                let Some(tag) = stream.tag.as_deref() else {
                    warn!(stream = id, "a stream said something before its hello");
                    return None;
                };
                match message {
                    FromHost::Pad { index, address } => {
                        let pad = format!("address:{}", address.to_ascii_lowercase());
                        info!(stream = tag, index, pad, "a stream asks about a pad");
                        let waited = pad.clone();
                        stream.pads.insert(
                            index,
                            Asked {
                                id: pad,
                                told: None,
                            },
                        );
                        return Some(waited);
                    }
                    FromHost::Node { index, .. } => {
                        return stream.pads.get(&index).map(|asked| asked.id.clone());
                    }
                    FromHost::Gone { index } => {
                        stream.pads.remove(&index);
                    }
                    // A hello is taken above, and what a later release
                    // adds to the protocol is nothing to this one.
                    _ => {}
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
            let Some(tag) = stream.tag.as_deref() else {
                continue;
            };
            let pads: Vec<&str> = stream
                .pads
                .values()
                .map(|asked| asked.id.as_str())
                .collect();
            // A node is named afresh each time a virtual pad is made on it:
            // the kernel gives a freed node to the next device.
            let now: BTreeSet<PathBuf> = made(&pads).into_iter().map(PathBuf::from).collect();
            for node in now.difference(&stream.named) {
                info!(stream = tag, node = %node.display(), "a stream is named a virtual pad");
                let _ = stream.say.send(ToHost::Output { path: node.clone() });
            }
            stream.named = now;
            for (&index, asked) in &mut stream.pads {
                let Some(taken) = has(&asked.id) else {
                    continue;
                };
                if asked.told == Some(taken) {
                    continue;
                }
                info!(
                    stream = tag,
                    index,
                    pad = asked.id,
                    claimed = taken,
                    "a stream is told of a pad"
                );
                // A stream that has gone is taken out when its reader says so.
                let _ = stream.say.send(if taken {
                    ToHost::Claim { index }
                } else {
                    ToHost::Keep { index }
                });
                asked.told = Some(taken);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use std::io::{BufRead as _, BufReader, Write as _};
    use std::os::unix::net::UnixStream;

    use rustix::net::{SendAncillaryBuffer, SendAncillaryMessage, SendFlags, sendmsg};

    use super::*;

    const PAD: &str = "address:00:11:03:e8:00:00";

    fn hello(version: u32) -> FromHost {
        FromHost::Hello {
            version,
            tag: "moonshine/1000/moonshine/".to_string(),
        }
    }

    fn asks(index: u8) -> FromHost {
        FromHost::Pad {
            index,
            address: "00:11:03:E8:00:00".to_string(),
        }
    }

    /// A stream connected to `streams` as `id`, and what it is sent.
    fn connected(streams: &mut Streams, id: u64) -> UnboundedReceiver<ToHost> {
        let (say, sent) = unbounded_channel();
        assert_eq!(streams.said(Said::Connected(id, say)), None);
        sent
    }

    fn sent(from: &mut UnboundedReceiver<ToHost>) -> Vec<ToHost> {
        std::iter::from_fn(|| from.try_recv().ok()).collect()
    }

    #[test]
    fn a_pad_asked_about_is_answered_once_and_again_when_that_changes() {
        let mut streams = Streams::default();
        let mut to_host = connected(&mut streams, 1);
        assert_eq!(streams.said(Said::Message(1, hello(stream::VERSION))), None);
        // The pad it asks about is one a setup may be waiting for, by the
        // name the book has it under.
        let waited = streams.said(Said::Message(1, asks(0)));
        assert_eq!(waited.as_deref(), Some(PAD));

        // Nothing while the book can't say, then the answer, once.
        streams.answer(|_| None, |_| Vec::new());
        assert_eq!(sent(&mut to_host), []);
        streams.answer(|pad| (pad == PAD).then_some(false), |_| Vec::new());
        streams.answer(|pad| (pad == PAD).then_some(false), |_| Vec::new());
        assert_eq!(sent(&mut to_host), [ToHost::Keep { index: 0 }]);

        // A setup takes it and makes a virtual pad, named once; and lets
        // it go, the virtual pad's node then free to be named again.
        let made = |pads: &[&str]| {
            assert_eq!(pads, [PAD]);
            vec!["/dev/input/event9".to_string()]
        };
        streams.answer(|_| Some(true), made);
        streams.answer(|_| Some(true), made);
        assert_eq!(
            sent(&mut to_host),
            [
                ToHost::Output {
                    path: PathBuf::from("/dev/input/event9")
                },
                ToHost::Claim { index: 0 }
            ]
        );
        streams.answer(|_| Some(false), |_| Vec::new());
        assert_eq!(sent(&mut to_host), [ToHost::Keep { index: 0 }]);
        streams.answer(|_| Some(true), made);
        assert_eq!(sent(&mut to_host).len(), 2);

        // A node of it handed over prompts the same pad; gone, it is
        // answered for no more.
        let node = FromHost::Node {
            index: 0,
            path: PathBuf::from("/dev/input/event5"),
        };
        assert_eq!(streams.said(Said::Message(1, node)).as_deref(), Some(PAD));
        assert_eq!(
            streams.said(Said::Message(1, FromHost::Gone { index: 0 })),
            None
        );
        streams.answer(|_| Some(false), |_| Vec::new());
        assert_eq!(sent(&mut to_host), []);
    }

    #[test]
    fn a_stream_is_taken_from_only_after_a_hello_of_this_version() {
        let mut streams = Streams::default();
        // Before its hello, nothing it asks is kept.
        let mut early = connected(&mut streams, 1);
        assert_eq!(streams.said(Said::Message(1, asks(0))), None);
        streams.answer(|_| Some(false), |_| Vec::new());
        assert_eq!(sent(&mut early), []);

        // Another version is told which is spoken, and is then no stream.
        let mut newer = connected(&mut streams, 2);
        assert_eq!(
            streams.said(Said::Message(2, hello(stream::VERSION + 1))),
            None
        );
        assert_eq!(
            sent(&mut newer),
            [ToHost::Unsupported {
                version: stream::VERSION
            }]
        );
        assert_eq!(streams.said(Said::Message(2, asks(0))), None);
        streams.answer(|_| Some(false), |_| Vec::new());
        assert_eq!(sent(&mut newer), []);
        assert!(newer.is_closed(), "nothing more is said to it");
    }

    /// Over a socket, as a host speaks: lines in, a descriptor beside a
    /// node's, and lines back; what isn't understood is passed over.
    #[tokio::test(flavor = "multi_thread")]
    async fn a_host_s_lines_are_heard_with_the_descriptors_beside_them() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join(stream::SOCKET);
        let mut heard = listen(path.clone());
        // Listening by the time it is at its place.
        while !path.exists() {
            tokio::task::yield_now().await;
        }
        let mut host = UnixStream::connect(&path).unwrap();
        let Some(Said::Connected(id, say)) = heard.recv().await else {
            panic!("no connection heard");
        };

        // A descriptor on a file of the test's own stands for a node's.
        let node = dir.path().join("event5");
        std::fs::write(&node, b"").unwrap();
        let open = std::fs::File::open(&node).unwrap();
        host.write_all(stream::line(&hello(stream::VERSION)).as_bytes())
            .unwrap();
        host.write_all(b"pad 0 00:11:03:e8:00:00\n").unwrap();
        host.write_all(b"{\"type\":\"battery\",\"index\":0}\n")
            .unwrap();
        let line = stream::line(&FromHost::Node {
            index: 0,
            path: node.clone(),
        });
        let mut space = [MaybeUninit::uninit(); rustix::cmsg_space!(ScmRights(1))];
        let mut control = SendAncillaryBuffer::new(&mut space);
        let descriptors = [open.as_fd()];
        assert!(control.push(SendAncillaryMessage::ScmRights(&descriptors)));
        sendmsg(
            &host,
            &[std::io::IoSlice::new(line.as_bytes())],
            &mut control,
            SendFlags::empty(),
        )
        .unwrap();

        let mut messages = Vec::new();
        while messages.len() < 2 {
            match heard.recv().await {
                Some(Said::Message(from, message)) if from == id => messages.push(message),
                _ => panic!("the connection ended"),
            }
        }
        assert_eq!(
            messages,
            [
                hello(stream::VERSION),
                FromHost::Node {
                    index: 0,
                    path: node.clone()
                }
            ]
        );
        assert!(handed(&node).is_some(), "the node's descriptor is kept");

        say.send(ToHost::Claim { index: 0 }).unwrap();
        let mut back = String::new();
        BufReader::new(host.try_clone().unwrap())
            .read_line(&mut back)
            .unwrap();
        assert_eq!(back, "{\"type\":\"claim\",\"index\":0}\n");

        // Gone, what it handed over is kept no longer.
        drop(host);
        assert!(matches!(heard.recv().await, Some(Said::Closed(from)) if from == id));
        assert!(handed(&node).is_none());
    }
}
