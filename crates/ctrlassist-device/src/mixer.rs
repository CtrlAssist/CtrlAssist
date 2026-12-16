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

fn info(control: &File, id: Id) -> io::Result<Info> {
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
    // `snd_ctl_elem_info` through the pointer, which is to one that lives
    // for the length of the call.
    let result = unsafe { libc::ioctl(control.as_raw_fd(), INFO as _, &raw mut info) };
    checked(result)?;
    Ok(info)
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
    let info = match info(&control, volume()) {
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
    // SAFETY: SNDRV_CTL_IOCTL_ELEM_READ reads the id and writes one
    // `snd_ctl_elem_value` through the pointer, which is to one that lives
    // for the length of the call.
    let result = unsafe { libc::ioctl(control.as_raw_fd(), READ as _, &raw mut value) };
    checked(result)?;
    if value.value.iter().take(count).any(|at| *at > info.min) {
        return Ok(false);
    }
    for at in value.value.iter_mut().take(count) {
        *at = info.max;
    }
    // SAFETY: SNDRV_CTL_IOCTL_ELEM_WRITE reads one `snd_ctl_elem_value`
    // through the pointer, and may write it back, which is to one that
    // lives for the length of the call.
    let result = unsafe { libc::ioctl(control.as_raw_fd(), WRITE as _, &raw mut value) };
    checked(result)?;
    Ok(true)
}

#[cfg(test)]
mod tests {
    use super::*;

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
