//! When a pad just made can be opened.
//!
//! The kernel makes a pad's nodes as root's alone, inside the call that
//! makes the pad. udev changes them afterwards, as its rules run and then
//! as the programs they name do, the seat's access among those, and it
//! tells those listening to it of the pad only once all of that is done.
//! So whoever makes a pad listens first, and hands the pad's node out
//! once udev has announced it: a node that can be opened at once, or one
//! that never will be, which is then refused at once too.
//!
//! `udevadm settle` is no such wait for anyone but root: it looks for
//! udev's queue, which isn't there until udev's daemon has read the
//! kernel's event, and it can run before that.

use std::io;
use std::os::fd::{AsFd, BorrowedFd};
use std::path::{Path, PathBuf};

use evdev::uinput::{VirtualDevice, VirtualDeviceBuilder};
use rustix::event::{PollFd, PollFlags, poll};

use crate::hotplug::{self, Found, drain, readable};

/// Where udev's daemon listens for commands, there while it runs.
const CONTROL: &str = "/run/udev/control";

/// udev's daemon isn't running, so nothing announces a pad and nothing
/// lets anyone open one. Found as the source of the [`io::Error`] that
/// listening to udev fails with.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct UdevNotRunning;

impl std::fmt::Display for UdevNotRunning {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "udev's daemon isn't running: {CONTROL} isn't there")
    }
}

impl std::error::Error for UdevNotRunning {}

/// Whether udev's daemon is running, so that pads are announced.
#[must_use]
pub fn udev_runs() -> bool {
    runs_at(Path::new(CONTROL)).is_ok()
}

/// Fails with [`UdevNotRunning`] unless udev's daemon, whose control
/// socket is at `control`, is running. udev's library listens to nothing
/// where it isn't, and says nothing of that, so a wait there would never
/// end.
fn runs_at(control: &Path) -> io::Result<()> {
    if control.exists() {
        Ok(())
    } else {
        Err(io::Error::new(io::ErrorKind::NotFound, UdevNotRunning))
    }
}

/// Fails unless udev's daemon is running.
pub(crate) fn udev_running() -> io::Result<()> {
    runs_at(Path::new(CONTROL))
}

/// What udev's listener has for whoever reads it.
pub(crate) enum Heard<'a> {
    /// udev has finished with a device, or the device has gone.
    Event(udev::EventType, &'a udev::Device),
    /// Announcements were lost, the listener not read in time. Said once
    /// those kept have been passed on: what is there now is to be looked
    /// for in udev's database.
    Lost,
}

/// What an announcement, or a look in udev's database, says of the device
/// waited for.
#[derive(Clone, PartialEq, Eq, Debug)]
enum Said {
    /// udev has finished with it; its node.
    Finished(PathBuf),
    /// It has gone.
    Gone,
    /// Nothing yet.
    Nothing,
}

/// What an event of `kind` on the device at `at`, whose node is `node`,
/// says of the one waited for at `syspath`.
fn said_by(kind: udev::EventType, at: &Path, node: Option<&Path>, syspath: &Path) -> Said {
    if at != syspath {
        return Said::Nothing;
    }
    match (kind, node) {
        (udev::EventType::Add | udev::EventType::Change, Some(node)) => {
            Said::Finished(node.to_path_buf())
        }
        (udev::EventType::Remove, _) => Said::Gone,
        _ => Said::Nothing,
    }
}

/// Whether udev's database has `device` as one udev has finished with, as
/// `udevadm wait` reads it: initialized, and no longer marked as one whose
/// programs are still running.
pub(crate) fn processed(device: &udev::Device) -> bool {
    device.is_initialized() && device.property_value("ID_PROCESSING").is_none()
}

/// What udev's database says of the device at `syspath`, asked after
/// announcements were lost, as `udevadm wait` asks it: udev has finished
/// with a device it has initialized and no longer marks as one its
/// programs are still running for.
fn said_by_database(syspath: &Path) -> Said {
    let Ok(device) = udev::Device::from_syspath(syspath) else {
        return Said::Gone;
    };
    match device.devnode() {
        Some(node) if processed(&device) => Said::Finished(node.to_path_buf()),
        _ => Said::Nothing,
    }
}

/// A HID device as its driver has bound it and udev has finished with it
/// and with every node the driver made under it.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Bound {
    /// The driver that bound it.
    pub driver: String,
    /// The pads under it, each ready to be opened.
    pub pads: Vec<Found>,
}

/// Whether `device` is the HID device that says `phys` of where it is.
fn is_hid_at(device: &udev::Device, phys: &str) -> bool {
    device
        .property_value("HID_PHYS")
        .is_some_and(|value| value.to_str() == Some(phys))
}

/// `device`, a HID device, as bound: nothing if no driver has it.
fn bound(device: &udev::Device) -> Option<Bound> {
    let driver = device.driver()?.to_str()?.to_string();
    let pads = hotplug::event_nodes_under(device)
        .unwrap_or_default()
        .iter()
        .filter_map(|syspath| udev::Device::from_syspath(syspath).ok())
        .filter_map(|node| hotplug::found(&node))
        .collect();
    Some(Bound { driver, pads })
}

/// Whether udev has finished with every node under `device`, by its
/// database.
fn nodes_processed(device: &udev::Device) -> bool {
    let nodes = udev::Enumerator::new().and_then(|mut nodes| {
        nodes.match_parent(device)?;
        Ok(nodes
            .scan_devices()?
            .filter(|node| node.devnode().is_some())
            .all(|node| processed(&node)))
    });
    nodes.unwrap_or(false)
}

/// The HID device that says `phys`, as bound, by udev's database: asked
/// after announcements were lost.
///
/// udev keeps nothing in its database for a HID device itself, which has
/// no node and nothing a rule set, so it is never there as initialized.
/// What the announcement of its binding is sent after is there: a driver
/// has it, a pad is under it, and udev has finished with every node under
/// it. If the announcement was lost it had been sent, and all that was
/// so before it was; if it wasn't lost it is still to come.
fn bound_by_database(phys: &str) -> Option<Bound> {
    let mut devices = udev::Enumerator::new().ok()?;
    devices.match_subsystem("hid").ok()?;
    let device = devices
        .scan_devices()
        .ok()?
        .find(|device| is_hid_at(device, phys))?;
    bound(&device).filter(|bound| !bound.pads.is_empty() && nodes_processed(&device))
}

/// udev's announcements of the devices it has finished with, listened to
/// from before a pad is made so that the pad's own isn't missed.
pub struct Announcements {
    socket: udev::MonitorSocket,
}

impl std::fmt::Debug for Announcements {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Announcements").finish_non_exhaustive()
    }
}

impl Announcements {
    /// Starts listening for devices of `subsystems`. Called before the
    /// pad waited for is made.
    ///
    /// # Errors
    ///
    /// Fails if udev can't be listened to; with [`UdevNotRunning`] as the
    /// error's source where its daemon isn't running.
    pub fn listen(subsystems: &[&str]) -> io::Result<Self> {
        udev_running()?;
        let mut builder = udev::MonitorBuilder::new()?;
        for subsystem in subsystems {
            builder = builder.match_subsystem(subsystem)?;
        }
        Ok(Self {
            socket: builder.listen()?,
        })
    }

    /// Passes everything waiting to `each`, and returns when nothing is
    /// left. The listener is readable, as a descriptor, when something
    /// is.
    pub(crate) fn read(&mut self, mut each: impl FnMut(Heard<'_>)) {
        let socket = &self.socket;
        drain(
            || socket.iter().next(),
            || io::Error::last_os_error().raw_os_error(),
            || readable(socket),
            |event| match event {
                Some(event) => each(Heard::Event(event.event_type(), &event.device())),
                None => each(Heard::Lost),
            },
        );
    }

    /// Waits until udev has finished with the device at `syspath` in
    /// sysfs, and returns its node as udev names it. However long udev
    /// takes: there is no time limit, the announcement being sure to
    /// come while udev runs.
    ///
    /// # Errors
    ///
    /// Fails if the device goes before udev has finished with it, or the
    /// listener can't be waited on.
    pub fn wait_for(&mut self, syspath: &Path) -> io::Result<PathBuf> {
        loop {
            let mut said = Said::Nothing;
            self.read(|heard| {
                let now = match heard {
                    Heard::Event(kind, device) => {
                        said_by(kind, device.syspath(), device.devnode(), syspath)
                    }
                    Heard::Lost => said_by_database(syspath),
                };
                if now != Said::Nothing {
                    said = now;
                }
            });
            match said {
                Said::Finished(node) => return Ok(node),
                Said::Gone => {
                    return Err(io::Error::new(
                        io::ErrorKind::NotFound,
                        format!(
                            "{} went before udev had finished with it",
                            syspath.display()
                        ),
                    ));
                }
                Said::Nothing => {}
            }
            let mut fds = [PollFd::new(&self.socket, PollFlags::IN)];
            poll(&mut fds, None)?;
        }
    }
}

impl Announcements {
    /// Waits until udev has announced that a driver bound the HID device
    /// that says `phys` of where it is, or until `meanwhile` has
    /// something to read, which is then `None`: a pad made through uhid
    /// is bound only as its maker answers the driver, so the maker reads
    /// what the kernel sent it and waits again.
    ///
    /// udev announces a binding after everything queued before it for
    /// what is under the device, and a driver makes a pad's nodes as it
    /// binds: the pad's event node and its raw node can both be opened
    /// once this returns, by whoever udev lets. The listener must be
    /// listening for `hid`.
    ///
    /// # Errors
    ///
    /// Fails if the listener can't be waited on.
    pub fn wait_for_hid(
        &mut self,
        phys: &str,
        meanwhile: BorrowedFd<'_>,
    ) -> io::Result<Option<Bound>> {
        loop {
            let mut found = None;
            self.read(|heard| {
                let now = match heard {
                    Heard::Event(udev::EventType::Bind, device) if is_hid_at(device, phys) => {
                        bound(device)
                    }
                    Heard::Event(..) => None,
                    Heard::Lost => bound_by_database(phys),
                };
                found = now.or(found.take());
            });
            if found.is_some() {
                return Ok(found);
            }
            let mut fds = [
                PollFd::new(&self.socket, PollFlags::IN),
                PollFd::new(&meanwhile, PollFlags::IN),
            ];
            poll(&mut fds, None)?;
            if !fds[1].revents().is_empty() {
                return Ok(None);
            }
        }
    }
}

impl AsFd for Announcements {
    fn as_fd(&self) -> BorrowedFd<'_> {
        self.socket.as_fd()
    }
}

/// Builds a uinput device, and returns it with its event node once udev
/// has finished with that: udev is listened to from before the device is
/// made, and its announcement of the node waited for.
///
/// # Errors
///
/// Fails if udev can't be listened to, the kernel refuses the device, or
/// the device has no event node.
pub fn build_announced(builder: VirtualDeviceBuilder<'_>) -> io::Result<(VirtualDevice, PathBuf)> {
    let mut announcements = Announcements::listen(&["input"])?;
    let mut device = builder.build()?;
    // The kernel has made the event node by the time it returns from
    // making the device, so its place in sysfs is there to be read.
    let event = std::fs::read_dir(device.get_syspath()?)?
        .filter_map(Result::ok)
        .find(|entry| entry.file_name().to_string_lossy().starts_with("event"))
        .ok_or_else(|| io::Error::other("the device has no event node"))?
        .path();
    let node = announcements.wait_for(&event)?;
    Ok((device, node))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn udev_not_running_is_said_and_can_be_told_from_other_failures() {
        let nowhere = Path::new("/run/udev/no-such-control");
        let error = runs_at(nowhere).unwrap_err();
        assert_eq!(error.kind(), io::ErrorKind::NotFound);
        let source = error.get_ref().unwrap();
        assert!(source.downcast_ref::<UdevNotRunning>().is_some());
        assert!(error.to_string().contains("udev's daemon isn't running"));

        // Anything there will do for the daemon's socket.
        runs_at(&std::env::current_exe().unwrap()).unwrap();
    }

    #[test]
    fn only_the_device_waited_for_ends_the_wait() {
        use udev::EventType::{Add, Bind, Change, Remove};
        let ours = Path::new("/sys/devices/virtual/input/input7/event3");
        let node = Path::new("/dev/input/event3");
        let finished = Said::Finished(node.to_path_buf());

        assert_eq!(said_by(Add, ours, Some(node), ours), finished);
        assert_eq!(said_by(Change, ours, Some(node), ours), finished);
        assert_eq!(said_by(Remove, ours, Some(node), ours), Said::Gone);
        assert_eq!(said_by(Remove, ours, None, ours), Said::Gone);
        // Neither an event that isn't the node's arrival, nor one with no
        // node to open.
        assert_eq!(said_by(Bind, ours, Some(node), ours), Said::Nothing);
        assert_eq!(said_by(Add, ours, None, ours), Said::Nothing);

        // Another pad's node, or the input device above ours.
        let other = Path::new("/sys/devices/virtual/input/input8/event4");
        let above = Path::new("/sys/devices/virtual/input/input7");
        for kind in [Add, Remove] {
            assert_eq!(said_by(kind, other, Some(node), ours), Said::Nothing);
            assert_eq!(said_by(kind, above, None, ours), Said::Nothing);
        }
    }

    /// Where an event node is in sysfs.
    fn syspath_of(node: &Path) -> PathBuf {
        let name = node.file_name().unwrap();
        std::fs::canonicalize(Path::new("/sys/class/input").join(name)).unwrap()
    }

    /// What is asked of udev's database once announcements were lost: a
    /// pad udev has finished with is there as finished, with its node,
    /// and one that has gone is gone.
    #[test]
    fn udev_s_database_has_a_made_pad_as_finished_and_a_dropped_one_as_gone() {
        const TEST: &str = "udev_s_database_has_a_made_pad_as_finished_and_a_dropped_one_as_gone";
        if !ctrlassist_test::can_make_pads(TEST) {
            return;
        }
        let pad = ctrlassist_test::FakePad::new("Announced Pad", 0x1209, 0x5eed).unwrap();
        let node = pad.event_node().to_path_buf();
        let syspath = syspath_of(&node);
        assert!(processed(&udev::Device::from_syspath(&syspath).unwrap()));
        assert_eq!(said_by_database(&syspath), Said::Finished(node));
        drop(pad);
        assert_eq!(said_by_database(&syspath), Said::Gone);
    }

    /// The same for a pad made through uhid: its HID device is there as
    /// bound, by the driver that bound it, with the pad under it.
    #[test]
    fn udev_s_database_has_a_bound_hid_pad_with_the_pad_under_it() {
        const TEST: &str = "udev_s_database_has_a_bound_hid_pad_with_the_pad_under_it";
        if !ctrlassist_test::can_make_hid_pads(TEST) {
            return;
        }
        let pad = ctrlassist_test::FakeDualSense::new(0x34).unwrap();
        let node = pad.event_node().to_path_buf();
        // The HID device is above the pad's input device.
        let event = udev::Device::from_syspath(&syspath_of(&node)).unwrap();
        let hid = event.parent_with_subsystem("hid").unwrap().unwrap();
        let phys = hid.property_value("HID_PHYS").unwrap().to_str().unwrap();

        let bound = bound_by_database(phys).expect("the driver has bound the pad");
        assert_eq!(bound.driver, "playstation");
        assert!(
            bound.pads.iter().any(|found| found.node == node),
            "{bound:?}"
        );
        assert_eq!(bound_by_database("ctrlassist/test/nowhere"), None);
    }

    /// A listener whose buffer holds a few announcements and no more, and
    /// enough pads made after it to overrun it: what comes after those is
    /// lost to it.
    fn overrun(subsystems: &[&str]) -> (Announcements, Vec<ctrlassist_test::FakePad>) {
        let listener = Announcements::listen(subsystems).unwrap();
        // The least the kernel allows, which it sets for anything less.
        rustix::net::sockopt::set_socket_recv_buffer_size(&listener, 1).unwrap();
        let fillers = (0..12)
            .map(|_| ctrlassist_test::FakePad::new("Announced Filler", 0x1209, 0x5eed).unwrap())
            .collect();
        (listener, fillers)
    }

    /// A pad whose announcement the listener lost, its buffer overrun by
    /// those of the pads made before it, is still waited for to its end:
    /// udev's database has it, and the wait returns its node.
    #[test]
    fn a_pad_whose_announcement_was_lost_is_found_in_udev_s_database() {
        const TEST: &str = "a_pad_whose_announcement_was_lost_is_found_in_udev_s_database";
        if !ctrlassist_test::can_make_pads(TEST) {
            return;
        }
        let (mut listener, _fillers) = overrun(&["input"]);
        assert!(format!("{listener:?}").starts_with("Announcements"));
        let pad = ctrlassist_test::FakePad::new("Announced Late", 0x1209, 0x5eed).unwrap();
        let node = pad.event_node().to_path_buf();
        assert_eq!(listener.wait_for(&syspath_of(&node)).unwrap(), node);
    }

    /// The same for a pad made through uhid: its binding is found by
    /// what is under it.
    #[test]
    fn a_hid_pad_whose_announcement_was_lost_is_found_by_its_nodes() {
        use std::os::fd::AsFd as _;
        const TEST: &str = "a_hid_pad_whose_announcement_was_lost_is_found_by_its_nodes";
        if !ctrlassist_test::can_make_hid_pads(TEST) {
            return;
        }
        let (mut listener, _fillers) = overrun(&["hid", "input"]);
        let pad = ctrlassist_test::FakeDualSense::new(0x35).unwrap();
        let node = pad.event_node().to_path_buf();
        let event = udev::Device::from_syspath(&syspath_of(&node)).unwrap();
        let hid = event.parent_with_subsystem("hid").unwrap().unwrap();
        let phys = hid.property_value("HID_PHYS").unwrap().to_str().unwrap();
        // Nothing is ever sent on it: the wait is udev's alone to end.
        let (quiet, _held) = std::os::unix::net::UnixStream::pair().unwrap();
        let bound = listener.wait_for_hid(phys, quiet.as_fd()).unwrap().unwrap();
        assert_eq!(bound.driver, "playstation");
        assert!(
            bound.pads.iter().any(|found| found.node == node),
            "{bound:?}"
        );
    }

    /// A pad that goes before udev has announced it ends the wait for it,
    /// with an error: here one that went before it was waited for at all.
    #[test]
    fn a_pad_that_goes_ends_the_wait_for_it() {
        const TEST: &str = "a_pad_that_goes_ends_the_wait_for_it";
        if !ctrlassist_test::can_make_pads(TEST) {
            return;
        }
        let pad = ctrlassist_test::FakePad::new("Announced Gone", 0x1209, 0x5eed).unwrap();
        let syspath = syspath_of(pad.event_node());
        let mut listener = Announcements::listen(&["input"]).unwrap();
        drop(pad);
        let error = listener.wait_for(&syspath).unwrap_err();
        assert_eq!(error.kind(), io::ErrorKind::NotFound);
        assert!(error.to_string().contains("went before udev had finished"));
    }

    #[test]
    fn a_device_not_in_sysfs_is_gone_to_the_database() {
        let nowhere = Path::new("/sys/devices/virtual/input/no-such-input/event0");
        assert_eq!(said_by_database(nowhere), Said::Gone);
    }
}
