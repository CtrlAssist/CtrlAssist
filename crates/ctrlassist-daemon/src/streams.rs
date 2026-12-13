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
use std::path::PathBuf;

use ctrlassist_protocol::stream::{self, FromHost, ToHost};

use crate::book::Handed;
use rustix::io::IoSliceMut;
use rustix::net::{RecvAncillaryBuffer, RecvAncillaryMessage, RecvFlags, recvmsg};
use tokio::io::{AsyncWriteExt as _, Interest};
use tokio::net::UnixListener;
use tokio::sync::mpsc::{UnboundedReceiver, UnboundedSender, unbounded_channel};
use tracing::{debug, info, warn};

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

/// Which line each descriptor passed on a connection is beside.
///
/// A descriptor comes with the bytes of the one write it was passed
/// beside, and a read ends with those bytes: it may begin with bytes
/// written before, which carried none, and never goes on into what was
/// written after. So what a read brings is beside the last byte it read,
/// and is the line's that has that byte, which may end in a later read.
#[derive(Debug)]
struct Beside<T> {
    /// Each not yet a line's, with how many bytes came before the byte
    /// it is beside.
    passed: VecDeque<(u64, T)>,
    /// How many bytes were read, and how many of them are lines taken.
    read_to: u64,
    taken_to: u64,
}

impl<T> Default for Beside<T> {
    fn default() -> Self {
        Self {
            passed: VecDeque::new(),
            read_to: 0,
            taken_to: 0,
        }
    }
}

impl<T> Beside<T> {
    /// Takes one read: its bytes, by their count, and what came with it.
    fn read(&mut self, bytes: usize, descriptors: Vec<T>) {
        self.read_to += bytes as u64;
        let last = self.read_to.saturating_sub(1);
        self.passed
            .extend(descriptors.into_iter().map(|passed| (last, passed)));
    }

    /// Takes the next line, by its length with its newline: what was
    /// passed beside a byte of it.
    fn line(&mut self, length: usize) -> Vec<T> {
        self.taken_to += length as u64;
        let mut beside = Vec::new();
        while self
            .passed
            .front()
            .is_some_and(|(at, _)| *at < self.taken_to)
        {
            beside.extend(self.passed.pop_front().map(|(_, passed)| passed));
        }
        beside
    }
}

/// What a stream's connection said, or that it came or went.
pub(crate) enum Said {
    /// A stream connected: what to send it messages by.
    Connected(u64, UnboundedSender<ToHost>),
    /// A message from it, with the descriptor passed beside it if one
    /// was: a node's has its node open.
    Message(u64, FromHost, Option<OwnedFd>),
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
            let stream = match listener.accept().await {
                Ok((stream, _)) => stream,
                // An error that stays, as with no descriptor left to
                // take a connection on, would be met again at once and
                // for good: nothing more is listened for, and a stream
                // that finds nobody answering keeps its pads.
                Err(error) => {
                    warn!(%error, "streams can't be listened for any more");
                    return;
                }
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
                // What was read and not yet a whole line, and which line
                // each descriptor passed is beside.
                let (mut pending, mut passed) = (Vec::new(), Beside::default());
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
                    passed.read(bytes.len(), descriptors);
                    pending.extend_from_slice(&bytes);
                    while let Some(end) = pending.iter().position(|&byte| byte == b'\n') {
                        let line: Vec<u8> = pending.drain(..=end).collect();
                        // What came beside this line: a node's has its node
                        // open, and any other is dropped with its line, so
                        // that a line not understood costs no later line
                        // its descriptor.
                        let beside = passed.line(line.len());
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
                        let beside = matches!(message, FromHost::Node { .. })
                            .then(|| beside.into_iter().next())
                            .flatten();
                        if said.send(Said::Message(id, message, beside)).is_err() {
                            break 'reading;
                        }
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
    /// Whether what it is has been looked for, the book not knowing it.
    looked: bool,
    /// Whether it is no pad the book will ever have: the stream's.
    aside: bool,
}

/// What a look at a pad a stream asked about found it to be.
#[derive(Debug, PartialEq, Eq)]
pub(crate) enum Verdict {
    /// A pad the book has, or will: by this name.
    Known(String),
    /// None the book will have: one the daemon sets aside, or takes for
    /// no pad. No setup can have it.
    Aside,
}

/// A pad a stream asked about that the book doesn't know, to look at:
/// the stream, the pad's index in it, and the nodes handed over for it.
pub(crate) type Stranger = (u64, u8, Vec<PathBuf>);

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
    /// The nodes it has handed over open, by the index of their pad.
    nodes: BTreeMap<u8, Vec<PathBuf>>,
}

/// The streams connected now.
#[derive(Default)]
pub(crate) struct Streams {
    streams: BTreeMap<u64, Stream>,
}

impl Streams {
    /// Takes what a stream said: a node it hands over open is kept in
    /// `handed` until its pad has gone or the stream has. Says back a pad
    /// a node of which the stream has just handed over, or asked about:
    /// one a setup may be waiting to open.
    pub(crate) fn said(&mut self, said: Said, handed: &Handed) -> Option<String> {
        match said {
            Said::Connected(id, say) => {
                self.streams.insert(
                    id,
                    Stream {
                        say,
                        tag: None,
                        pads: BTreeMap::new(),
                        named: BTreeSet::new(),
                        nodes: BTreeMap::new(),
                    },
                );
            }
            Said::Closed(id) => {
                let stream = self.streams.remove(&id)?;
                // What it handed over is its own to take back.
                for nodes in stream.nodes.values() {
                    handed.let_go(id, nodes);
                }
                if let Some(tag) = stream.tag {
                    info!(stream = tag, "a Moonshine stream has gone");
                }
            }
            Said::Message(id, FromHost::Hello { version, tag }, _) => {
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
                    for nodes in stream.nodes.values() {
                        handed.let_go(id, nodes);
                    }
                    let _ = stream.say.send(ToHost::Unsupported {
                        version: stream::VERSION,
                    });
                }
            }
            Said::Message(id, message, beside) => {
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
                                looked: false,
                                aside: false,
                            },
                        );
                        return Some(waited);
                    }
                    FromHost::Node { index, path } => {
                        let Some(descriptor) = beside else {
                            warn!(
                                stream = tag,
                                index, "a stream named a node and passed nothing open on it"
                            );
                            return None;
                        };
                        handed.hand(id, path.clone(), descriptor);
                        stream.nodes.entry(index).or_default().push(path);
                        return stream.pads.get(&index).map(|asked| asked.id.clone());
                    }
                    FromHost::Gone { index } => {
                        stream.pads.remove(&index);
                        if let Some(nodes) = stream.nodes.remove(&index) {
                            handed.let_go(id, &nodes);
                        }
                    }
                    // A hello is taken above, and what a later release
                    // adds to the protocol is nothing to this one.
                    _ => {}
                }
            }
        }
        None
    }

    /// The pads asked about that the book doesn't know, as `knows` says,
    /// and that have nodes handed over to tell what they are by: each
    /// once, to be looked at off the reactor. A stream's pad is handed
    /// over only once udev has finished with it, so one the book will
    /// hear of can be found by then.
    pub(crate) fn strangers(&mut self, knows: impl Fn(&str) -> bool) -> Vec<Stranger> {
        let mut strangers = Vec::new();
        for (&id, stream) in &mut self.streams {
            for (&index, asked) in &mut stream.pads {
                let nodes = stream.nodes.get(&index).filter(|nodes| !nodes.is_empty());
                if let Some(nodes) = nodes
                    && !asked.looked
                    && !knows(&asked.id)
                {
                    asked.looked = true;
                    strangers.push((id, index, nodes.clone()));
                }
            }
        }
        strangers
    }

    /// Takes what a look at the `index`th pad of the stream `id` found: the
    /// name the book has it by, which the address it was asked about by
    /// may not be, or that it is none the book will have. Nothing, for a
    /// pad or a stream gone meanwhile.
    pub(crate) fn looked(&mut self, id: u64, index: u8, verdict: Verdict) {
        let Some(asked) = self
            .streams
            .get_mut(&id)
            .and_then(|stream| stream.pads.get_mut(&index))
        else {
            return;
        };
        match verdict {
            Verdict::Known(pad) => asked.id = pad,
            Verdict::Aside => {
                info!(
                    stream = id,
                    index,
                    pad = asked.id,
                    "a stream's pad is none the daemon takes: the stream keeps it"
                );
                asked.aside = true;
            }
        }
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
                // One the book will never have is the stream's.
                let known = if asked.aside {
                    Some(false)
                } else {
                    has(&asked.id)
                };
                let Some(taken) = known else {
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

    fn hello(version: u32) -> Said {
        said(FromHost::Hello {
            version,
            tag: "moonshine/1000/moonshine/".to_string(),
        })
    }

    fn asks(index: u8) -> Said {
        said(FromHost::Pad {
            index,
            address: "00:11:03:E8:00:00".to_string(),
        })
    }

    /// What the stream numbered 1 said, with nothing passed beside it.
    fn said(message: FromHost) -> Said {
        Said::Message(1, message, None)
    }

    /// A node of the stream numbered 1's pad `index` handed over: a file
    /// of the test's own stands for the node.
    fn hands(index: u8, node: &std::path::Path) -> Said {
        std::fs::write(node, b"").unwrap();
        let open = OwnedFd::from(std::fs::File::open(node).unwrap());
        let message = FromHost::Node {
            index,
            path: node.to_path_buf(),
        };
        Said::Message(1, message, Some(open))
    }

    /// A stream connected to `streams` as `id`, and what it is sent.
    fn connected(streams: &mut Streams, id: u64) -> UnboundedReceiver<ToHost> {
        let (say, sent) = unbounded_channel();
        assert_eq!(
            streams.said(Said::Connected(id, say), &Handed::default()),
            None
        );
        sent
    }

    fn sent(from: &mut UnboundedReceiver<ToHost>) -> Vec<ToHost> {
        std::iter::from_fn(|| from.try_recv().ok()).collect()
    }

    #[test]
    fn a_pad_asked_about_is_answered_once_and_again_when_that_changes() {
        let handed = Handed::default();
        let mut streams = Streams::default();
        let mut to_host = connected(&mut streams, 1);
        assert_eq!(streams.said(hello(stream::VERSION), &handed), None);
        // The pad it asks about is one a setup may be waiting for, by the
        // name the book has it under.
        assert_eq!(streams.said(asks(0), &handed).as_deref(), Some(PAD));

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

        // Gone, it is answered for no more.
        assert_eq!(
            streams.said(said(FromHost::Gone { index: 0 }), &handed),
            None
        );
        streams.answer(|_| Some(false), |_| Vec::new());
        assert_eq!(sent(&mut to_host), []);
    }

    #[test]
    fn a_node_handed_over_is_kept_until_its_pad_or_its_stream_has_gone() {
        let dir = tempfile::tempdir().unwrap();
        let (first, second, other) = (
            dir.path().join("event5"),
            dir.path().join("hidraw2"),
            dir.path().join("event6"),
        );
        let handed = Handed::default();
        let mut streams = Streams::default();
        let _to_host = connected(&mut streams, 1);
        streams.said(hello(stream::VERSION), &handed);

        // Handed before the pad is asked about, as a host does, it
        // prompts nothing yet; after, it prompts the pad.
        assert_eq!(streams.said(hands(0, &first), &handed), None);
        assert!(handed.has(&first) && handed.open(&first).is_some());
        streams.said(asks(0), &handed);
        assert_eq!(
            streams.said(hands(0, &second), &handed).as_deref(),
            Some(PAD)
        );
        streams.said(hands(1, &other), &handed);

        // A node named with nothing passed beside it is no node handed.
        let bare = FromHost::Node {
            index: 1,
            path: dir.path().join("event7"),
        };
        assert_eq!(streams.said(said(bare), &handed), None);
        assert!(!handed.has(&dir.path().join("event7")));

        // A pad gone takes its own nodes, and the stream gone the rest.
        streams.said(said(FromHost::Gone { index: 0 }), &handed);
        assert!(!handed.has(&first) && !handed.has(&second) && handed.has(&other));
        streams.said(Said::Closed(1), &handed);
        assert!(!handed.has(&other));
    }

    #[test]
    fn a_pad_the_book_does_not_know_is_looked_at_once_and_kept_if_it_never_will() {
        let dir = tempfile::tempdir().unwrap();
        let handed = Handed::default();
        let mut streams = Streams::default();
        let mut to_host = connected(&mut streams, 1);
        streams.said(hello(stream::VERSION), &handed);
        streams.said(asks(0), &handed);
        // With nothing handed over there is nothing to tell it by.
        assert_eq!(streams.strangers(|_| false), []);
        let node = dir.path().join("event5");
        streams.said(hands(0, &node), &handed);
        // One the book knows is no stranger; one it doesn't is, once.
        assert_eq!(streams.strangers(|pad| pad == PAD), []);
        assert_eq!(streams.strangers(|_| false), [(1, 0, vec![node])]);
        assert_eq!(streams.strangers(|_| false), []);

        // Found under another name, it is answered for by that one.
        streams.looked(1, 0, Verdict::Known("serial:054c:0ce6:x".to_string()));
        streams.answer(|pad| (pad == PAD).then_some(true), |_| Vec::new());
        assert_eq!(sent(&mut to_host), []);
        streams.answer(
            |pad| (pad == "serial:054c:0ce6:x").then_some(true),
            |_| Vec::new(),
        );
        assert_eq!(sent(&mut to_host), [ToHost::Claim { index: 0 }]);

        // Found to be none the book will have, it is the stream's,
        // whatever the book says of that name.
        streams.looked(1, 0, Verdict::Aside);
        streams.answer(|_| None, |_| Vec::new());
        streams.answer(|_| Some(true), |_| Vec::new());
        assert_eq!(sent(&mut to_host), [ToHost::Keep { index: 0 }]);

        // What was found of a pad or a stream gone meanwhile is dropped.
        streams.looked(1, 7, Verdict::Aside);
        streams.looked(9, 0, Verdict::Aside);
    }

    #[test]
    fn a_descriptor_is_the_line_s_that_the_read_it_came_with_ends_in() {
        // A line with nothing, and a node's with its descriptor, each
        // read by itself.
        let mut beside = Beside::default();
        beside.read(10, vec![]);
        assert_eq!(beside.line(10), Vec::<char>::new());
        beside.read(20, vec!['a']);
        assert_eq!(beside.line(20), ['a']);

        // Both in the one read, as when the host wrote them close
        // together: the descriptor is the second's, not the first's.
        let mut beside = Beside::default();
        beside.read(30, vec!['a']);
        assert_eq!(beside.line(10), []);
        assert_eq!(beside.line(20), ['a']);

        // A node's line cut by a short read, its end coming with the
        // next node's: each has its own.
        let mut beside = Beside::default();
        beside.read(12, vec!['a']);
        beside.read(8 + 20, vec!['b']);
        assert_eq!(beside.line(20), ['a']);
        assert_eq!(beside.line(20), ['b']);

        // One beside a line that isn't a node's is that line's to drop,
        // and the next node's is still its own.
        let mut beside = Beside::default();
        beside.read(10, vec!['x']);
        beside.read(20, vec!['a']);
        assert_eq!(beside.line(10), ['x']);
        assert_eq!(beside.line(20), ['a']);
    }

    #[test]
    fn a_stream_is_taken_from_only_after_a_hello_of_this_version() {
        let handed = Handed::default();
        let mut streams = Streams::default();
        // Before its hello, nothing it asks is kept.
        let mut early = connected(&mut streams, 1);
        assert_eq!(streams.said(asks(0), &handed), None);
        streams.answer(|_| Some(false), |_| Vec::new());
        assert_eq!(sent(&mut early), []);

        // Another version is told which is spoken, and is then no stream.
        assert_eq!(streams.said(hello(stream::VERSION + 1), &handed), None);
        assert_eq!(
            sent(&mut early),
            [ToHost::Unsupported {
                version: stream::VERSION
            }]
        );
        assert_eq!(streams.said(asks(0), &handed), None);
        streams.answer(|_| Some(false), |_| Vec::new());
        assert_eq!(sent(&mut early), []);
        assert!(early.is_closed(), "nothing more is said to it");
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

        let greeting = FromHost::Hello {
            version: stream::VERSION,
            tag: "moonshine/1000/moonshine/".to_string(),
        };
        // A descriptor on a file of the test's own stands for a node's.
        let node = dir.path().join("event5");
        std::fs::write(&node, b"").unwrap();
        let open = std::fs::File::open(&node).unwrap();
        host.write_all(stream::line(&greeting).as_bytes()).unwrap();
        host.write_all(b"pad 0 00:11:03:e8:00:00\n").unwrap();
        host.write_all(b"{\"type\":\"battery\",\"index\":0}\n")
            .unwrap();
        let names = FromHost::Node {
            index: 0,
            path: node.clone(),
        };
        let pass = |line: &str, beside: &std::fs::File| {
            let mut space = [MaybeUninit::uninit(); rustix::cmsg_space!(ScmRights(1))];
            let mut control = SendAncillaryBuffer::new(&mut space);
            let descriptors = [beside.as_fd()];
            assert!(control.push(SendAncillaryMessage::ScmRights(&descriptors)));
            sendmsg(
                &host,
                &[std::io::IoSlice::new(line.as_bytes())],
                &mut control,
                SendFlags::empty(),
            )
            .unwrap();
        };
        // A line that isn't understood, and one of a kind not known, each
        // with a descriptor beside it, on another file: dropped with
        // their lines, and not taken for the next node's.
        let other = std::fs::File::open(dir.path()).unwrap();
        pass("{\"type\":\"node\",\"index\":0}\n", &other);
        pass("{\"type\":\"battery\",\"index\":0}\n", &other);
        pass(&stream::line(&names), &open);

        // The hello with nothing beside it, and the node with its
        // descriptor, which is on the file handed.
        match heard.recv().await {
            Some(Said::Message(from, message, None)) => {
                assert_eq!((from, message), (id, greeting));
            }
            _ => panic!("no hello heard"),
        }
        match heard.recv().await {
            Some(Said::Message(from, message, Some(beside))) => {
                assert_eq!((from, message), (id, names));
                let (theirs, ours) = (
                    rustix::fs::fstat(&beside).unwrap(),
                    rustix::fs::fstat(&open).unwrap(),
                );
                assert_eq!((theirs.st_dev, theirs.st_ino), (ours.st_dev, ours.st_ino));
            }
            _ => panic!("no node heard"),
        }

        say.send(ToHost::Claim { index: 0 }).unwrap();
        let mut back = String::new();
        BufReader::new(host.try_clone().unwrap())
            .read_line(&mut back)
            .unwrap();
        assert_eq!(back, "{\"type\":\"claim\",\"index\":0}\n");

        drop(host);
        assert!(matches!(heard.recv().await, Some(Said::Closed(from)) if from == id));
    }
}
