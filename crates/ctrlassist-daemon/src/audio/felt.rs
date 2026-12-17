//! What a pad's actuators are to play, from what a game plays its virtual
//! pad: the rear pair of a sound at 48 kHz brought to the 3 kHz a
//! DualSense on Bluetooth takes, eight bits a sample.

/// How many frames at 48 kHz one report to the pad stands for.
pub(super) const FRAMES: usize = 512;
/// The channels of a virtual pad's sink: the front pair and the rear.
pub(super) const CHANNELS: usize = 4;
/// How many of those frames become one of the pad's.
const RATIO: usize = 16;
/// The length of the filter that takes away what 3 kHz can't hold, which
/// would come back as a tone of another pitch.
const TAPS: usize = 8 * RATIO;

/// Brings a sound to the actuators' rate, block after block.
pub(super) struct Felt {
    taps: [f32; TAPS],
    /// The end of the last block and then this one, for each side.
    sides: [Box<[f32; TAPS + FRAMES]>; 2],
}

impl Felt {
    pub(super) fn new() -> Self {
        // A windowed sinc that passes up to some 1.2 kHz, past what an
        // actuator gives and hands feel, and by 1.8 kHz passes nothing.
        let middle = (TAPS - 1) as f32 / 2.0;
        let mut taps = std::array::from_fn(|at| {
            let from_middle = (at as f32 - middle) * std::f32::consts::PI * 2.0 * 1200.0 / 48_000.0;
            let sinc = if from_middle == 0.0 {
                1.0
            } else {
                from_middle.sin() / from_middle
            };
            let round = std::f32::consts::TAU * at as f32 / (TAPS - 1) as f32;
            sinc * (0.42 - 0.5 * round.cos() + 0.08 * (2.0 * round).cos())
        });
        let sum: f32 = taps.iter().sum();
        for tap in &mut taps {
            *tap /= sum;
        }
        Self {
            taps,
            sides: std::array::from_fn(|_| Box::new([0.0; TAPS + FRAMES])),
        }
    }

    /// One report's worth, the left's sample and then the right's, from
    /// the next [`FRAMES`] of sound, each frame its [`CHANNELS`] in order.
    /// What is missing is silence.
    pub(super) fn next(&mut self, sound: &[i16]) -> [i8; 2 * FRAMES / RATIO] {
        let mut felt = [0; 2 * FRAMES / RATIO];
        for (side, line) in self.sides.iter_mut().enumerate() {
            line.copy_within(FRAMES.., 0);
            let rear = sound.iter().skip(2 + side).step_by(CHANNELS);
            let rear = rear.copied().chain(std::iter::repeat(0));
            for (place, sample) in line.iter_mut().skip(TAPS).zip(rear) {
                *place = f32::from(sample) / 32_768.0;
            }
            let out = felt.iter_mut().skip(side).step_by(2);
            // Each is of the filter's length up to and with its last frame.
            let ends = line.windows(TAPS).skip(RATIO).step_by(RATIO);
            for (place, heard) in out.zip(ends) {
                let sum: f32 = heard.iter().zip(&self.taps).map(|(a, b)| a * b).sum();
                *place = (sum * 127.0).round().clamp(-127.0, 127.0) as i8;
            }
        }
        felt
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A tone of `hz` at half scale on `channel`, after the filter has
    /// filled, as 10 blocks' worth of each side.
    fn played(hz: f32, channel: usize) -> [Vec<i8>; 2] {
        let mut felt = Felt::new();
        let mut sides = [Vec::new(), Vec::new()];
        for block in 0..11 {
            let mut sound = [0i16; FRAMES * CHANNELS];
            for (frame, samples) in sound.as_chunks_mut::<CHANNELS>().0.iter_mut().enumerate() {
                let at = (block * FRAMES + frame) as f32 / 48_000.0;
                samples[channel] = ((std::f32::consts::TAU * hz * at).sin() * 16_384.0) as i16;
            }
            for pair in felt
                .next(&sound)
                .as_chunks::<2>()
                .0
                .iter()
                .skip(if block == 0 { 32 } else { 0 })
            {
                sides[0].push(pair[0]);
                sides[1].push(pair[1]);
            }
        }
        sides
    }

    fn peak(samples: &[i8]) -> u8 {
        samples
            .iter()
            .map(|sample| sample.unsigned_abs())
            .max()
            .unwrap()
    }

    /// Each rear channel is its own actuator's, at the strength and the
    /// pitch it was played, and the front pair is neither's.
    #[test]
    fn the_rear_pair_is_felt_as_it_was_played() {
        let [left, right] = played(150.0, 2);
        assert!((60..=64).contains(&peak(&left)), "{}", peak(&left));
        assert_eq!(peak(&right), 0);
        let turns = left.windows(2).filter(|pair| pair[0] < 0 && pair[1] >= 0);
        // 150 Hz for 10 blocks of 10.67 ms.
        assert!((15..=17).contains(&turns.count()));
        let [left, right] = played(150.0, 3);
        assert_eq!(peak(&left), 0);
        assert!((60..=64).contains(&peak(&right)));
        for front in [0, 1] {
            assert_eq!(played(150.0, front).map(|side| peak(&side)), [0, 0]);
        }
    }

    /// Above what 3 kHz holds nothing is left, and not a lower tone.
    #[test]
    fn what_the_actuators_can_t_play_is_gone() {
        for hz in [2_000.0, 2_900.0, 6_000.0, 12_000.0] {
            assert!(peak(&played(hz, 2)[0]) <= 1, "{hz} Hz");
        }
    }

    #[test]
    fn the_loudest_is_held_to_what_a_sample_holds_and_a_short_block_ends_in_silence() {
        let mut felt = Felt::new();
        felt.next(&[i16::MIN; FRAMES * CHANNELS]);
        assert_eq!(felt.next(&[i16::MIN; FRAMES * CHANNELS]), [-127; 64]);
        felt.next(&[]);
        assert_eq!(felt.next(&[]), [0; 64]);
    }
}
