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
//! [`ctrlassist_protocol::stream`]'s, called as a Varlink service's
//! methods.
//!
//! The connections are served on a thread of their own, so nothing a
//! host does or fails to do is waited for by the reactor, which takes
//! what was said from a queue. The thread ends, and the socket and every
//! connection with it, once the reactor takes no more.

use std::cell::RefCell;
use std::collections::{BTreeMap, BTreeSet};
use std::os::fd::{AsFd as _, OwnedFd};
use std::path::{Path, PathBuf};
use std::rc::Rc;

use ctrlassist_protocol::stream::{FromHost, ToHost};
use futures_util::StreamExt as _;
use serde::Serialize;
use tokio::sync::mpsc::{UnboundedReceiver, UnboundedSender, unbounded_channel};
use tracing::{debug, info, warn};
use zlink::{Reply, introspect};

use crate::book::Handed;

/// What a stream said, or that it came or went.
pub(crate) enum Said {
    /// A stream began: the tag its devices carry, the socket of its
    /// session's PipeWire where the host named one, and what to send it
    /// messages by.
    Connected(u64, String, Option<PathBuf>, UnboundedSender<ToHost>),
    /// A message from it, with the descriptor passed beside it if one
    /// was: a node's has its node open.
    Message(u64, FromHost, Option<OwnedFd>),
    /// It has gone.
    Closed(u64),
}

/// What changes for a stream, as a reply of `Watch` says it.
#[derive(Debug, Serialize, introspect::Type)]
struct Change {
    /// A pad of the stream's client a setup has, or has no more.
    #[serde(skip_serializing_if = "Option::is_none")]
    pad: Option<Pad>,
    /// A node of a virtual pad made for the stream.
    #[serde(skip_serializing_if = "Option::is_none")]
    output: Option<String>,
}

/// A client's pad, by its index in the stream, and whether a setup has
/// it.
#[derive(Debug, Serialize, introspect::Type)]
struct Pad {
    index: u8,
    claimed: bool,
}

/// What a call is refused with.
#[derive(Debug, zlink::ReplyError, introspect::ReplyError)]
#[zlink(interface = "io.github.ctrlassist.Remapper")]
enum Refused {
    /// No stream was begun on the connection, or none has the tag.
    NoSession,
}

/// The streams begun and not yet gone, by their tags: what each is yet
/// to be told, until its `Watch` takes that.
#[derive(Default)]
struct Begun {
    last: u64,
    by_tag: BTreeMap<String, (u64, Option<UnboundedReceiver<ToHost>>)>,
}

/// What serves one connection: a stream lasts as long as the connection
/// it was begun on, which the server drops this with.
struct Remapper {
    said: UnboundedSender<Said>,
    begun: Rc<RefCell<Begun>>,
    /// The stream begun on this connection.
    stream: Option<(u64, String)>,
}

impl Remapper {
    fn message(&self, message: FromHost, beside: Option<OwnedFd>) -> Result<(), Refused> {
        let Some((id, _)) = self.stream.as_ref() else {
            // Said here too: a call made one way is refused without a
            // word to its host.
            warn!(call = ?message, "a host called for a stream it hasn't begun");
            return Err(Refused::NoSession);
        };
        let _ = self.said.send(Said::Message(*id, message, beside));
        Ok(())
    }

    /// The stream begun on this connection has gone.
    fn end(&mut self) {
        let Some((id, tag)) = self.stream.take() else {
            return;
        };
        let mut begun = self.begun.borrow_mut();
        if begun.by_tag.get(&tag).is_some_and(|(its, _)| *its == id) {
            begun.by_tag.remove(&tag);
        }
        let _ = self.said.send(Said::Closed(id));
    }
}

impl Drop for Remapper {
    fn drop(&mut self) {
        self.end();
    }
}

#[zlink::interface("io.github.ctrlassist.Remapper")]
impl Remapper {
    /// A stream, the tag its devices carry, and the socket of its
    /// session's PipeWire, if the host names one: a path that isn't
    /// absolute is none.
    async fn begin(&mut self, tag: String, sound: Option<String>) {
        let sound = sound.map(PathBuf::from).filter(|path| path.is_absolute());
        self.end();
        let (say, changes) = unbounded_channel();
        let id = {
            let mut begun = self.begun.borrow_mut();
            begun.last += 1;
            let id = begun.last;
            begun.by_tag.insert(tag.clone(), (id, Some(changes)));
            id
        };
        self.stream = Some((id, tag.clone()));
        let _ = self.said.send(Said::Connected(id, tag, sound, say));
    }

    /// A client's pad has come.
    async fn pad(&mut self, index: u8, address: String) -> Result<(), Refused> {
        self.message(FromHost::Pad { index, address }, None)
    }

    /// A node of that pad, open: the `fd`th descriptor beside the call
    /// is on it.
    async fn node(
        &mut self,
        index: u8,
        path: String,
        fd: u32,
        #[zlink(fds)] fds: Vec<OwnedFd>,
    ) -> Result<(), Refused> {
        let beside = fds.into_iter().nth(fd as usize);
        let path = PathBuf::from(path);
        self.message(FromHost::Node { index, path }, beside)
    }

    /// That pad has gone.
    async fn gone(&mut self, index: u8) -> Result<(), Refused> {
        self.message(FromHost::Gone { index }, None)
    }

    /// What changes for the stream with that tag, for as long as it
    /// lasts.
    #[zlink(more)]
    async fn watch(
        &mut self,
        _more: bool,
        tag: String,
    ) -> impl futures_util::Stream<Item = Result<Reply<Change>, Refused>> + Unpin + use<> {
        let changes = self
            .begun
            .borrow_mut()
            .by_tag
            .get_mut(&tag)
            .and_then(|(_, changes)| changes.take());
        let Some(mut changes) = changes else {
            return futures_util::stream::iter([Err(Refused::NoSession)]).left_stream();
        };
        futures_util::stream::poll_fn(move |context| changes.poll_recv(context))
            .filter_map(|message| {
                let change = match message {
                    ToHost::Claim { index } | ToHost::Keep { index } => Some(Change {
                        pad: Some(Pad {
                            index,
                            claimed: matches!(message, ToHost::Claim { .. }),
                        }),
                        output: None,
                    }),
                    ToHost::Output { path } => Some(Change {
                        pad: None,
                        output: Some(path.to_string_lossy().into_owned()),
                    }),
                    // Nothing else is said to a host.
                    _ => None,
                };
                std::future::ready(
                    change.map(|change| Ok(Reply::new(Some(change)).set_continues(Some(true)))),
                )
            })
            .right_stream()
    }
}

/// The service a host's Moonshine calls. Its release is the daemon's,
/// for a host that asks what serves the socket.
#[derive(zlink::Service)]
#[zlink(
    vendor = "CtrlAssist",
    product = "ctrlassist-daemon",
    version = ctrlassist_protocol::VERSION,
    url = env!("CARGO_PKG_REPOSITORY")
)]
struct Service(Remapper);

/// The socket's listener. An error taking a connection ends the
/// listening and nothing else: one that stays, as with no descriptor
/// left to take a connection on, would be met again at once and for
/// good, so nothing more is listened for, and a stream that finds nobody
/// answering keeps its pads. The streams there are go on, where the
/// server would end them all with a listener that failed.
#[derive(Debug)]
struct Listening(Option<zlink::tokio::unix::Listener>);

impl zlink::Listener for Listening {
    type Socket = zlink::tokio::unix::Stream;

    async fn accept(&mut self) -> zlink::Result<Option<zlink::Connection<Self::Socket>>> {
        let Some(listener) = &mut self.0 else {
            return std::future::pending().await;
        };
        match listener.accept().await {
            Ok(connection) => Ok(connection),
            Err(error) => {
                warn!(%error, "streams can't be listened for any more");
                self.0 = None;
                Ok(None)
            }
        }
    }
}

/// Listens at `path` for streams: what they say comes back on the
/// channel, and nothing is listened for once that is dropped. Served on
/// a thread of its own, as the server's future is no other thread's to
/// poll.
#[must_use = "dropping it ends the listening, and every stream with it"]
pub(crate) fn listen(path: PathBuf) -> UnboundedReceiver<Said> {
    let (said, heard) = unbounded_channel();
    let serve = move || async move {
        // Bound beside its place and moved there once it listens: a stream
        // connects when it sees the socket appear, and one bound in place
        // appears before it listens, refusing whoever is that quick. The
        // move also takes the place of one left by a daemon that died.
        let beside = path.with_extension("sock.new");
        let _ = std::fs::remove_file(&beside);
        let bound = zlink::tokio::unix::bind(&beside).and_then(|listener| {
            std::fs::rename(&beside, &path)
                .map(|()| listener)
                .map_err(zlink::Error::from)
        });
        let listener = match bound {
            Ok(listener) => listener,
            Err(error) => {
                warn!(path = %path.display(), %error, "no socket for Moonshine's streams");
                return;
            }
        };
        let begun = Rc::new(RefCell::new(Begun::default()));
        let unheard = said.clone();
        let listening = Listening(Some(listener));
        let server = zlink::MultiServer::new(listening, move |_connection: &mut _| {
            Service(Remapper {
                said: said.clone(),
                begun: begun.clone(),
                stream: None,
            })
        });
        // Served until nobody takes what is said, the reactor having
        // ended: a host then hears at once that its daemon has gone, by
        // its connections' closing. The socket closes before the
        // connections the server gives back, so that a host that tries it
        // again as its stream's connection ends is refused, and isn't
        // left waiting on a daemon that takes no connection.
        let served = server.run_until(async move { unheard.closed().await });
        match served.await {
            Ok(stopped) => drop(stopped.listener),
            // The server's only error is its listener's, and this one
            // gives it none.
            Err(error) => warn!(%error, "streams are served no more"),
        }
    };
    let spawned = std::thread::Builder::new()
        .name("streams".to_string())
        .spawn(move || {
            match tokio::runtime::Builder::new_current_thread()
                .enable_io()
                .build()
            {
                Ok(runtime) => runtime.block_on(serve()),
                Err(error) => warn!(%error, "no runtime to listen for streams on"),
            }
        });
    if let Err(error) = spawned {
        warn!(%error, "no thread to listen for streams on");
    }
    heard
}

/// A pad a stream asked about.
struct Asked {
    /// The pad as the book knows it.
    id: String,
    /// What the stream was last told: whether a setup has it.
    told: Option<bool>,
    /// Whether a look at what it is, the book not knowing it, is under way
    /// or has told it.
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
    /// The tag its devices carry.
    tag: String,
    /// The socket of its session's PipeWire, if the host named one.
    sound: Option<PathBuf>,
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
    /// The socket of the PipeWire the session streamed now plays to, as
    /// its host named it: none where the host named none, and nothing
    /// while no stream is connected. A user's Moonshine streams one
    /// session at a time; of two, the later is taken.
    pub(crate) fn sound(&self) -> Option<Option<&Path>> {
        let (_, stream) = self.streams.last_key_value()?;
        Some(stream.sound.as_deref())
    }

    /// Takes what a stream said: a node it hands over open is kept in
    /// `handed` until its pad has gone or the stream has, but for a Steam
    /// Controller's raw node, whose driver takes the pad's event nodes away
    /// for as long as anything has it open. Says back the pad the stream
    /// has just asked about, or handed over a node of that is kept, by the
    /// name it is asked about by here: one a setup may be waiting to open.
    pub(crate) fn said(&mut self, said: Said, handed: &Handed) -> Option<String> {
        match said {
            Said::Connected(id, tag, sound, say) => {
                let heard = sound.as_ref().map(|socket| socket.display().to_string());
                info!(stream = tag, sound = heard, "a Moonshine stream connected");
                self.streams.insert(
                    id,
                    Stream {
                        say,
                        tag,
                        sound,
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
                info!(stream = stream.tag, "a Moonshine stream has gone");
            }
            Said::Message(id, message, beside) => {
                let stream = self.streams.get_mut(&id)?;
                let tag = stream.tag.as_str();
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
                        // Kept, it would leave the pad no event node for
                        // the whole stream, whatever a setup wanted of it.
                        if ctrlassist_device::is_steam_client_node(descriptor.as_fd()) {
                            debug!(
                                stream = tag,
                                index,
                                node = %path.display(),
                                "a stream handed over a Steam Controller's raw node, which isn't kept: open, it takes the pad's event nodes away"
                            );
                            return None;
                        }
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
                    // What a later release adds to the protocol is nothing
                    // to this one.
                    _ => {}
                }
            }
        }
        None
    }

    /// Names each pad asked about as `known_as` has it: the name the book
    /// has the pad by, where the address the stream said is that name in
    /// other capitals.
    pub(crate) fn rename(&mut self, known_as: impl Fn(&str) -> String) {
        for asked in self
            .streams
            .values_mut()
            .flat_map(|stream| stream.pads.values_mut())
        {
            asked.id = known_as(&asked.id);
        }
    }

    /// The pads asked about that the book doesn't know, as `knows` says,
    /// and that have nodes handed over to tell what they are by: each
    /// once until its look comes back, to be looked at off the reactor.
    /// One the look couldn't tell, udev not having finished with it yet, is
    /// looked at again the next time this is asked.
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
    /// may not be, or that it is none the book will have; or nothing, where
    /// it couldn't be told, and the pad is to be looked at again. Nothing,
    /// for a pad or a stream gone meanwhile.
    pub(crate) fn looked(&mut self, id: u64, index: u8, verdict: Option<Verdict>) {
        let Some(asked) = self
            .streams
            .get_mut(&id)
            .and_then(|stream| stream.pads.get_mut(&index))
        else {
            return;
        };
        match verdict {
            None => asked.looked = false,
            Some(Verdict::Known(pad)) => asked.id = pad,
            Some(Verdict::Aside) => {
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
            let tag = stream.tag.as_str();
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
                // A stream nobody watches any more is taken out when its
                // connection is said to have gone.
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

    use super::*;

    const PAD: &str = "address:00:11:03:e8:00:00";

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
    fn hands(index: u8, node: &Path) -> Said {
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
        let tag = "moonshine/1000/moonshine/".to_string();
        assert_eq!(
            streams.said(Said::Connected(id, tag, None, say), &Handed::default()),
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
        let serial = "serial:054c:0ce6:x".to_string();
        streams.looked(1, 0, Some(Verdict::Known(serial)));
        streams.answer(|pad| (pad == PAD).then_some(true), |_| Vec::new());
        assert_eq!(sent(&mut to_host), []);
        streams.answer(
            |pad| (pad == "serial:054c:0ce6:x").then_some(true),
            |_| Vec::new(),
        );
        assert_eq!(sent(&mut to_host), [ToHost::Claim { index: 0 }]);

        // Found to be none the book will have, it is the stream's,
        // whatever the book says of that name.
        streams.looked(1, 0, Some(Verdict::Aside));
        streams.answer(|_| None, |_| Vec::new());
        streams.answer(|_| Some(true), |_| Vec::new());
        assert_eq!(sent(&mut to_host), [ToHost::Keep { index: 0 }]);

        // What was found of a pad or a stream gone meanwhile is dropped.
        streams.looked(1, 7, Some(Verdict::Aside));
        streams.looked(9, 0, Some(Verdict::Aside));
        streams.looked(9, 0, None);
    }

    /// A pad a look couldn't tell, udev not having finished with it, is
    /// looked at again the next time strangers are asked for, and not while
    /// a look is out: a pad's raw node can be handed over before its driver
    /// has made its event node.
    #[test]
    fn a_pad_a_look_could_not_tell_is_looked_at_again() {
        let dir = tempfile::tempdir().unwrap();
        let handed = Handed::default();
        let mut streams = Streams::default();
        let _to_host = connected(&mut streams, 1);
        streams.said(asks(0), &handed);
        let raw = dir.path().join("hidraw3");
        streams.said(hands(0, &raw), &handed);
        assert_eq!(streams.strangers(|_| false), [(1, 0, vec![raw.clone()])]);
        assert_eq!(streams.strangers(|_| false), [], "while the look is out");

        streams.looked(1, 0, None);
        let event = dir.path().join("event5");
        streams.said(hands(0, &event), &handed);
        assert_eq!(streams.strangers(|_| false), [(1, 0, vec![raw, event])]);
        assert_eq!(streams.strangers(|_| false), []);
        // Told this time, it is looked at no more.
        let serial = "serial:054c:0ce6:x".to_string();
        streams.looked(1, 0, Some(Verdict::Known(serial)));
        assert_eq!(streams.strangers(|_| false), []);
    }

    /// A pad asked about by an address in other capitals than the book has
    /// it in, as the kernel writes a Switch Pro Controller's, is answered
    /// for by the book's name once renamed to it; one the book has no other
    /// name for keeps its own.
    #[test]
    fn a_pad_asked_about_is_answered_for_by_the_name_the_book_has_it_by() {
        let handed = Handed::default();
        let mut streams = Streams::default();
        let mut to_host = connected(&mut streams, 1);
        streams.said(asks(0), &handed);
        let other = FromHost::Pad {
            index: 1,
            address: "0a:1b:2c:3d:4e:5f".to_string(),
        };
        streams.said(said(other), &handed);
        let known = "address:00:11:03:E8:00:00";
        streams.answer(|pad| (pad == known).then_some(true), |_| Vec::new());
        assert_eq!(sent(&mut to_host), []);

        let book = crate::book::Book::new(vec![crate::book::Known {
            id: known.to_string(),
            name: "Pro Controller".to_string(),
            vendor: 0x057e,
            product: 0x2009,
            rumble: None,
        }]);
        streams.rename(|pad| book.known_as(pad));
        streams.answer(|pad| (pad == known).then_some(true), |_| Vec::new());
        assert_eq!(sent(&mut to_host), [ToHost::Claim { index: 0 }]);
        streams.answer(
            |pad| (pad == "address:0a:1b:2c:3d:4e:5f").then_some(false),
            |_| Vec::new(),
        );
        assert_eq!(sent(&mut to_host), [ToHost::Keep { index: 1 }]);
    }

    /// The tag of the stream the tests begin over the socket.
    const TAG: &str = "moonshine/1000/moonshine/";

    /// The socket listened at, in a directory of the test's own, and what
    /// is heard there.
    async fn listened() -> (tempfile::TempDir, PathBuf, UnboundedReceiver<Said>) {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join(ctrlassist_protocol::stream::SOCKET);
        let heard = listen(path.clone());
        // Listening by the time it is at its place.
        while !path.exists() {
            tokio::task::yield_now().await;
        }
        (dir, path, heard)
    }

    /// A connection to the socket, as a host makes one.
    fn connect(path: &Path) -> std::os::unix::net::UnixStream {
        let end = std::os::unix::net::UnixStream::connect(path).unwrap();
        end.set_read_timeout(Some(std::time::Duration::from_secs(10)))
            .unwrap();
        end
    }

    /// A call as a host writes it, with `flag` set where one is named:
    /// Varlink ends each message with a NUL.
    fn call(method: &str, parameters: serde_json::Value, flag: &str) -> String {
        let mut call = serde_json::json!({
            "method": format!("{}.{method}", ctrlassist_protocol::stream::INTERFACE),
            "parameters": parameters,
        });
        if !flag.is_empty() {
            call[flag] = true.into();
        }
        format!("{call}\0")
    }

    /// Writes `call` with a descriptor on `beside` passed beside it.
    fn pass(end: &std::os::unix::net::UnixStream, call: &str, beside: &std::fs::File) {
        use std::os::fd::AsFd as _;

        use rustix::net::{SendAncillaryBuffer, SendAncillaryMessage, SendFlags, sendmsg};

        let mut space = [std::mem::MaybeUninit::uninit(); rustix::cmsg_space!(ScmRights(1))];
        let mut control = SendAncillaryBuffer::new(&mut space);
        let descriptors = [beside.as_fd()];
        assert!(control.push(SendAncillaryMessage::ScmRights(&descriptors)));
        sendmsg(
            end,
            &[std::io::IoSlice::new(call.as_bytes())],
            &mut control,
            SendFlags::empty(),
        )
        .unwrap();
    }

    /// The next message on a connection: Varlink ends each with a NUL.
    fn next(end: &mut std::os::unix::net::UnixStream) -> serde_json::Value {
        use std::io::Read as _;
        let (mut message, mut byte) = (Vec::new(), [0_u8]);
        loop {
            end.read_exact(&mut byte).unwrap();
            if byte[0] == 0 {
                return serde_json::from_slice(&message).unwrap();
            }
            message.push(byte[0]);
        }
    }

    /// Whether two descriptors are on the one file.
    fn same_file(one: &impl std::os::fd::AsFd, other: &impl std::os::fd::AsFd) -> bool {
        let (one, other) = (
            rustix::fs::fstat(one).unwrap(),
            rustix::fs::fstat(other).unwrap(),
        );
        (one.st_dev, one.st_ino) == (other.st_dev, other.st_ino)
    }

    /// Over the socket, as a host calls: a stream begun, its pad asked
    /// about, a node with its descriptor beside the call, the pad gone,
    /// and what changes streamed back on the other connection.
    #[tokio::test(flavor = "multi_thread")]
    async fn a_host_s_calls_are_heard_with_a_node_s_descriptor_and_answered_on_the_other_connection()
     {
        use std::io::Write as _;

        use ctrlassist_protocol::stream::INTERFACE;

        let (dir, path, mut heard) = listened().await;
        let (mut calls, mut watch, mut stranger) = (connect(&path), connect(&path), connect(&path));

        // A pad asked about on a connection no stream was begun on, and a
        // stream watched that nobody began, are refused.
        let asks = serde_json::json!({"index": 0, "address": "00:11:03:e8:00:00"});
        stranger
            .write_all(call("Pad", asks.clone(), "").as_bytes())
            .unwrap();
        let refused = format!("{INTERFACE}.NoSession");
        assert_eq!(next(&mut stranger)["error"], refused.as_str());
        let watches = serde_json::json!({"tag": TAG});
        stranger
            .write_all(call("Watch", watches.clone(), "more").as_bytes())
            .unwrap();
        assert_eq!(next(&mut stranger)["error"], refused.as_str());

        calls
            .write_all(call("Begin", watches.clone(), "").as_bytes())
            .unwrap();
        assert_eq!(next(&mut calls).get("error"), None);
        let Some(Said::Connected(id, begun, sound, say)) = heard.recv().await else {
            panic!("no stream heard");
        };
        assert_eq!(begun, TAG);
        assert_eq!(sound, None, "a host that names no socket");
        watch
            .write_all(call("Watch", watches, "more").as_bytes())
            .unwrap();

        calls
            .write_all(call("Pad", asks, "oneway").as_bytes())
            .unwrap();
        match heard.recv().await {
            Some(Said::Message(from, message, None)) => {
                let asked = FromHost::Pad {
                    index: 0,
                    address: "00:11:03:e8:00:00".to_string(),
                };
                assert_eq!((from, message), (id, asked));
            }
            _ => panic!("no pad heard"),
        }

        // A descriptor on a file of the test's own stands for a node's.
        let node = dir.path().join("event5");
        std::fs::write(&node, b"").unwrap();
        let open = std::fs::File::open(&node).unwrap();
        // A call of a method not known, with a descriptor beside it on
        // another file, is dropped with it, and not taken for the node's.
        let other = std::fs::File::open(dir.path()).unwrap();
        pass(
            &calls,
            &call("Battery", serde_json::json!({"index": 0}), "oneway"),
            &other,
        );
        let hands = serde_json::json!({"index": 0, "path": node, "fd": 0});
        pass(&calls, &call("Node", hands, "oneway"), &open);
        match heard.recv().await {
            Some(Said::Message(from, message, Some(beside))) => {
                let handed = FromHost::Node {
                    index: 0,
                    path: node.clone(),
                };
                assert_eq!((from, message), (id, handed));
                assert!(same_file(&beside, &open));
            }
            _ => panic!("no node heard"),
        }

        say.send(ToHost::Claim { index: 0 }).unwrap();
        assert_eq!(
            next(&mut watch),
            serde_json::json!({"parameters": {"pad": {"index": 0, "claimed": true}}, "continues": true})
        );
        say.send(ToHost::Output {
            path: PathBuf::from("/dev/input/event9"),
        })
        .unwrap();
        assert_eq!(
            next(&mut watch),
            serde_json::json!({"parameters": {"output": "/dev/input/event9"}, "continues": true})
        );
        say.send(ToHost::Keep { index: 0 }).unwrap();
        assert_eq!(
            next(&mut watch),
            serde_json::json!({"parameters": {"pad": {"index": 0, "claimed": false}}, "continues": true})
        );

        calls
            .write_all(call("Gone", serde_json::json!({"index": 0}), "oneway").as_bytes())
            .unwrap();
        match heard.recv().await {
            Some(Said::Message(from, message, None)) => {
                assert_eq!((from, message), (id, FromHost::Gone { index: 0 }));
            }
            _ => panic!("no pad heard to have gone"),
        }

        // The stream lasts as long as the connection it was begun on.
        drop(calls);
        assert!(matches!(heard.recv().await, Some(Said::Closed(from)) if from == id));
    }

    /// A host that begins a stream may name the socket of its session's
    /// PipeWire, which is kept with the stream where it is a whole path,
    /// and is none where it isn't.
    #[tokio::test(flavor = "multi_thread")]
    async fn a_stream_begun_with_its_session_s_sound_has_it() {
        use std::io::Write as _;

        let (_dir, path, mut heard) = listened().await;
        // Each connection is kept to the end, its stream with it.
        let mut open = Vec::new();
        for (named, kept) in [
            (
                "/run/user/1000/moonshine/pipewire-0",
                Some("/run/user/1000/moonshine/pipewire-0"),
            ),
            ("moonshine/pipewire-0", None),
        ] {
            let mut calls = connect(&path);
            let begins = serde_json::json!({"tag": TAG, "sound": named});
            calls
                .write_all(call("Begin", begins, "").as_bytes())
                .unwrap();
            assert_eq!(next(&mut calls).get("error"), None, "{named}");
            let Some(Said::Connected(_, _, sound, _)) = heard.recv().await else {
                panic!("no stream heard");
            };
            assert_eq!(sound.as_deref(), kept.map(Path::new), "{named}");
            open.push(calls);
        }
    }

    /// A descriptor is the call's that has the last byte of the read it
    /// came with. A read can begin with the end of a call written before,
    /// which passed nothing, and end with the write the descriptor was
    /// passed beside: a host's asking about a pad and its handing of a
    /// node come in one so.
    #[tokio::test(flavor = "multi_thread")]
    async fn a_descriptor_is_the_call_s_that_the_read_it_came_with_ends_in() {
        use std::io::Write as _;

        let (dir, path, mut heard) = listened().await;
        let mut calls = connect(&path);
        calls
            .write_all(call("Begin", serde_json::json!({"tag": TAG}), "").as_bytes())
            .unwrap();
        assert_eq!(next(&mut calls).get("error"), None);
        let Some(Said::Connected(id, ..)) = heard.recv().await else {
            panic!("no stream heard");
        };

        let node = dir.path().join("event5");
        std::fs::write(&node, b"").unwrap();
        let open = std::fs::File::open(&node).unwrap();
        let asks = serde_json::json!({"index": 0, "address": "00:11:03:e8:00:00"});
        let asks = call("Pad", asks, "oneway");
        let hands = serde_json::json!({"index": 0, "path": node, "fd": 0});
        let hands = call("Node", hands, "oneway");
        // The asking but for its last byte, then that byte and the handing
        // in the one write the descriptor is beside: however the two are
        // read, the read the descriptor comes with begins in the asking
        // and ends in the handing.
        let (begins, ends) = asks.split_at(asks.len() - 1);
        calls.write_all(begins.as_bytes()).unwrap();
        pass(&calls, &format!("{ends}{hands}"), &open);
        match heard.recv().await {
            Some(Said::Message(from, FromHost::Pad { index: 0, .. }, None)) => {
                assert_eq!(from, id);
            }
            _ => panic!("no pad heard, or one with the node's descriptor"),
        }
        match heard.recv().await {
            Some(Said::Message(from, FromHost::Node { index: 0, .. }, Some(beside))) => {
                assert_eq!(from, id);
                assert!(same_file(&beside, &open));
            }
            _ => panic!("no node heard, or one without its descriptor"),
        }
    }

    /// The interface the daemon describes to whoever asks, as `varlinkctl
    /// introspect` does, is the one written down for a host, and names
    /// nothing twice: a type, a method and an error share an interface's
    /// names, so a type for a pad would take the name of the method that
    /// asks about one, and `varlinkctl` reads no interface that has both.
    #[tokio::test(flavor = "multi_thread")]
    async fn the_interface_described_is_the_one_written_down_for_a_host() {
        use std::io::Write as _;

        use ctrlassist_protocol::stream::INTERFACE;

        let (_dir, path, _heard) = listened().await;
        let mut asking = connect(&path);
        let asks = serde_json::json!({
            "method": "org.varlink.service.GetInterfaceDescription",
            "parameters": {"interface": INTERFACE},
        });
        asking.write_all(format!("{asks}\0").as_bytes()).unwrap();
        let reply = next(&mut asking);
        let described = reply["parameters"]["description"].as_str().unwrap();
        for written in [
            "interface io.github.ctrlassist.Remapper",
            "method Begin(tag: string, sound: ?string) -> ()",
            "method Pad(index: int, address: string) -> ()",
            "method Node(index: int, path: string, fd: int) -> ()",
            "method Gone(index: int) -> ()",
            "# [Supports 'more' flag]\nmethod Watch(tag: string) -> (",
            "pad: ?(index: int, claimed: bool)",
            "output: ?string",
            "error NoSession ()",
        ] {
            assert!(described.contains(written), "{written}, in:\n{described}");
        }
        let named: Vec<&str> = described
            .lines()
            .filter_map(|line| {
                let kinds = ["type ", "method ", "error "];
                let rest = kinds.iter().find_map(|kind| line.strip_prefix(kind))?;
                rest.split(['(', ' ']).next()
            })
            .collect();
        assert_eq!(
            named,
            ["Begin", "Pad", "Node", "Gone", "Watch", "NoSession"]
        );

        // What serves the socket says so, and of which release it is.
        asking
            .write_all(b"{\"method\":\"org.varlink.service.GetInfo\"}\0")
            .unwrap();
        let reply = next(&mut asking);
        let info = &reply["parameters"];
        assert_eq!(info["product"], "ctrlassist-daemon");
        assert_eq!(info["version"], ctrlassist_protocol::VERSION);
        assert_eq!(
            info["interfaces"],
            serde_json::json!([INTERFACE, "org.varlink.service"])
        );
    }

    /// With nobody to take what is heard, the reactor having ended,
    /// nothing is listened for and no connection kept: a host hears at
    /// once that its daemon has gone.
    #[tokio::test(flavor = "multi_thread")]
    async fn nothing_is_listened_for_once_nobody_takes_what_is_heard() {
        use std::io::{Read as _, Write as _};

        let (_dir, path, mut heard) = listened().await;
        let mut calls = connect(&path);
        calls
            .write_all(call("Begin", serde_json::json!({"tag": TAG}), "").as_bytes())
            .unwrap();
        assert_eq!(next(&mut calls).get("error"), None);
        assert!(matches!(heard.recv().await, Some(Said::Connected(..))));

        drop(heard);
        // The stream's connection ends, and the socket takes no other.
        assert_eq!(calls.read(&mut [0_u8]).unwrap(), 0);
        let refused = std::os::unix::net::UnixStream::connect(&path).unwrap_err();
        assert_eq!(refused.kind(), std::io::ErrorKind::ConnectionRefused);
    }

    /// An error taking a connection ends the listening and no more: the
    /// server is told that no other connection will come, which leaves
    /// it the streams it has, and the socket is closed.
    #[tokio::test]
    async fn an_error_taking_a_connection_ends_the_listening_and_no_more() {
        use futures_util::FutureExt as _;
        use rustix::net::{AddressFamily, SocketType, socket};
        use zlink::Listener as _;

        // A socket that listens for nothing fails whoever takes a
        // connection from it.
        let deaf = socket(AddressFamily::UNIX, SocketType::STREAM, None).unwrap();
        let deaf = zlink::tokio::unix::Listener::try_from(deaf).unwrap();
        let mut listening = Listening(Some(deaf));
        assert!(matches!(listening.accept().await, Ok(None)));
        assert!(listening.0.is_none());
        // Asked again, as the server never does, it waits for good.
        assert!(listening.accept().now_or_never().is_none());
    }
}
