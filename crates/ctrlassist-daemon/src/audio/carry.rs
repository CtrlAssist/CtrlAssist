//! Carrying a virtual pad's sound to pads that have no sound card for it:
//! a DualSense on Bluetooth, which takes it in reports on its raw node.
//!
//! PipeWire's links can't reach such a pad, and the client that makes them
//! carries no samples. So what a game plays the virtual pad's sink is
//! recorded from PipeWire's PulseAudio server, which has the sink's sound
//! as a source of its own, by a thread for each sink that has such a pad.
//! It sleeps until the server sends it some.

use std::ffi::CString;
use std::io::{self, BufRead as _, BufReader, Cursor, Read as _};
use std::net::Shutdown;
use std::os::fd::OwnedFd;
use std::os::unix::net::UnixStream;
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, PoisonError};
use std::thread::JoinHandle;

use ctrlassist_device::{SoundFeed, Way};
use pulseaudio::protocol::stream::{BufferAttr, StreamFlags};
use pulseaudio::protocol::{
    AuthParams, AuthReply, ChannelMap, ChannelPosition, Command, CommandReply,
    CreateRecordStreamReply, Descriptor, GetSourceInfo, MAX_VERSION, Prop, Props, ProtocolError,
    PulseError, RecordStreamParams, SampleFormat, SampleSpec, SetClientNameReply, SourceInfo,
    SubscriptionMask, encode_descriptor, read_descriptor, read_reply_message,
    write_command_message,
};
use tracing::{info, warn};

use super::felt::{CHANNELS, FRAMES, Felt};
use super::heard::Heard;

/// Where one pad's sound goes. The same one is the same pad's, given to it
/// the once.
#[derive(Clone)]
pub(crate) struct Feed(Arc<dyn Plays>);

/// A pad that plays its sound in reports, one block at a time.
pub(crate) trait Plays: Send + Sync {
    /// Which way out of the pad what is heard should go now.
    fn way(&self) -> Way;
    /// Plays what is felt, and what is heard by the way given, if anything
    /// is.
    fn play(&self, felt: &[i8; 64], heard: Option<(Way, &[u8; 200])>);
}

impl Plays for Mutex<SoundFeed> {
    fn way(&self) -> Way {
        self.lock().unwrap_or_else(PoisonError::into_inner).way()
    }

    fn play(&self, felt: &[i8; 64], heard: Option<(Way, &[u8; 200])>) {
        let feed = self.lock().unwrap_or_else(PoisonError::into_inner);
        feed.play(felt, heard);
    }
}

/// A pad a sink's sound is carried to, and how much of it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct To {
    pub(super) feed: Feed,
    pub(super) felt: bool,
    pub(super) heard: bool,
}

impl Feed {
    pub(crate) fn new(pad: impl Plays + 'static) -> Self {
        Self(Arc::new(pad))
    }

    /// The pad, to play to.
    pub(super) fn pad(&self) -> &dyn Plays {
        &*self.0
    }

    /// A pad that plays nothing of what it is given.
    #[cfg(test)]
    pub(crate) fn deaf() -> Self {
        struct Deaf;
        impl Plays for Deaf {
            fn way(&self) -> Way {
                Way::Speaker
            }

            fn play(&self, _: &[i8; 64], _: Option<(Way, &[u8; 200])>) {}
        }
        Self::new(Deaf)
    }
}

impl PartialEq for Feed {
    fn eq(&self, other: &Self) -> bool {
        Arc::ptr_eq(&self.0, &other.0)
    }
}

impl Eq for Feed {}

impl std::fmt::Debug for Feed {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("Feed")
    }
}

/// What the thread and whoever started it share.
#[derive(Default)]
struct Shared {
    /// The pads that have it now.
    to: Mutex<Vec<To>>,
    /// Whether any sound has come.
    flowed: AtomicBool,
    ended: AtomicBool,
}

/// Says the thread has ended as it is dropped, and wakes whoever keeps it:
/// a panic's unwinding among the ways.
struct Ending(Arc<Shared>, OwnedFd);

impl Drop for Ending {
    fn drop(&mut self) {
        self.0.ended.store(true, Ordering::Release);
        let _ = rustix::io::write(&self.1, &1u64.to_ne_bytes());
    }
}

/// One sink's sound being carried.
#[must_use = "dropping it stops the sound"]
pub(super) struct Carry {
    shared: Arc<Shared>,
    server: UnixStream,
    thread: Option<JoinHandle<()>>,
}

impl Carry {
    /// Starts carrying what the sink named `sink` is played, by the server
    /// that listens at `server`, to nobody yet. `knock` is written to as it
    /// ends by itself.
    pub(super) fn start(server: &Path, sink: &str, knock: OwnedFd) -> io::Result<Self> {
        let source = CString::new(format!("{sink}.monitor"))?;
        let server = UnixStream::connect(server)?;
        let shared = Arc::new(Shared::default());
        let (socket, sharing) = (server.try_clone()?, Arc::clone(&shared));
        let thread = std::thread::Builder::new()
            .name("sound".into())
            .spawn(move || {
                // Said however this thread goes from here.
                let _ending = Ending(Arc::clone(&sharing), knock);
                match record(socket, &source, &sharing) {
                    Ok(()) => info!(?source, "the sound for pads on Bluetooth ended"),
                    Err(error) => {
                        warn!(?source, %error, "the sound for pads on Bluetooth can't be had");
                    }
                }
            })?;
        Ok(Self {
            shared,
            server,
            thread: Some(thread),
        })
    }

    /// Has the pads of `to` have it from now on, and no other.
    pub(super) fn to(&self, to: Vec<To>) {
        *self
            .shared
            .to
            .lock()
            .unwrap_or_else(PoisonError::into_inner) = to;
    }

    /// Whether it has ended by itself, and if so whether any sound had
    /// come by then.
    pub(super) fn ended(&self) -> Option<bool> {
        (self.shared.ended.load(Ordering::Acquire))
            .then(|| self.shared.flowed.load(Ordering::Relaxed))
    }
}

impl Drop for Carry {
    fn drop(&mut self) {
        // What the thread waits on ends, and it with it.
        let _ = self.server.shutdown(Shutdown::Both);
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}

/// The connection to the server.
pub(super) struct Server {
    pub(super) socket: BufReader<UnixStream>,
    version: u16,
    /// How many requests have been made.
    asked: u32,
    /// Whether the server has said that its sources changed.
    changed: bool,
}

/// The length of the key a client of PulseAudio's shows as it connects.
const COOKIE: usize = 256;

/// The channel number of a message that is a command and not sound.
const COMMAND: u32 = u32::MAX;

impl Server {
    /// The server on `socket`, greeted: let in, and told who this is.
    pub(super) fn open(socket: UnixStream) -> Result<Self, ProtocolError> {
        let mut server = Self {
            socket: BufReader::new(socket),
            version: MAX_VERSION,
            asked: 0,
            changed: false,
        };
        let auth: AuthReply = server.answer(&Command::Auth(AuthParams {
            version: MAX_VERSION,
            supports_shm: false,
            supports_memfd: false,
            // PipeWire lets in whoever can open the socket, and looks at no
            // more of this than its length.
            cookie: vec![0; COOKIE],
        }))?;
        server.version = MAX_VERSION.min(auth.version);
        let mut props = Props::new();
        props.set(Prop::ApplicationName, c"CtrlAssist");
        let _: SetClientNameReply = server.answer(&Command::SetClientName(props))?;
        Ok(server)
    }

    /// Asks `command`, which is answered with nothing but that it was
    /// done, and waits for that. What else the server says meanwhile is
    /// noted.
    pub(super) fn done(&mut self, command: &Command) -> Result<(), ProtocolError> {
        self.ask(command)?;
        loop {
            let (head, body) = self.message()?;
            if head.channel != COMMAND {
                continue;
            }
            match Command::read_tag_prefixed(&mut Cursor::new(&body), self.version)? {
                (number, Command::Reply) if number == self.asked => return Ok(()),
                (number, Command::Error(error)) if number == self.asked => {
                    return Err(ProtocolError::ServerError(error));
                }
                _ => self.heard(&body)?,
            }
        }
    }

    /// The next message, whole.
    fn message(&mut self) -> Result<(Descriptor, Vec<u8>), ProtocolError> {
        let head = read_descriptor(&mut self.socket)?;
        let mut body = Vec::new();
        (&mut self.socket)
            .take(u64::from(head.length))
            .read_to_end(&mut body)?;
        if body.len() != head.length as usize {
            return Err(io::Error::from(io::ErrorKind::UnexpectedEof).into());
        }
        Ok((head, body))
    }

    /// Notes what the server said unasked.
    fn heard(&mut self, body: &[u8]) -> Result<(), ProtocolError> {
        match Command::read_tag_prefixed(&mut Cursor::new(body), self.version)?.1 {
            Command::SubscribeEvent(_) => self.changed = true,
            Command::RecordStreamKilled(_) | Command::Exit => {
                return Err(ProtocolError::ServerError(PulseError::Killed));
            }
            _ => {}
        }
        Ok(())
    }

    fn ask(&mut self, command: &Command) -> Result<(), ProtocolError> {
        self.asked = self.asked.wrapping_add(1);
        write_command_message(self.socket.get_mut(), self.asked, command, self.version)
    }

    /// Asks `command` and waits for its answer. What else the server says
    /// meanwhile is noted.
    pub(super) fn answer<T: CommandReply>(
        &mut self,
        command: &Command,
    ) -> Result<T, ProtocolError> {
        self.ask(command)?;
        loop {
            let (head, body) = self.message()?;
            if head.channel != COMMAND {
                continue;
            }
            // A reply's number is the request's it answers, as an error's
            // is: one of another is an acknowledgment nobody waits for.
            let (number, said) = Command::read_tag_prefixed(&mut Cursor::new(&body), self.version)?;
            if matches!(said, Command::Reply | Command::Error(_)) && number != self.asked {
                continue;
            }
            let mut whole = [0; 20];
            encode_descriptor(&mut whole, &head);
            let mut whole = Cursor::new([&whole[..], &body].concat());
            match read_reply_message::<T>(&mut whole, self.version) {
                Ok((_, answer)) => return Ok(answer),
                Err(ProtocolError::UnexpectedCommand(_)) => self.heard(&body)?,
                Err(error) => return Err(error),
            }
        }
    }

    /// Waits until the server has a source of this name, and returns its
    /// number. The sink it is of was made by another connection, which the
    /// server may not have taken in yet.
    fn source(&mut self, name: &CString) -> Result<u32, ProtocolError> {
        let subscribe = Command::Subscribe(SubscriptionMask::SOURCE);
        self.ask(&subscribe)?;
        loop {
            self.changed = false;
            let ask = Command::GetSourceInfo(GetSourceInfo {
                index: None,
                name: Some(name.clone()),
            });
            match self.answer::<SourceInfo>(&ask) {
                Ok(source) => return Ok(source.index),
                Err(ProtocolError::ServerError(PulseError::NoEntity)) => {}
                Err(error) => return Err(error),
            }
            while !self.changed {
                let (head, body) = self.message()?;
                if head.channel == COMMAND {
                    self.heard(&body)?;
                }
            }
        }
    }
}

/// Records `source` from the server on `socket` for as long as that lasts,
/// and gives each block of it to whoever it is for then.
fn record(socket: UnixStream, source: &CString, shared: &Shared) -> Result<(), ProtocolError> {
    let mut server = Server::open(socket)?;
    let source_index = server.source(source)?;
    let channels = [
        ChannelPosition::FrontLeft,
        ChannelPosition::FrontRight,
        ChannelPosition::RearLeft,
        ChannelPosition::RearRight,
    ];
    let block = FRAMES * CHANNELS * 2;
    let stream: CreateRecordStreamReply =
        server.answer(&Command::CreateRecordStream(RecordStreamParams {
            source_index: Some(source_index),
            sample_spec: SampleSpec {
                format: SampleFormat::S16Le,
                channels: CHANNELS as u8,
                sample_rate: 48_000,
            },
            channel_map: ChannelMap::new(channels),
            buffer_attr: BufferAttr {
                fragment_size: block as u32,
                ..BufferAttr::default()
            },
            flags: StreamFlags {
                // Never another source's, should this one go.
                no_move: true,
                adjust_latency: true,
                ..StreamFlags::default()
            },
            ..RecordStreamParams::default()
        }))?;

    let encoding = |why: &str| ProtocolError::Invalid(format!("the sound can't be encoded: {why}"));
    let mut heard = Heard::new().map_err(encoding)?;
    let mut felt = Felt::new();
    let mut waiting: Vec<u8> = Vec::with_capacity(2 * block);
    loop {
        if server.socket.fill_buf()?.is_empty() {
            return Ok(());
        }
        let (head, body) = server.message()?;
        if head.channel == COMMAND {
            server.heard(&body)?;
            continue;
        }
        if head.channel != stream.channel {
            continue;
        }
        shared.flowed.store(true, Ordering::Relaxed);
        waiting.extend_from_slice(&body);
        while waiting.len() >= block {
            let sound: Vec<i16> = waiting
                .drain(..block)
                .as_slice()
                .as_chunks::<2>()
                .0
                .iter()
                .map(|sample| i16::from_le_bytes(*sample))
                .collect();
            let frames = felt.next(&sound);
            let any = heard.take(&sound);
            // Each way encoded the once, for as many pads as play by it.
            let (mut speaker, mut headphones) = (None, None);
            let to = shared.to.lock().unwrap_or_else(PoisonError::into_inner);
            for pad in &*to {
                let felt = if pad.felt { frames } else { [0; 64] };
                if !(any && pad.heard) {
                    pad.feed.0.play(&felt, None);
                    continue;
                }
                let way = pad.feed.0.way();
                let encoded = match way {
                    Way::Speaker => &mut speaker,
                    Way::Headphones => &mut headphones,
                };
                let encoded = match encoded {
                    Some(encoded) => encoded,
                    None => encoded.insert(heard.encoded(way).map_err(encoding)?),
                };
                pad.feed.0.play(&felt, Some((way, encoded)));
            }
        }
    }
}
