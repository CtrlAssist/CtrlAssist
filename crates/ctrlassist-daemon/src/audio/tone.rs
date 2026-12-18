//! The tone `identify` plays, to tell a pad by or to show where a setup
//! sends a virtual pad's sound: two rising notes, made here.
//!
//! It is played into a sink of PipeWire's, a virtual pad's or a pad's
//! sound card's, by a stream on PipeWire's PulseAudio server; or, for a
//! DualSense on Bluetooth, which has no sound card, encoded and given to
//! the pad's feed a block at a time, at the pace the pad plays them. Each
//! tone has a thread of its own, which ends with it.
//!
//! A fed pad plays one tone at a time, each encoded as one sound from its
//! start: two given to it at once would be blocks of two sounds in turn,
//! which it can't play as either. So a tone asked for while another plays
//! takes its place, the one that plays fading out within a block.

use std::collections::HashMap;
use std::ffi::CString;
use std::io;
use std::os::unix::net::UnixStream;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::{Duration, Instant};

use pulseaudio::protocol::{
    ChannelMap, ChannelPosition, Command, CreatePlaybackStreamReply, PlaybackStreamParams,
    ProtocolError, SampleFormat, SampleSpec, SinkInfoList, write_memblock,
};
use tracing::{debug, warn};

use super::carry::{Feed, Server};
use super::felt::{CHANNELS, FRAMES};
use super::heard::Heard;
use super::route;

/// The frames in a second.
const RATE: usize = 48_000;
/// The two notes, in Hz, each for half of the tone.
const NOTES: [f32; 2] = [880.0, 1_174.66];
/// How long the tone is, in frames: 0.35 s.
const LENGTH: usize = RATE * 35 / 100;
/// How long it takes to come in and to go out, in frames, so that
/// neither clicks.
const RAMP: usize = RATE / 100;
/// How loud it is, of full scale: plainly heard from a pad in the hand,
/// and no louder.
const LEVEL: f32 = 0.25;

/// The tone, one sample for each frame.
#[expect(
    clippy::cast_precision_loss,
    clippy::cast_possible_truncation,
    reason = "a frame's number and a sample within full scale, both far inside what a float holds"
)]
pub(super) fn made() -> Vec<i16> {
    (0..LENGTH)
        .map(|at| {
            let note = NOTES[usize::from(at >= LENGTH / 2)];
            let edge = at.min(LENGTH - at).min(RAMP) as f32 / RAMP as f32;
            let turn = std::f32::consts::TAU * note * at as f32 / RATE as f32;
            (edge * LEVEL * f32::from(i16::MAX) * turn.sin()) as i16
        })
        .collect()
}

/// A fed pad's turn at a tone: one plays at a time, and the last asked
/// for is the one that plays.
#[derive(Debug, Default)]
pub(crate) struct Turn {
    /// How many tones were asked for.
    asked: AtomicU64,
    /// Held by the tone that plays, until it has ended or faded out.
    playing: Mutex<()>,
}

/// Each fed pad's turn, by the pad's id.
#[derive(Debug, Default)]
pub(crate) struct Turns(Mutex<HashMap<String, Arc<Turn>>>);

impl Turns {
    /// The turn of the pad `id`.
    pub(crate) fn of(&self, id: &str) -> Arc<Turn> {
        let mut turns = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        Arc::clone(turns.entry(id.to_string()).or_default())
    }
}

/// Where a tone is played.
#[derive(Clone, Debug)]
pub(crate) enum Into {
    /// The sink PipeWire knows by this name: a virtual pad's.
    Sink(String),
    /// The sound card of the pad whose event node this is.
    Card(PathBuf),
    /// A pad that plays what it is fed, at its turn.
    Feed(Feed, Arc<Turn>),
}

/// ALSA's number of the sound card on the USB device the pad at `node` is
/// on, if it is on one that has a card. `sysfs` is where the kernel's
/// devices are.
pub(super) fn card_of(node: &Path, sysfs: &Path) -> Option<u32> {
    let usb = route::usb_device(&sysfs.join("class/input").join(node.file_name()?))?;
    let interfaces = std::fs::read_dir(usb).ok()?;
    interfaces.filter_map(Result::ok).find_map(|interface| {
        let cards = std::fs::read_dir(interface.path().join("sound")).ok()?;
        cards
            .filter_map(Result::ok)
            .find_map(|card| route::card_number(&card.path()))
    })
}

/// Plays `sound`, a sample a frame, into a sink of the server at
/// `socket`: the one named, or the one of the sound card numbered. Ends
/// once the server has played it out.
pub(super) fn into_sink(
    socket: &Path,
    name: Option<&str>,
    card: Option<u32>,
    sound: &[i16],
) -> Result<(), ProtocolError> {
    let mut server = Server::open(UnixStream::connect(socket)?)?;
    let (sink_index, sink_name) = match (name, card) {
        (Some(name), _) => (None, Some(CString::new(name).map_err(io::Error::other)?)),
        (None, Some(card)) => {
            let card = card.to_string();
            let sinks: SinkInfoList = server.answer(&Command::GetSinkInfoList)?;
            let of_card = |sink: &&pulseaudio::protocol::SinkInfo| {
                let number = sink.props.get_bytes(c"alsa.card");
                number.is_some_and(|number| {
                    number.strip_suffix(&[0]).unwrap_or(number) == card.as_bytes()
                })
            };
            let Some(sink) = sinks.iter().find(of_card) else {
                return Err(ProtocolError::Invalid(format!(
                    "no sink is of sound card {card}"
                )));
            };
            (Some(sink.index), None)
        }
        (None, None) => return Err(ProtocolError::Invalid("no sink was named".to_string())),
    };
    let stream: CreatePlaybackStreamReply =
        server.answer(&Command::CreatePlaybackStream(PlaybackStreamParams {
            sample_spec: SampleSpec {
                format: SampleFormat::S16Le,
                channels: 2,
                sample_rate: RATE as u32,
            },
            channel_map: ChannelMap::new([ChannelPosition::FrontLeft, ChannelPosition::FrontRight]),
            sink_index,
            sink_name,
            ..PlaybackStreamParams::default()
        }))?;
    // The same on both sides; a pad's speaker plays one of them.
    let bytes: Vec<u8> = sound
        .iter()
        .flat_map(|sample| [sample.to_le_bytes(), sample.to_le_bytes()].concat())
        .collect();
    for chunk in bytes.chunks(16 * 1024) {
        write_memblock(server.socket.get_mut(), stream.channel, chunk, 0)?;
    }
    server.done(&Command::DrainPlaybackStream(stream.channel))
}

/// Plays `sound` on a pad that is fed: a block at a time, each as the
/// pad's last ends. A feed takes what it is given without waiting and
/// loses what comes faster than its pad plays. It is the `mine`th asked
/// for at `turn`: it waits for the one that plays to end, isn't played
/// if another was asked for meanwhile, and fades out over a block once
/// one is.
#[expect(
    clippy::cast_precision_loss,
    clippy::cast_possible_truncation,
    reason = "a frame's place in a block and a sample made quieter, both far inside what a float holds"
)]
fn into_feed(feed: &Feed, sound: &[i16], turn: &Turn, mine: u64) -> Result<(), &'static str> {
    let _playing = turn.playing.lock().unwrap_or_else(PoisonError::into_inner);
    let passed = || turn.asked.load(Ordering::Acquire) != mine;
    if passed() {
        return Ok(());
    }
    let mut heard = Heard::new()?;
    let block = Duration::from_secs(1) * FRAMES as u32 / RATE as u32;
    let began = Instant::now();
    // Silence after it, for the encoder to play the tone's end out.
    const OUT: usize = 2;
    let blocks = sound.chunks(FRAMES).chain([&[][..]; OUT]);
    // The blocks still to give once it fades: the silence after it.
    let mut left = None;
    for (number, frames) in blocks.enumerate() {
        let mut all = [0i16; FRAMES * CHANNELS];
        let fades = left.is_none() && passed();
        if left.is_none() {
            let sides = all.as_chunks_mut::<CHANNELS>().0.iter_mut();
            for (at, (place, sample)) in sides.zip(frames).enumerate() {
                let sample = if fades {
                    (f32::from(*sample) * (FRAMES - at) as f32 / FRAMES as f32) as i16
                } else {
                    *sample
                };
                (place[0], place[1]) = (sample, sample);
            }
        }
        match &mut left {
            Some(0) => break,
            Some(left) => *left -= 1,
            None if fades => left = Some(OUT),
            None => {}
        }
        if heard.take(&all) {
            let way = feed.pad().way();
            feed.pad().play(&[0; 64], Some((way, &heard.encoded(way)?)));
        }
        let next = began + block * (number as u32 + 1);
        std::thread::sleep(next.saturating_duration_since(Instant::now()));
    }
    Ok(())
}

/// Plays the tone where `into` says, on a thread of its own, and waits
/// for none of it. `socket` is where PipeWire's PulseAudio server listens
/// and `sysfs` where the kernel's devices are. One that can't be played
/// is said in the log.
pub(super) fn play(into: Into, socket: PathBuf, sysfs: PathBuf) -> io::Result<()> {
    // Counted as it is asked for, which is the order the tones are in.
    let mine = match &into {
        Into::Feed(_, turn) => turn.asked.fetch_add(1, Ordering::AcqRel) + 1,
        Into::Sink(_) | Into::Card(_) => 0,
    };
    std::thread::Builder::new()
        .name("tone".into())
        .spawn(move || {
            let sound = made();
            let played = match &into {
                Into::Sink(name) => {
                    into_sink(&socket, Some(name), None, &sound).map_err(|error| error.to_string())
                }
                Into::Card(node) => match card_of(node, &sysfs) {
                    Some(card) => into_sink(&socket, None, Some(card), &sound)
                        .map_err(|error| error.to_string()),
                    None => Err("the pad has no sound card".to_string()),
                },
                Into::Feed(feed, turn) => {
                    into_feed(feed, &sound, turn, mine).map_err(str::to_string)
                }
            };
            match played {
                Ok(()) => debug!(?into, "a tone was played"),
                Err(error) => warn!(?into, error, "a tone couldn't be played"),
            }
        })
        .map(|_| ())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Two notes, the second higher, as long as it says, coming in and
    /// going out from nothing and never louder than its level.
    #[test]
    fn the_tone_is_two_rising_notes_that_neither_click_nor_clip() {
        let tone = made();
        assert_eq!(tone.len(), LENGTH);
        assert_eq!((tone[0], tone[LENGTH - 1].unsigned_abs() < 200), (0, true));
        let peak = tone
            .iter()
            .map(|sample| sample.unsigned_abs())
            .max()
            .unwrap();
        assert!((8_000..=8_192).contains(&peak), "{peak}");
        // How often each half crosses zero upward: its note, over its time.
        let crossings = |half: &[i16]| {
            let rising = |pair: &[i16]| pair[0] < 0 && pair[1] >= 0;
            half.windows(2).filter(|pair| rising(pair)).count()
        };
        let (low, high) = tone.split_at(LENGTH / 2);
        assert!((152..=156).contains(&crossings(low)), "{}", crossings(low));
        assert!(
            (203..=207).contains(&crossings(high)),
            "{}",
            crossings(high)
        );
    }

    /// A pad that notes which thread gave it each block it was played.
    struct Noted(Arc<Mutex<Vec<std::thread::ThreadId>>>);

    impl super::super::Plays for Noted {
        fn way(&self) -> ctrlassist_device::Way {
            ctrlassist_device::Way::Speaker
        }

        fn play(&self, _: &[i8; 64], heard: Option<(ctrlassist_device::Way, &[u8; 200])>) {
            if heard.is_some() {
                self.0.lock().unwrap().push(std::thread::current().id());
            }
        }
    }

    /// A fed pad plays one tone at a time. One asked for while another
    /// plays takes its place: the one playing ends early, none of its
    /// blocks coming after the next one's first, and one that another
    /// was asked for after before it began isn't played at all.
    #[test]
    fn a_tone_asked_for_while_another_plays_takes_its_place() {
        let blocks = Arc::new(Mutex::new(Vec::new()));
        let feed = Feed::new(Noted(Arc::clone(&blocks)));
        let turns = Turns::default();
        let turn = turns.of("pad");
        assert!(Arc::ptr_eq(&turn, &turns.of("pad")));
        assert!(!Arc::ptr_eq(&turn, &turns.of("another")));
        let tone = |mine| {
            let (feed, turn) = (feed.clone(), Arc::clone(&turn));
            std::thread::spawn(move || into_feed(&feed, &made(), &turn, mine).unwrap())
        };
        turn.asked.store(1, Ordering::Release);
        let first = tone(1);
        while blocks.lock().unwrap().len() < 5 {
            std::thread::yield_now();
        }
        // Two more asked for, the last before the one between began.
        turn.asked.store(3, Ordering::Release);
        let passed_over = tone(2);
        let last = tone(3);
        let (first, passed_over, last) = (first.thread().id(), passed_over, last);
        let last_id = last.thread().id();
        passed_over.join().unwrap();
        last.join().unwrap();

        let blocks = blocks.lock().unwrap();
        let whole = LENGTH.div_ceil(FRAMES);
        let of = |id| blocks.iter().filter(|by| **by == id).count();
        assert_eq!(of(first) + of(last_id), blocks.len());
        assert!((5..whole).contains(&of(first)), "{} blocks", of(first));
        assert!(of(last_id) >= whole, "{} blocks", of(last_id));
        let began = blocks.iter().position(|by| *by == last_id).unwrap();
        assert!(blocks[began..].iter().all(|by| *by == last_id));
    }

    /// A pad's card is the one on the USB device its event node is on;
    /// a pad on a device with none, or on no USB device, has none.
    #[test]
    fn a_pad_s_sound_card_is_the_one_on_its_usb_device() {
        let dir = tempfile::tempdir().unwrap();
        let sysfs = std::fs::canonicalize(dir.path()).unwrap();
        let input = sysfs.join("class/input");
        std::fs::create_dir_all(&input).unwrap();
        let pad = |port: u32, event: &str| {
            let usb = sysfs.join(format!("devices/usb1/1-{port}"));
            let node = usb.join(format!("1-{port}:1.3/input/input5/{event}"));
            std::fs::create_dir_all(&node).unwrap();
            std::fs::write(usb.join("devnum"), "5\n").unwrap();
            std::os::unix::fs::symlink(&node, input.join(event)).unwrap();
            usb
        };
        let with = pad(1, "event8");
        std::fs::create_dir_all(with.join("1-1:1.0/sound/card7/pcmC7D0p")).unwrap();
        pad(2, "event9");
        let card = |event: &str| card_of(&Path::new("/dev/input").join(event), &sysfs);
        assert_eq!(card("event8"), Some(7));
        assert_eq!(card("event9"), None);
        assert_eq!(card("event10"), None);
    }
}
