//! Turning up a pad's sound card, whose own volume nothing else sets.
//!
//! A DualSense's sound card comes up with its volume at its lowest, 100 dB
//! down, each time the pad is plugged in, and headphones in the pad are
//! silent at that; its speaker doesn't go by it. ALSA's use case for the
//! pad names no volume, so PipeWire takes the card to have none and leaves
//! it there.

#![expect(
    unsafe_code,
    reason = "the sound card's control requests have no safe wrapper in the crates used here"
)]
#![warn(
    clippy::indexing_slicing,
    clippy::arithmetic_side_effects,
    clippy::cast_possible_truncation
)]

use std::fs::{File, OpenOptions};
use std::io;
use std::os::fd::AsRawFd;

/// The volume of what a USB sound card plays, as its driver names it.
const PLAYBACK_VOLUME: &[u8] = b"PCM Playback Volume";
/// `SNDRV_CTL_ELEM_IFACE_MIXER` and `SNDRV_CTL_ELEM_TYPE_INTEGER`.
const MIXER: i32 = 2;
const INTEGER: i32 = 2;
/// How many whole numbers one control can hold.
const VALUES: usize = 128;

/// `struct snd_ctl_elem_id`, from sound/asound.h. With the number at 0 a
/// control is found by the rest.
#[repr(C)]
#[derive(Clone, Copy)]
struct Id {
    number: u32,
    interface: i32,
    device: u32,
    subdevice: u32,
    name: [u8; 44],
    index: u32,
}

/// `struct snd_ctl_elem_info`, of a control that holds whole numbers: its
/// union's room is 128 bytes.
#[repr(C)]
struct Info {
    id: Id,
    kind: i32,
    access: u32,
    count: u32,
    owner: i32,
    min: libc::c_long,
    max: libc::c_long,
    step: libc::c_long,
    rest: [u8; 128 - 3 * size_of::<libc::c_long>()],
    reserved: [u8; 64],
}

/// `struct snd_ctl_elem_value`, the same.
#[repr(C)]
struct Value {
    id: Id,
    indirect: u32,
    value: [libc::c_long; VALUES],
    reserved: [u8; 128],
}

/// A control request number, as linux/ioctl.h builds one that is read and
/// written.
const fn request(number: u64, size: usize) -> u64 {
    (3 << 30) | ((size as u64) << 16) | ((b'U' as u64) << 8) | number
}

const INFO: u64 = request(0x11, size_of::<Info>());
const READ: u64 = request(0x12, size_of::<Value>());
const WRITE: u64 = request(0x13, size_of::<Value>());

fn checked(result: libc::c_int) -> io::Result<()> {
    if result < 0 {
        return Err(io::Error::last_os_error());
    }
    Ok(())
}

fn volume() -> Id {
    let mut name = [0; 44];
    for (at, byte) in name.iter_mut().zip(PLAYBACK_VOLUME) {
        *at = *byte;
    }
    Id {
        number: 0,
        interface: MIXER,
        device: 0,
        subdevice: 0,
        name,
        index: 0,
    }
}

/// A sound card's controls: the kernel's, or a test's.
trait Controls {
    /// What the control `id` is.
    fn info(&self, id: Id) -> io::Result<Info>;
    /// Reads what the control `value` names is at into it.
    fn read(&self, value: &mut Value) -> io::Result<()>;
    /// Sets the control `value` names to it.
    fn write(&self, value: &mut Value) -> io::Result<()>;
}

impl Controls for File {
    fn info(&self, id: Id) -> io::Result<Info> {
        let mut info = Info {
            id,
            kind: 0,
            access: 0,
            count: 0,
            owner: 0,
            min: 0,
            max: 0,
            step: 0,
            rest: [0; _],
            reserved: [0; 64],
        };
        // SAFETY: SNDRV_CTL_IOCTL_ELEM_INFO reads the id and writes one
        // `snd_ctl_elem_info` through the pointer, which is to one that
        // lives for the length of the call.
        let result = unsafe { libc::ioctl(self.as_raw_fd(), INFO as _, &raw mut info) };
        checked(result)?;
        Ok(info)
    }

    fn read(&self, value: &mut Value) -> io::Result<()> {
        // SAFETY: SNDRV_CTL_IOCTL_ELEM_READ reads the id and writes one
        // `snd_ctl_elem_value` through the pointer, which is to one that
        // lives for the length of the call.
        let result = unsafe { libc::ioctl(self.as_raw_fd(), READ as _, &raw mut *value) };
        checked(result)
    }

    fn write(&self, value: &mut Value) -> io::Result<()> {
        // SAFETY: SNDRV_CTL_IOCTL_ELEM_WRITE reads one
        // `snd_ctl_elem_value` through the pointer, and may write it back,
        // which is to one that lives for the length of the call.
        let result = unsafe { libc::ioctl(self.as_raw_fd(), WRITE as _, &raw mut *value) };
        checked(result)
    }
}

/// Turns the sound card numbered `card` all the way up if its playback
/// volume is all the way down, and leaves it as it is otherwise: anyone
/// who has set it has it as they want it. Returns whether it was turned
/// up.
///
/// # Errors
///
/// Fails if the card's controls can't be opened, read or set, and not for
/// a card that has no such volume.
pub fn turn_up(card: u32) -> io::Result<bool> {
    let control = OpenOptions::new()
        .read(true)
        .write(true)
        .open(format!("/dev/snd/controlC{card}"))?;
    turn_up_by(&control)
}

/// [`turn_up`], by the card's controls.
fn turn_up_by(control: &impl Controls) -> io::Result<bool> {
    let info = match control.info(volume()) {
        Ok(info) => info,
        Err(error) if error.raw_os_error() == Some(libc::ENOENT) => return Ok(false),
        Err(error) => return Err(error),
    };
    let count = usize::try_from(info.count).unwrap_or(VALUES).min(VALUES);
    if info.kind != INTEGER || info.min >= info.max || count == 0 {
        return Ok(false);
    }
    let mut value = Value {
        id: info.id,
        indirect: 0,
        value: [0; VALUES],
        reserved: [0; 128],
    };
    control.read(&mut value)?;
    if value.value.iter().take(count).any(|at| *at > info.min) {
        return Ok(false);
    }
    for at in value.value.iter_mut().take(count) {
        *at = info.max;
    }
    control.write(&mut value)?;
    Ok(true)
}

#[cfg(test)]
mod tests {
    use std::cell::RefCell;

    use super::*;

    /// A card with one control, as its driver describes it, and what that
    /// is at.
    struct Card {
        kind: i32,
        range: (libc::c_long, libc::c_long),
        at: RefCell<Vec<libc::c_long>>,
        /// The request it refuses, and the error it refuses it with.
        refuses: Option<(u64, i32)>,
    }

    /// A DualSense's: four channels, from 0 to 100.
    fn dualsense(at: [libc::c_long; 4]) -> Card {
        Card {
            kind: INTEGER,
            range: (0, 100),
            at: RefCell::new(at.to_vec()),
            refuses: None,
        }
    }

    impl Card {
        fn asked(&self, request: u64, id: &Id) -> io::Result<()> {
            assert_eq!(id.interface, MIXER);
            assert!(id.name.starts_with(b"PCM Playback Volume\0"));
            match self.refuses {
                Some((refused, error)) if refused == request => {
                    Err(io::Error::from_raw_os_error(error))
                }
                _ => Ok(()),
            }
        }
    }

    impl Controls for Card {
        fn info(&self, id: Id) -> io::Result<Info> {
            self.asked(INFO, &id)?;
            Ok(Info {
                // The kernel answers with the control's own number.
                id: Id { number: 7, ..id },
                kind: self.kind,
                access: 0,
                count: u32::try_from(self.at.borrow().len()).unwrap(),
                owner: 0,
                min: self.range.0,
                max: self.range.1,
                step: 0,
                rest: [0; _],
                reserved: [0; 64],
            })
        }

        fn read(&self, value: &mut Value) -> io::Result<()> {
            self.asked(READ, &value.id)?;
            assert_eq!(value.id.number, 7);
            let at = self.at.borrow();
            value.value[..at.len()].copy_from_slice(&at);
            Ok(())
        }

        fn write(&self, value: &mut Value) -> io::Result<()> {
            self.asked(WRITE, &value.id)?;
            assert_eq!(value.id.number, 7);
            let mut at = self.at.borrow_mut();
            let (set, rest) = value.value.split_at(at.len());
            assert!(rest.iter().all(|at| *at == 0), "channels it hasn't");
            at.copy_from_slice(set);
            Ok(())
        }
    }

    #[test]
    fn a_card_all_the_way_down_is_turned_all_the_way_up_once() {
        let card = dualsense([0; 4]);
        assert!(turn_up_by(&card).unwrap());
        assert_eq!(*card.at.borrow(), [100; 4]);
        assert!(!turn_up_by(&card).unwrap(), "it is up already");

        // The lowest is the card's own, which needn't be 0.
        let mut card = dualsense([-20; 4]);
        card.range = (-20, 5);
        assert!(turn_up_by(&card).unwrap());
        assert_eq!(*card.at.borrow(), [5; 4]);
    }

    /// Whoever set it has it as they want it, on one channel as on all.
    #[test]
    fn a_volume_someone_set_is_left_alone() {
        for at in [[40; 4], [1; 4], [0, 0, 0, 1], [100, 0, 0, 0]] {
            let card = dualsense(at);
            assert!(!turn_up_by(&card).unwrap());
            assert_eq!(*card.at.borrow(), at);
        }
    }

    #[test]
    fn a_card_with_no_volume_to_turn_up_is_no_error() {
        let mut none = dualsense([0; 4]);
        none.refuses = Some((INFO, libc::ENOENT));
        let mut switch = dualsense([0; 4]);
        switch.kind = 1;
        let mut fixed = dualsense([0; 4]);
        fixed.range = (0, 0);
        let mut empty = dualsense([0; 4]);
        empty.at = RefCell::default();
        for card in [none, switch, fixed, empty] {
            let before = card.at.borrow().clone();
            assert!(!turn_up_by(&card).unwrap());
            assert_eq!(*card.at.borrow(), before);
        }
    }

    /// As of a pad unplugged meanwhile.
    #[test]
    fn a_request_refused_is_an_error() {
        for request in [INFO, READ, WRITE] {
            let mut card = dualsense([0; 4]);
            card.refuses = Some((request, libc::ENODEV));
            let error = turn_up_by(&card).unwrap_err();
            assert_eq!(error.raw_os_error(), Some(libc::ENODEV));
            assert_eq!(*card.at.borrow(), [0; 4]);
        }
    }

    /// The kernel's own answer, of a file that is no sound card's.
    #[test]
    fn what_is_no_sound_card_refuses_every_request() {
        let file = OpenOptions::new()
            .read(true)
            .write(true)
            .open("/dev/null")
            .unwrap();
        let mut value = Value {
            id: volume(),
            indirect: 0,
            value: [0; VALUES],
            reserved: [0; 128],
        };
        let refusals = [
            turn_up_by(&file).map(drop),
            file.read(&mut value),
            file.write(&mut value),
        ];
        for refused in refusals {
            assert_eq!(refused.unwrap_err().raw_os_error(), Some(libc::ENOTTY));
        }
    }

    /// The kernel takes a request by its number, which has the size of
    /// what it carries in it: these are sound/asound.h's on a 64-bit
    /// machine.
    #[test]
    #[cfg(target_pointer_width = "64")]
    fn the_requests_are_the_kernel_s() {
        assert_eq!(
            (size_of::<Id>(), size_of::<Info>(), size_of::<Value>()),
            (64, 272, 1224)
        );
        assert_eq!(std::mem::offset_of!(Info, min), 80);
        assert_eq!(std::mem::offset_of!(Value, value), 72);
        assert_eq!((INFO, READ, WRITE), (0xc110_5511, 0xc4c8_5512, 0xc4c8_5513));
    }

    #[test]
    fn a_card_that_is_not_there_is_an_error() {
        let error = turn_up(4095).unwrap_err();
        assert_eq!(error.kind(), io::ErrorKind::NotFound);
    }
}
