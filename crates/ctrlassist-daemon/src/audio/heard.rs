//! What a pad's speaker or headphones are to play, from what a game plays
//! its virtual pad: the front pair, encoded as a DualSense on Bluetooth
//! takes it.

use ctrlassist_device::Way;
use opus_rs::{Application, OpusEncoder};

use super::felt::{CHANNELS, FRAMES};

/// How many frames the pad plays for each [`FRAMES`] of the sound. It
/// plays them slower than the 48 kHz they are encoded at, so that both
/// last as long.
const PLAYED: usize = 480;
/// How far the two are apart: of every 16 frames, 15 are played.
const STEP: usize = 16;
const PHASES: usize = 15;
/// The length of the filter between them.
const TAPS: usize = 32;
/// The length of the pad's frame of Opus.
const ENCODED: usize = 200;

/// Encodes a sound for a pad, block after block.
pub(super) struct Heard {
    phases: Box<[[f32; TAPS]; PHASES]>,
    /// The end of the last block and then this one, for each side.
    sides: [Box<[f32; TAPS + FRAMES]>; 2],
    /// One for each way, what each is given being its own.
    speaker: OpusEncoder,
    headphones: OpusEncoder,
}

fn encoder() -> Result<OpusEncoder, &'static str> {
    let mut encoder = OpusEncoder::new(48_000, 2, Application::RestrictedLowDelay)?;
    encoder.bitrate_bps = 160_000;
    encoder.use_cbr = true;
    encoder.complexity = 0;
    Ok(encoder)
}

impl Heard {
    pub(super) fn new() -> Result<Self, &'static str> {
        // Windowed sincs that pass up to some 20 kHz, each a fifteenth of
        // a frame on from the last.
        let phases = std::array::from_fn(|phase| {
            let middle = (TAPS / 2 - 1) as f32 + phase as f32 / PHASES as f32;
            let mut taps: [f32; TAPS] = std::array::from_fn(|at| {
                let from_middle = at as f32 - middle;
                let angle = std::f32::consts::TAU * 20_000.0 / 48_000.0 * from_middle;
                let sinc = if angle == 0.0 {
                    1.0
                } else {
                    angle.sin() / angle
                };
                let round = std::f32::consts::TAU * from_middle / TAPS as f32;
                sinc * (0.5 + 0.5 * round.cos()).max(0.0)
            });
            let sum: f32 = taps.iter().sum();
            for tap in &mut taps {
                *tap /= sum;
            }
            taps
        });
        Ok(Self {
            phases: Box::new(phases),
            sides: std::array::from_fn(|_| Box::new([0.0; TAPS + FRAMES])),
            speaker: encoder()?,
            headphones: encoder()?,
        })
    }

    /// Takes in the next [`FRAMES`] of sound, each frame its [`CHANNELS`]
    /// in order. Says whether there is anything to hear.
    pub(super) fn take(&mut self, sound: &[i16]) -> bool {
        for (side, line) in self.sides.iter_mut().enumerate() {
            line.copy_within(FRAMES.., 0);
            let front = sound.iter().skip(side).step_by(CHANNELS);
            let front = front.copied().chain(std::iter::repeat(0));
            for (place, sample) in line.iter_mut().skip(TAPS).zip(front) {
                *place = f32::from(sample) / 32_768.0;
            }
        }
        self.sides
            .iter()
            .any(|line| line.iter().any(|at| *at != 0.0))
    }

    /// What was taken in last as the pad plays it, its two sides in turn.
    fn played(&self) -> [f32; 2 * PLAYED] {
        let mut played = [0.0; 2 * PLAYED];
        for (side, line) in self.sides.iter().enumerate() {
            let out = played.iter_mut().skip(side).step_by(2);
            for (frame, place) in out.enumerate() {
                let (from, phase) = (frame * STEP / PHASES, frame * STEP % PHASES);
                let taps = self.phases.iter().skip(phase).take(1).flatten();
                let heard = line.iter().skip(from);
                *place = heard.zip(taps).map(|(sample, tap)| sample * tap).sum();
            }
        }
        played
    }

    /// One frame of what was taken in last, for a pad that plays it by
    /// `way`. The speaker plays one channel of the two, so both of its are
    /// the two together: nothing of a sound is lost there.
    pub(super) fn encoded(&mut self, way: Way) -> Result<[u8; ENCODED], &'static str> {
        let mut played = self.played();
        let encoder = match way {
            Way::Headphones => &mut self.headphones,
            Way::Speaker => {
                for pair in played.as_chunks_mut::<2>().0 {
                    *pair = [f32::midpoint(pair[0], pair[1]); 2];
                }
                &mut self.speaker
            }
        };
        let mut encoded = [0; 2 * ENCODED];
        let length = encoder.encode(&played, PLAYED, &mut encoded)?;
        match encoded.first_chunk::<ENCODED>() {
            Some(frame) if length == ENCODED => Ok(*frame),
            _ => Err("a frame of another length than the pad takes"),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use opus_rs::OpusDecoder;

    /// A tone of 440 Hz on the channels `on`, encoded for `way` and decoded
    /// again: the loudest of each side, and how often the left crosses
    /// zero upward, over 20 blocks once the encoder has settled.
    fn heard(on: &[usize], way: Way) -> ([f32; 2], usize) {
        let mut heard = Heard::new().unwrap();
        let mut decoder = OpusDecoder::new(48_000, 2).unwrap();
        let (mut peaks, mut turns, mut last) = ([0f32; 2], 0, 0.0);
        for block in 0..24 {
            let mut sound = [0i16; FRAMES * CHANNELS];
            for (frame, samples) in sound.as_chunks_mut::<CHANNELS>().0.iter_mut().enumerate() {
                let at = (block * FRAMES + frame) as f32 / 48_000.0;
                for channel in on {
                    samples[*channel] =
                        ((std::f32::consts::TAU * 440.0 * at).sin() * 16_384.0) as i16;
                }
            }
            assert!(heard.take(&sound));
            let frame = heard.encoded(way).unwrap();
            assert_eq!(frame[0], 0xf4, "CELT, 10 ms, two channels");
            let mut decoded = [0f32; 2 * PLAYED];
            assert_eq!(
                decoder.decode(&frame, PLAYED, &mut decoded).unwrap(),
                PLAYED
            );
            if block < 4 {
                continue;
            }
            for pair in decoded.as_chunks::<2>().0 {
                for (peak, sample) in peaks.iter_mut().zip(pair) {
                    *peak = peak.max(sample.abs());
                }
                turns += usize::from(last < 0.0 && pair[0] >= 0.0);
                last = pair[0];
            }
        }
        (peaks, turns)
    }

    fn near(peaks: [f32; 2], wanted: [f32; 2]) -> bool {
        peaks
            .iter()
            .zip(wanted)
            .all(|(peak, wanted)| (peak - wanted).abs() < 0.04)
    }

    /// Both ears have their own side, at the strength and, in as many
    /// blocks, the number of turns it was played with.
    #[test]
    fn headphones_have_each_side_as_it_was_played() {
        let (peaks, turns) = heard(&[0], Way::Headphones);
        assert!(near(peaks, [0.5, 0.0]), "{peaks:?}");
        // 440 Hz for 20 blocks of 10.67 ms.
        assert!((93..=95).contains(&turns), "{turns}");
        let (peaks, _) = heard(&[1], Way::Headphones);
        assert!(near(peaks, [0.0, 0.5]), "{peaks:?}");
    }

    #[test]
    fn the_speaker_has_the_two_sides_together() {
        for (on, strength) in [(&[0][..], 0.25), (&[1], 0.25), (&[0, 1], 0.5)] {
            let (peaks, _) = heard(on, Way::Speaker);
            assert!(near(peaks, [strength; 2]), "{on:?}: {peaks:?}");
        }
    }

    /// Whatever a game plays is encoded, in the pad's one length: noise,
    /// the loudest there is, clicks, and what changes from one to another.
    #[test]
    fn no_sound_is_refused_by_the_encoder() {
        let mut heard = Heard::new().unwrap();
        // A plain generator of numbers, the same at each run.
        let mut noise = 1u32;
        let mut next = move || {
            noise ^= noise << 13;
            noise ^= noise >> 17;
            noise ^= noise << 5;
            noise
        };
        for block in 0..600 {
            let mut sound = [0i16; FRAMES * CHANNELS];
            for (at, sample) in sound.iter_mut().enumerate() {
                *sample = match (block / 7) % 6 {
                    0 => next() as i16,
                    1 if (at / 40) % 2 == 0 => i16::MAX,
                    1 => i16::MIN,
                    2 if next() % 900 == 0 => i16::MIN,
                    3 => i16::MAX,
                    4 => (next() % 3) as i16 - 1,
                    _ => 0,
                };
            }
            heard.take(&sound);
            for way in [Way::Speaker, Way::Headphones] {
                let frame = heard.encoded(way).unwrap();
                assert_eq!(frame[0], 0xf4, "block {block}");
            }
        }
    }

    /// What is only felt is nothing to hear, and the end of a sound is
    /// heard out.
    #[test]
    fn silence_is_nothing_to_hear() {
        let mut heard = Heard::new().unwrap();
        let mut felt = [0i16; FRAMES * CHANNELS];
        for samples in felt.as_chunks_mut::<CHANNELS>().0 {
            (samples[2], samples[3]) = (9_000, 9_000);
        }
        assert!(!heard.take(&felt));
        assert!(heard.take(&[100; FRAMES * CHANNELS]));
        assert!(heard.take(&felt));
        assert!(!heard.take(&felt));
        assert!(!heard.take(&[]));
    }
}
