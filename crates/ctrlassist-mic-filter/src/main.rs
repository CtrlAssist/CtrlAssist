//! Has the kernel keep a Bluetooth DualSense's microphone from being read
//! as its buttons, for the hiding service, and ends.
//!
//! The kernel's driver takes the pad's microphone for its sticks and its
//! mute button. A filter in the kernel keeps the two apart (see
//! `filter.bpf.c`), and loading one takes `CAP_BPF` and `CAP_PERFMON`,
//! which together let a program read any memory there is. So nothing of
//! CtrlAssist's that stays running has them. This has, and does one thing.
//!
//! systemd starts it for each connection to a socket that the hiding
//! service's user alone can open, with the connection as its standard
//! input. It is told the kernel's number for one HID device, as four bytes
//! of the machine's order. It looks for itself that the device is a
//! DualSense on Bluetooth, loads the filter for that device and no other,
//! and sends back one byte of 0 with two descriptors: the filter's
//! attachment, with which it lasts and goes, and the ring its frames are
//! read from. Where it can't, it sends a byte of 1 and why, in words.
//!
//! The filter it loads is the one built into it. Nothing it is sent is
//! loaded, and no path it is sent is opened.

use std::io::{self, IoSlice, Read, Write};
use std::mem::MaybeUninit;
use std::os::fd::{AsFd, BorrowedFd};
use std::os::unix::net::UnixStream;
use std::path::Path;
use std::process::ExitCode;

use libbpf_rs::{Link, MapCore, Object, ObjectBuilder};
use rustix::net::{SendAncillaryBuffer, SendAncillaryMessage, SendFlags, sendmsg};

/// The filter, as `build.rs` compiled it.
static FILTER: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/filter.bpf.o"));

/// Where the kernel lists HID devices, each by its bus, its vendor, its
/// product and its number.
const DEVICES: &str = "/sys/bus/hid/devices";
/// How a DualSense on Bluetooth begins there.
const DUALSENSE: &str = "0005:054C:0CE6.";

/// Whether the HID device the kernel numbers `id` is a DualSense on
/// Bluetooth, by the list at `devices`. The kernel gives each device a
/// number that none has had before, so the answer stays true.
fn is_dualsense(devices: &Path, id: u32) -> bool {
    devices.join(format!("{DUALSENSE}{id:04X}")).exists()
}

/// The filter loaded, and attached to the HID device `id`.
fn filter(id: u32) -> Result<(Object, Link), String> {
    let because = |what: &str| {
        let what = what.to_string();
        move |error: libbpf_rs::Error| format!("{what}: {error}")
    };
    let mut open = ObjectBuilder::default()
        .open_memory(FILTER)
        .map_err(because("the filter can't be read"))?;
    let mut filters = open.maps_mut();
    let mut unattached = filters
        .find(|map| map.name() == "filter")
        .ok_or("the filter has no map of its own")?;
    // The device's number is the first of what it holds.
    unattached
        .initial_value_mut()
        .and_then(|value| value.first_chunk_mut())
        .map(|place| *place = id.to_ne_bytes())
        .ok_or("the filter has no room for a device")?;
    drop(filters);
    let mut object = open
        .load()
        .map_err(because("the kernel doesn't take the filter"))?;
    let link = object
        .maps_mut()
        .find(|map| map.name() == "filter")
        .ok_or("the filter has no map of its own")?
        .attach_struct_ops()
        .map_err(because("the kernel doesn't attach the filter"))?;
    Ok((object, link))
}

/// Sends the two descriptors that are the filter from here on.
fn hand_over(client: BorrowedFd<'_>, object: &Object, link: &Link) -> Result<(), String> {
    let ring = object
        .maps()
        .find(|map| map.name() == "frames")
        .ok_or("the filter has no ring")?;
    let descriptors = [link.as_fd(), ring.as_fd()];
    let mut space = [MaybeUninit::uninit(); rustix::cmsg_space!(ScmRights(2))];
    let mut control = SendAncillaryBuffer::new(&mut space);
    if !control.push(SendAncillaryMessage::ScmRights(&descriptors)) {
        return Err("there is no room for the descriptors".to_string());
    }
    sendmsg(
        client,
        &[IoSlice::new(&[0])],
        &mut control,
        SendFlags::NOSIGNAL,
    )
    .map(drop)
    .map_err(|error| format!("the filter can't be handed over: {error}"))
}

/// Answers the one request that comes by `client`.
fn serve(client: &mut UnixStream, devices: &Path) -> Result<(), String> {
    let mut id = [0; 4];
    client
        .read_exact(&mut id)
        .map_err(|error| format!("no device was asked for: {error}"))?;
    let id = u32::from_ne_bytes(id);
    if !is_dualsense(devices, id) {
        return Err(format!(
            "the HID device {id:04X} is no DualSense on Bluetooth"
        ));
    }
    let (object, link) = filter(id)?;
    hand_over(client.as_fd(), &object, &link)
}

fn main() -> ExitCode {
    let client = io::stdin().as_fd().try_clone_to_owned();
    let mut client = match client {
        Ok(client) => UnixStream::from(client),
        Err(_) => return ExitCode::FAILURE,
    };
    match serve(&mut client, Path::new(DEVICES)) {
        Ok(()) => ExitCode::SUCCESS,
        Err(why) => {
            // For who asked, and for the journal.
            let _ = client.write_all(&[&[1], why.as_bytes()].concat());
            let _ = writeln!(io::stderr(), "{why}");
            ExitCode::FAILURE
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// What a client hears of a request made of `request`'s bytes, with
    /// these HID devices there.
    fn asked(request: &[u8], devices: &[&str]) -> String {
        let listed = tempfile::tempdir().unwrap();
        for device in devices {
            std::fs::create_dir(listed.path().join(device)).unwrap();
        }
        let (mut client, mut served) = UnixStream::pair().unwrap();
        client.write_all(request).unwrap();
        client.shutdown(std::net::Shutdown::Write).unwrap();
        serve(&mut served, listed.path()).unwrap_err()
    }

    /// Only a DualSense on Bluetooth has the filter loaded for it: not one
    /// on USB, nor another pad, nor a device that isn't there.
    #[test]
    fn only_a_dualsense_on_bluetooth_is_taken() {
        let listed = tempfile::tempdir().unwrap();
        for device in [
            "0005:054C:0CE6.1FC2",
            "0003:054C:0CE6.0002",
            "0005:054C:05C4.0003",
            "0005:054C:0CE6.0000004",
        ] {
            std::fs::create_dir(listed.path().join(device)).unwrap();
        }
        assert!(is_dualsense(listed.path(), 0x1fc2));
        for other in [2, 3, 4, 5, u32::MAX] {
            assert!(!is_dualsense(listed.path(), other), "{other:#x}");
        }
    }

    #[test]
    fn what_isn_t_taken_is_said_why() {
        let keyboard = ["0003:1050:0407.000E"];
        assert_eq!(
            asked(&0x0eu32.to_ne_bytes(), &keyboard),
            "the HID device 000E is no DualSense on Bluetooth"
        );
        for cut_short in [&[][..], &[1], &[1, 2, 3]] {
            assert!(asked(cut_short, &[]).starts_with("no device was asked for"));
        }
    }

    /// The filter built in is one the loader can read, with the two parts
    /// that are handed over. Loading it takes the kernel and a privilege.
    #[test]
    fn the_filter_has_its_two_parts() {
        let open = ObjectBuilder::default().open_memory(FILTER).unwrap();
        let mut names: Vec<String> = (open.maps())
            .map(|map| map.name().to_string_lossy().into_owned())
            .collect();
        names.retain(|name| !name.contains(".rodata"));
        names.sort();
        assert_eq!(names, ["filter", "frames"]);
    }
}
