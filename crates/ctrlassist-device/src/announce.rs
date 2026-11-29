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

use crate::hotplug::{drain, readable};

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

    #[test]
    fn a_device_not_in_sysfs_is_gone_to_the_database() {
        let nowhere = Path::new("/sys/devices/virtual/input/no-such-input/event0");
        assert_eq!(said_by_database(nowhere), Said::Gone);
    }
}
