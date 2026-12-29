//! The reports that carry sound to a DualSense over Bluetooth, where it
//! has no sound card: what its actuators play, and what its speaker or the
//! headphones plugged into it do.
//!
//! Sony has published nothing of these, and the kernel's driver writes
//! none. The layouts are DS5Dongle's (<https://github.com/awalol/DS5Dongle>,
//! MIT), each written to a real pad and felt or heard. Both carry the
//! pad's actuators; the longer carries one frame of Opus beside them.
//! Each stands for 512 samples at 48 kHz, so a pad is sent one about every
//! 10.7 ms.

#![warn(
    clippy::indexing_slicing,
    clippy::arithmetic_side_effects,
    clippy::cast_possible_truncation
)]

use crate::dualsense::crc32;

/// What the actuators play in one report: 32 frames at 3 kHz, the left
/// actuator's sample and then the right's.
pub(crate) type Felt = [i8; 64];
/// What the speaker or the headphones play in one: 10 ms of Opus, two
/// channels at 48 kHz, CELT alone at a constant 160 kbit/s.
pub(crate) type Heard = [u8; 200];

/// The report that carries what is felt alone, and its size.
const FELT_REPORT: u8 = 0x32;
pub(crate) const FELT_SIZE: usize = 142;
/// The report that carries what is heard too, and its size.
const HEARD_REPORT: u8 = 0x36;
pub(crate) const HEARD_SIZE: usize = 398;

/// What begins each block of a report: the settings, what is felt, and
/// what is heard by either way out of the pad.
const SETTINGS: u8 = 0x91;
const FELT: u8 = 0x92;
const SPEAKER: u8 = 0x93;
const HEADPHONES: u8 = 0x96;

/// The seed of an output report's checksum.
const SEED: u8 = 0xa2;

/// Where a DualSense on Bluetooth plays what is heard. The pad goes by this
/// and not by what is plugged into it.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Way {
    /// Its speaker, which plays the right channel.
    Speaker,
    /// The headphones plugged into it, which play both.
    Headphones,
}

/// Where what a DualSense on Bluetooth feels comes from, when a game
/// writes its own haptics to the virtual pad in front of it and a setup's
/// sound has some for it too, from the rear pair of the virtual pad's sink.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum HapticsSource {
    /// The game's own while it writes them, and the sound otherwise.
    #[default]
    Auto,
    /// The game's alone.
    Game,
    /// The sound's alone.
    Sound,
    /// The two summed.
    Both,
}

impl HapticsSource {
    /// Every one, in the order of their numbers.
    const ALL: [Self; 4] = [Self::Auto, Self::Game, Self::Sound, Self::Both];

    pub(crate) fn number(self) -> u8 {
        match self {
            Self::Auto => 0,
            Self::Game => 1,
            Self::Sound => 2,
            Self::Both => 3,
        }
    }

    pub(crate) fn of_number(number: u8) -> Self {
        Self::ALL
            .into_iter()
            .find(|source| source.number() == number)
            .unwrap_or_default()
    }

    /// What is felt for one block of the sound's, `sound`, with the game's
    /// block that waited for it, if one did. `game_writing` says the game
    /// has been writing its own lately, which keeps the sound off the
    /// actuators for [`Auto`](Self::Auto) though no block of the game's
    /// waited for this one.
    pub(crate) fn felt(self, sound: &Felt, game: Option<&Felt>, game_writing: bool) -> Felt {
        let silence = [0; 64];
        match self {
            Self::Sound => *sound,
            Self::Game => *game.unwrap_or(&silence),
            Self::Auto => match game {
                Some(game) => *game,
                None if game_writing => silence,
                None => *sound,
            },
            Self::Both => {
                let game = game.unwrap_or(&silence);
                std::array::from_fn(|at| {
                    sound
                        .get(at)
                        .copied()
                        .unwrap_or(0)
                        .saturating_add(game.get(at).copied().unwrap_or(0))
                })
            }
        }
    }
}

/// One report's worth: what is felt, and what is heard, if anything is.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Block {
    pub(crate) felt: Felt,
    pub(crate) heard: Option<(Way, Heard)>,
}

/// Numbers the reports of one pad's sound, which the pad counts through
/// both kinds.
#[derive(Default, Debug)]
pub(crate) struct Sound {
    /// How many have been made. The pad is told the lowest four bits of it
    /// in one place and eight in another.
    made: u8,
}

/// Puts `bytes` in `report` from `at` on.
fn put(report: &mut [u8], at: usize, bytes: impl IntoIterator<Item = u8>) {
    for (place, byte) in report.iter_mut().skip(at).zip(bytes) {
        *place = byte;
    }
}

/// Ends `report` in the checksum of the rest of it.
fn seal<const SIZE: usize>(mut report: [u8; SIZE]) -> [u8; SIZE] {
    if let Some((rest, end)) = report.split_last_chunk_mut::<4>() {
        *end = crc32(SEED, rest).to_le_bytes();
    }
    report
}

impl Sound {
    /// The next report's number, as its second byte has it and as its
    /// settings do.
    fn next(&mut self) -> (u8, u8) {
        let made = self.made;
        self.made = made.wrapping_add(1);
        ((made & 0x0f) << 4, made)
    }

    /// A report of what is felt alone, which takes no encoder. It leaves
    /// the pad's microphone off, as [`heard`](Self::heard) does: the
    /// lowest bit of the byte after each settings block's length.
    pub(crate) fn felt(&mut self, felt: &Felt) -> [u8; FELT_SIZE] {
        let (sequence, count) = self.next();
        let mut report = [0; FELT_SIZE];
        // The settings are a mask, the pad's buffer length twice and the
        // count.
        let head = [FELT_REPORT, sequence, SETTINGS, 4, 0x66, 64, 64, count];
        put(&mut report, 0, head);
        put(&mut report, 8, [FELT, 64]);
        put(
            &mut report,
            10,
            felt.iter().map(|sample| sample.cast_unsigned()),
        );
        seal(report)
    }

    /// A report of what is felt and what is heard, the latter by `way`.
    pub(crate) fn heard(&mut self, felt: &Felt, way: Way, heard: &Heard) -> [u8; HEARD_SIZE] {
        let (sequence, count) = self.next();
        let mut report = [0; HEARD_SIZE];
        // The settings are a mask, five lengths, of which the last two are
        // the pad's buffer's and the rest do nothing known, and the count.
        put(&mut report, 0, [HEARD_REPORT, sequence, SETTINGS, 7, 0xfe]);
        put(&mut report, 5, [48, 48, 48, 48, 48, count]);
        put(&mut report, 11, [FELT, 64]);
        put(
            &mut report,
            13,
            felt.iter().map(|sample| sample.cast_unsigned()),
        );
        let block = match way {
            Way::Speaker => SPEAKER,
            Way::Headphones => HEADPHONES,
        };
        put(&mut report, 77, [block, 200]);
        put(&mut report, 79, heard.iter().copied());
        seal(report)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Every byte of `report` that isn't 0, by its place.
    fn set(report: &[u8]) -> Vec<(usize, u8)> {
        let bytes = report.iter().copied().enumerate();
        bytes.filter(|(_, byte)| *byte != 0).collect()
    }

    /// The checksum is as `cksum -a crc32b` has it of the same bytes.
    #[test]
    fn what_is_felt_goes_in_a_report_of_its_own() {
        let mut sound = Sound { made: 5 };
        let mut felt = [0; 64];
        (felt[0], felt[63]) = (1, -1);
        let report = sound.felt(&felt);
        let head = [
            (0, 0x32),
            (1, 0x50),
            (2, 0x91),
            (3, 4),
            (4, 0x66),
            (5, 64),
            (6, 64),
            (7, 5),
            (8, 0x92),
            (9, 64),
        ];
        let body = [(10, 1), (73, 0xff)];
        let end = [(138, 0xb2), (139, 0x9a), (140, 0x4e), (141, 0x95)];
        assert_eq!(set(&report), [&head[..], &body, &end].concat());
    }

    #[test]
    fn what_is_heard_goes_with_what_is_felt() {
        let mut heard = [0; 200];
        (heard[0], heard[199]) = (0xf4, 9);
        let report = Sound::default().heard(&[0; 64], Way::Speaker, &heard);
        let head = [(0, 0x36), (2, 0x91), (3, 7), (4, 0xfe)];
        let lengths = [(5, 48), (6, 48), (7, 48), (8, 48), (9, 48)];
        let blocks = [(11, 0x92), (12, 64), (77, 0x93), (78, 200)];
        let frame = [(79, 0xf4), (278, 9)];
        let end = [(394, 0x49), (395, 0x89), (396, 0xd0), (397, 0x8a)];
        let all = [&head[..], &lengths, &blocks, &frame, &end].concat();
        assert_eq!(set(&report), all);

        // The headphones have a block of their own, and the actuators the
        // same place whichever it is.
        let mut felt = [0; 64];
        (felt[0], felt[63]) = (-128, 127);
        let report = Sound::default().heard(&felt, Way::Headphones, &heard);
        assert_eq!((report[77], report[13], report[76]), (0x96, 0x80, 0x7f));
    }

    /// Both kinds are counted as one, by four bits and by eight.
    #[test]
    fn the_reports_of_a_pad_are_counted_together() {
        let mut sound = Sound::default();
        let mut counts = Vec::new();
        for _ in 0..129 {
            let felt = sound.felt(&[0; 64]);
            counts.push((felt[1], felt[7]));
            let heard = sound.heard(&[0; 64], Way::Speaker, &[0; 200]);
            counts.push((heard[1], heard[10]));
        }
        assert_eq!(counts[..3], [(0x00, 0), (0x10, 1), (0x20, 2)]);
        assert_eq!(counts[15..17], [(0xf0, 15), (0x00, 16)]);
        assert_eq!(counts[255..], [(0xf0, 255), (0x00, 0), (0x10, 1)]);
    }

    /// The microphone's stream has the kernel's driver read the pad's
    /// voice as its buttons, so nothing here may switch it on.
    #[test]
    fn no_report_switches_the_microphone_on() {
        let mut sound = Sound::default();
        assert_eq!(sound.felt(&[-1; 64])[4] & 1, 0);
        let heard = sound.heard(&[-1; 64], Way::Headphones, &[0xff; 200]);
        assert_eq!(heard[4] & 1, 0);
    }
}
