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

use std::collections::VecDeque;
use std::io;
use std::mem::MaybeUninit;
use std::os::fd::{AsFd, BorrowedFd, OwnedFd};
use std::path::{Path, PathBuf};

use evdev::uinput::{VirtualDevice, VirtualDeviceBuilder};
use rustix::event::{PollFd, PollFlags, poll};
use rustix::fs::inotify::{self, CreateFlags, WatchFlags};

use crate::hotplug::{self, Found, drain, readable};

/// Where udev's daemon listens for commands, there while it runs or can
/// be started by what is sent it: its being there is what udev's own
/// library goes by (`udev_queue_get_udev_is_active`), an ordinary user
/// being refused a connection to it either way.
const CONTROL: &str = "/run/udev/control";

/// Why a pad that was made wasn't announced. Found as the source of the
/// [`io::Error`] that listening to udev or waiting for a pad fails with;
/// see [`NotAnnounced::of`].
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
#[non_exhaustive]
pub enum NotAnnounced {
    /// udev's daemon isn't running, so nothing announces a pad and
    /// nothing lets anyone open one.
    UdevNotRunning,
    /// Announcements were lost, the pad's own perhaps among them: more
    /// came at once than the listener holds. Whether udev has finished
    /// with the pad can't be known, so it isn't guessed at; making the
    /// pad again, once what crowded it out has passed, is what there is.
    Lost,
    /// The pad went before udev had finished with it.
    Gone,
}

impl NotAnnounced {
    /// The reason `error` carries, if it is one of these.
    #[must_use]
    pub fn of(error: &io::Error) -> Option<Self> {
        error.get_ref()?.downcast_ref::<Self>().copied()
    }
}

impl std::fmt::Display for NotAnnounced {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::UdevNotRunning => {
                write!(f, "udev's daemon isn't running: {CONTROL} isn't there")
            }
            Self::Lost => f.write_str(
                "udev's announcements were lost, too many coming at once, the pad's perhaps among them",
            ),
            Self::Gone => f.write_str("the pad went before udev had finished with it"),
        }
    }
}

impl std::error::Error for NotAnnounced {}

impl From<NotAnnounced> for io::Error {
    fn from(why: NotAnnounced) -> Self {
        let kind = match why {
            NotAnnounced::UdevNotRunning | NotAnnounced::Gone => io::ErrorKind::NotFound,
            NotAnnounced::Lost => io::ErrorKind::Other,
        };
        Self::new(kind, why)
    }
}

/// Whether udev's daemon is running, so that pads are announced.
#[must_use]
pub fn udev_runs() -> bool {
    runs_at(Path::new(CONTROL)).is_ok()
}

/// Fails with [`NotAnnounced::UdevNotRunning`] unless udev's daemon,
/// whose control socket is at `control`, is running. udev's library
/// listens to nothing where it isn't, and says nothing of that, so a wait
/// there would never end.
fn runs_at(control: &Path) -> io::Result<()> {
    if control.exists() {
        Ok(())
    } else {
        Err(NotAnnounced::UdevNotRunning.into())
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
    /// those kept have been passed on.
    Lost,
}

/// What an announcement says of the pad waited for.
#[derive(Clone, PartialEq, Eq, Debug)]
enum Said {
    /// udev has finished with it; its node.
    Finished(PathBuf),
    /// It has gone.
    Gone,
    /// Nothing.
    Nothing,
}

/// What an event of `kind` on the device at `at`, whose node is `node`,
/// says of the pad waited for at `syspath`.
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

/// A HID device as a driver has bound it and udev has finished with it
/// and with every node the driver made under it.
#[derive(Clone, PartialEq, Eq, Debug)]
#[non_exhaustive]
pub struct Bound {
    /// Where it is in sysfs: what tells it from another HID device that
    /// says the same `phys`, and one binding announced twice from two
    /// such devices each announced once.
    pub syspath: PathBuf,
    /// The driver that bound it: empty if it had let the device go again
    /// by the time udev was asked.
    pub driver: String,
    /// The raw node under it, ready to be opened, if it has one. A
    /// driver may make a second HID device for a pad's raw node, as the
    /// Steam Controller's does its client HID device, which says the
    /// same `phys` and is announced bound apart: by this the two are
    /// told from each other.
    pub raw: Option<PathBuf>,
    /// The pads under it, each ready to be opened.
    pub pads: Vec<Found>,
}

/// Whether `device` is the HID device that says `phys` of where it is.
fn is_hid_at(device: &udev::Device, phys: &str) -> bool {
    device
        .property_value("HID_PHYS")
        .is_some_and(|value| value.to_str() == Some(phys))
}

/// `device`, a HID device, as bound. Fails if udev can't be asked what
/// is under it, which isn't the same as nothing being there, and if a
/// raw node under it is one udev hasn't finished with: udev announces a
/// binding after everything queued before it for what is under the
/// device, so that isn't expected, and the node would be handed out
/// before it can be opened.
fn bound(device: &udev::Device) -> io::Result<Bound> {
    let driver = device.driver().and_then(|driver| driver.to_str());
    let nodes = hotplug::event_nodes_under(device)?;
    let pads = nodes
        .iter()
        .filter_map(|syspath| udev::Device::from_syspath(syspath).ok())
        .filter_map(|node| hotplug::found(&node))
        .collect();
    let raw = match hotplug::raw_node_under(device)? {
        Some(raw) if !raw.is_initialized() => {
            return Err(io::Error::other(
                "udev announced a binding before it had finished with the raw node under it",
            ));
        }
        raw => raw.and_then(|raw| raw.devnode().map(Path::to_path_buf)),
    };
    Ok(Bound {
        syspath: device.syspath().to_path_buf(),
        driver: driver.unwrap_or_default().to_string(),
        raw,
        pads,
    })
}

/// A watch for udev's daemon stopping while it is waited on: for its
/// control socket going from its directory. udev's listener hears
/// nothing of that, and a wait begun while the daemon ran would have no
/// end once it had stopped with its sockets.
struct Stopping {
    inotify: OwnedFd,
    control: PathBuf,
}

impl Stopping {
    /// Watches `control`'s directory for it going. None where that can't
    /// be watched, as with every watch the user may have in use: a wait
    /// is then as it was, without end if the daemon stops under it, and
    /// a pad is still made.
    fn watch(control: &Path) -> Option<Self> {
        let inotify = inotify::init(CreateFlags::CLOEXEC | CreateFlags::NONBLOCK).ok()?;
        let flags = WatchFlags::DELETE
            | WatchFlags::MOVED_FROM
            | WatchFlags::DELETE_SELF
            | WatchFlags::MOVE_SELF
            | WatchFlags::ONLYDIR;
        inotify::add_watch(&inotify, control.parent()?, flags).ok()?;
        Some(Self {
            inotify,
            control: control.to_path_buf(),
        })
    }

    /// Reads what the watch has, which may be of anything in the
    /// directory, and fails with [`NotAnnounced::UdevNotRunning`] if the
    /// control socket is no longer there.
    fn check(&self) -> io::Result<()> {
        let mut buffer = [MaybeUninit::uninit(); 1024];
        let mut events = inotify::Reader::new(&self.inotify, &mut buffer);
        // What the events say isn't read: the look after them is.
        while let Ok(_event) = events.next() {}
        runs_at(&self.control)
    }
}

/// udev's announcements of what it has finished with, listened to from
/// before a pad is made so that the pad's own isn't missed.
pub struct Announcements {
    socket: udev::MonitorSocket,
    /// Bindings heard and not yet given to [`Self::wait_for_hid`].
    bindings: VecDeque<Bound>,
    /// Whether announcements were lost: nothing more can be waited for
    /// once the bindings heard have been given.
    lost: bool,
    /// The watch for udev's daemon stopping, where there could be one.
    stopping: Option<Stopping>,
}

impl std::fmt::Debug for Announcements {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Announcements").finish_non_exhaustive()
    }
}

impl Announcements {
    /// Starts listening for what udev announces of `subsystems`. Called
    /// before the pad waited for is made.
    ///
    /// # Errors
    ///
    /// Fails if udev can't be listened to; with
    /// [`NotAnnounced::UdevNotRunning`] as the error's source where its
    /// daemon isn't running.
    pub fn listen(subsystems: &[&str]) -> io::Result<Self> {
        Self::listen_beside(subsystems, Path::new(CONTROL))
    }

    /// [`Self::listen`], with udev's control socket at `control`.
    fn listen_beside(subsystems: &[&str], control: &Path) -> io::Result<Self> {
        // Watched before it is looked for, so that its going between the
        // two isn't missed.
        let stopping = Stopping::watch(control);
        runs_at(control)?;
        let mut builder = udev::MonitorBuilder::new()?;
        for subsystem in subsystems {
            builder = builder.match_subsystem(subsystem)?;
        }
        Ok(Self {
            socket: builder.listen()?,
            bindings: VecDeque::new(),
            lost: false,
            stopping,
        })
    }

    /// The descriptor that is readable when udev's daemon may have
    /// stopped: the watch's, or the listener's own where there is none,
    /// which a wait polls already.
    fn stopping_fd(&self) -> BorrowedFd<'_> {
        match &self.stopping {
            Some(stopping) => stopping.inotify.as_fd(),
            None => self.socket.as_fd(),
        }
    }

    /// Fails with [`NotAnnounced::UdevNotRunning`] if udev's daemon has
    /// stopped since the listener began: nothing more will be announced.
    fn still_running(&self) -> io::Result<()> {
        match &self.stopping {
            Some(stopping) => stopping.check(),
            None => Ok(()),
        }
    }

    /// Passes everything waiting to `each`, and returns when nothing is
    /// left. The listener is readable, as a descriptor, when something
    /// is.
    pub(crate) fn read(&mut self, mut each: impl FnMut(Heard<'_>)) {
        Self::read_from(&self.socket, &mut each);
    }

    /// [`Self::read`], of the listener's socket alone, so that what is
    /// heard can be kept in the listener's other fields.
    fn read_from(socket: &udev::MonitorSocket, each: &mut impl FnMut(Heard<'_>)) {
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

    /// Waits until udev has finished with the pad's node at `syspath` in
    /// sysfs, and returns the node as udev names it. However long udev
    /// takes: there is no time limit, the announcement being sure to
    /// come while udev runs.
    ///
    /// # Errors
    ///
    /// Fails, with a [`NotAnnounced`] as the error's source, if the pad
    /// goes before udev has finished with it, udev's daemon stops while
    /// it is waited on, or announcements are lost
    /// before the pad's is heard; and if the listener can't be waited
    /// on.
    pub fn wait_for(&mut self, syspath: &Path) -> io::Result<PathBuf> {
        loop {
            let mut said = Said::Nothing;
            let mut lost = false;
            self.read(|heard| match heard {
                Heard::Event(kind, device) => {
                    let now = said_by(kind, device.syspath(), device.devnode(), syspath);
                    if now != Said::Nothing {
                        said = now;
                    }
                }
                Heard::Lost => lost = true,
            });
            // What was heard counts before a loss does: the kernel keeps
            // what it had queued, and the pad's own may be among it.
            match said {
                Said::Finished(node) => return Ok(node),
                Said::Gone => return Err(NotAnnounced::Gone.into()),
                Said::Nothing if lost => return Err(NotAnnounced::Lost.into()),
                Said::Nothing => {}
            }
            let stopping = self.stopping_fd();
            let mut fds = [
                PollFd::new(&self.socket, PollFlags::IN),
                PollFd::new(&stopping, PollFlags::IN),
            ];
            poll(&mut fds, None)?;
            self.still_running()?;
        }
    }

    /// Waits until udev has announced that a driver bound a HID device
    /// that says `phys` of where it is, or until `meanwhile` has
    /// something to read, which is then `None`: a pad made through uhid
    /// is bound only as its maker answers the driver, so the maker reads
    /// what the kernel sent it and waits again.
    ///
    /// Every binding heard is kept and given one a call, in the order
    /// udev announced them, so that none is missed where a driver makes
    /// two HID devices that say the one `phys` and both are announced
    /// before the listener is next read. A listener waits for one
    /// `phys`: what it keeps is not sorted by it again.
    ///
    /// udev announces a binding after everything queued before it for
    /// what is under the device, and a driver makes a pad's nodes as it
    /// binds: the pad's event node and its raw node can both be opened
    /// once this returns, by whoever udev lets. The listener must be
    /// listening for `hid`.
    ///
    /// # Errors
    ///
    /// Fails, with [`NotAnnounced::Lost`] as the error's source, once
    /// the bindings heard have been given if announcements were ever
    /// lost: one waited for may have been among them, and would be
    /// waited for without end. Fails too if udev can't be asked what is
    /// under a device, a raw node under it isn't one udev has finished
    /// with, or the listener can't be waited on; and, with
    /// [`NotAnnounced::UdevNotRunning`] as the error's source, if udev's
    /// daemon stops while it is waited on.
    pub fn wait_for_hid(
        &mut self,
        phys: &str,
        meanwhile: BorrowedFd<'_>,
    ) -> io::Result<Option<Bound>> {
        loop {
            let Self {
                socket,
                bindings,
                lost,
                ..
            } = self;
            let mut failed = None;
            Self::read_from(socket, &mut |heard| match heard {
                Heard::Event(udev::EventType::Bind, device) if is_hid_at(device, phys) => {
                    match bound(device) {
                        Ok(bound) => bindings.push_back(bound),
                        Err(error) => failed = failed.take().or(Some(error)),
                    }
                }
                Heard::Event(..) => {}
                Heard::Lost => *lost = true,
            });
            if let Some(error) = failed {
                return Err(error);
            }
            // What was heard counts before a loss does: the kernel keeps
            // what it had queued, and the binding waited for may be
            // among it.
            if let Some(bound) = self.bindings.pop_front() {
                return Ok(Some(bound));
            }
            if self.lost {
                return Err(NotAnnounced::Lost.into());
            }
            let stopping = self.stopping_fd();
            let mut fds = [
                PollFd::new(&self.socket, PollFlags::IN),
                PollFd::new(&meanwhile, PollFlags::IN),
                PollFd::new(&stopping, PollFlags::IN),
            ];
            poll(&mut fds, None)?;
            // A maker's descriptor here is uhid's, which is never said to
            // have hung up or failed: readable is an event to be read.
            let asked = !fds[1].revents().is_empty();
            self.still_running()?;
            if asked {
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

/// Builds a pad through uinput, and returns it with its event node once
/// udev has finished with that: udev is listened to from before the pad
/// is made, and its announcement of the node waited for.
///
/// # Errors
///
/// Fails if udev can't be listened to, the kernel refuses the pad, the
/// pad has no event node, or udev's announcement of it can't be had; the
/// last, and udev not running, with a [`NotAnnounced`] as the error's
/// source.
pub fn build_announced(builder: VirtualDeviceBuilder<'_>) -> io::Result<(VirtualDevice, PathBuf)> {
    let mut announcements = Announcements::listen(&["input"])?;
    let mut pad = builder.build()?;
    // The kernel has made the event node by the time it returns from
    // making the pad, so its place in sysfs is there to be read.
    let event = std::fs::read_dir(pad.get_syspath()?)?
        .filter_map(Result::ok)
        .find(|entry| entry.file_name().to_string_lossy().starts_with("event"))
        .ok_or_else(|| io::Error::other("the pad has no event node"))?
        .path();
    let node = announcements.wait_for(&event)?;
    Ok((pad, node))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn udev_not_running_is_said_and_can_be_told_from_other_failures() {
        let nowhere = Path::new("/run/udev/no-such-control");
        let error = runs_at(nowhere).unwrap_err();
        assert_eq!(error.kind(), io::ErrorKind::NotFound);
        assert_eq!(NotAnnounced::of(&error), Some(NotAnnounced::UdevNotRunning));
        assert!(error.to_string().contains("udev's daemon isn't running"));
        // Anything there will do for the daemon's socket.
        runs_at(&std::env::current_exe().unwrap()).unwrap();

        // Each reason is told from the others, and from an error that is
        // none of them.
        let lost: io::Error = NotAnnounced::Lost.into();
        assert_eq!(NotAnnounced::of(&lost), Some(NotAnnounced::Lost));
        assert!(lost.to_string().contains("were lost"));
        let gone: io::Error = NotAnnounced::Gone.into();
        assert_eq!(NotAnnounced::of(&gone), Some(NotAnnounced::Gone));
        assert_eq!(NotAnnounced::of(&io::Error::other("another")), None);
        assert_eq!(
            NotAnnounced::of(&io::Error::from(io::ErrorKind::NotFound)),
            None
        );
    }

    /// udev's daemon stopping while a pad is waited for ends the wait,
    /// which would otherwise have no end: its control socket goes, and
    /// the listener, which hears nothing of that, is watching for it.
    #[test]
    fn udev_stopping_under_a_wait_ends_it() {
        use std::os::fd::AsFd as _;
        let dir = std::env::temp_dir().join(format!(
            "ctrlassist-announce-{}-{:?}",
            std::process::id(),
            std::thread::current().id()
        ));
        std::fs::create_dir_all(&dir).unwrap();
        let control = dir.join("control");
        std::fs::write(&control, []).unwrap();
        let mut listener = Announcements::listen_beside(&["hid", "input"], &control).unwrap();
        assert!(listener.stopping.is_some(), "the directory can be watched");

        // Something else in the directory going, as udev's queue file
        // does each time it empties, ends no wait: the other side of
        // this pair speaks, and the wait says so.
        let other_file = dir.join("queue");
        std::fs::write(&other_file, []).unwrap();
        std::fs::remove_file(&other_file).unwrap();
        let (quiet, mut other) = std::os::unix::net::UnixStream::pair().unwrap();
        io::Write::write_all(&mut other, &[1]).unwrap();
        assert_eq!(
            listener
                .wait_for_hid("no such phys", quiet.as_fd())
                .unwrap(),
            None
        );

        // The control socket going ends both kinds of wait.
        std::fs::remove_file(&control).unwrap();
        let (silent, _held) = std::os::unix::net::UnixStream::pair().unwrap();
        let error = listener
            .wait_for_hid("no such phys", silent.as_fd())
            .unwrap_err();
        assert_eq!(NotAnnounced::of(&error), Some(NotAnnounced::UdevNotRunning));
        let error = listener
            .wait_for(Path::new("/sys/devices/no-such-pad"))
            .unwrap_err();
        assert_eq!(NotAnnounced::of(&error), Some(NotAnnounced::UdevNotRunning));
        std::fs::remove_dir_all(&dir).unwrap();

        // And a listener begun where it is already gone isn't begun.
        let error = Announcements::listen_beside(&["hid"], &control).unwrap_err();
        assert_eq!(NotAnnounced::of(&error), Some(NotAnnounced::UdevNotRunning));
    }

    #[test]
    fn only_the_pad_waited_for_ends_the_wait() {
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
    /// those of the pads made before it, isn't waited for without end,
    /// and isn't guessed to be ready: the wait fails, and says the
    /// announcements were lost.
    #[test]
    fn a_pad_whose_announcement_was_lost_fails_the_wait_and_says_so() {
        const TEST: &str = "a_pad_whose_announcement_was_lost_fails_the_wait_and_says_so";
        if !ctrlassist_test::can_make_pads(TEST) {
            return;
        }
        let (mut listener, _fillers) = overrun(&["input"]);
        assert!(format!("{listener:?}").starts_with("Announcements"));
        let pad = ctrlassist_test::FakePad::new("Announced Late", 0x1209, 0x5eed).unwrap();
        let error = listener
            .wait_for(&syspath_of(pad.event_node()))
            .unwrap_err();
        assert_eq!(NotAnnounced::of(&error), Some(NotAnnounced::Lost));
    }

    /// The same for a pad made through uhid, waited for by its binding.
    #[test]
    fn a_hid_pad_whose_announcement_was_lost_fails_the_wait_and_says_so() {
        use std::os::fd::AsFd as _;
        const TEST: &str = "a_hid_pad_whose_announcement_was_lost_fails_the_wait_and_says_so";
        if !ctrlassist_test::can_make_hid_pads(TEST) {
            return;
        }
        let (mut listener, _fillers) = overrun(&["hid", "input"]);
        let pad = ctrlassist_test::FakeDualSense::new(0x35).unwrap();
        let event = udev::Device::from_syspath(&syspath_of(pad.event_node())).unwrap();
        let hid = event.parent_with_subsystem("hid").unwrap().unwrap();
        let phys = hid.property_value("HID_PHYS").unwrap().to_str().unwrap();
        // Nothing is ever sent on it: the wait is udev's alone to end.
        let (quiet, _held) = std::os::unix::net::UnixStream::pair().unwrap();
        let error = listener.wait_for_hid(phys, quiet.as_fd()).unwrap_err();
        assert_eq!(NotAnnounced::of(&error), Some(NotAnnounced::Lost));
    }

    /// A HID pad's binding is heard with the pad under it, by a listener
    /// that lost nothing; and the wait gives its caller back its turn
    /// when the other descriptor has something to read.
    #[test]
    fn a_hid_pad_s_binding_is_heard_with_the_pad_under_it() {
        use std::io::Write as _;
        use std::os::fd::AsFd as _;
        const TEST: &str = "a_hid_pad_s_binding_is_heard_with_the_pad_under_it";
        if !ctrlassist_test::can_make_hid_pads(TEST) {
            return;
        }
        let mut listener = Announcements::listen(&["hid"]).unwrap();
        let pad = ctrlassist_test::FakeDualSense::new(0x36).unwrap();
        let node = pad.event_node().to_path_buf();
        let event = udev::Device::from_syspath(&syspath_of(&node)).unwrap();
        let hid = event.parent_with_subsystem("hid").unwrap().unwrap();
        let phys = hid.property_value("HID_PHYS").unwrap().to_str().unwrap();
        let (quiet, mut other) = std::os::unix::net::UnixStream::pair().unwrap();
        let bound = listener.wait_for_hid(phys, quiet.as_fd()).unwrap().unwrap();
        assert_eq!(bound.driver, "playstation");
        assert!(bound.raw.is_some(), "its raw node is under it: {bound:?}");
        assert!(
            bound.pads.iter().any(|found| found.node == node),
            "{bound:?}"
        );

        // Nothing more is announced of the pad, and the other side speaks.
        other.write_all(&[1]).unwrap();
        assert_eq!(listener.wait_for_hid(phys, quiet.as_fd()).unwrap(), None);
    }

    /// A driver may make two HID devices that say the one `phys`, as the
    /// Steam Controller's does: both bindings are given, one a call,
    /// though both were waiting when the listener was first read, and the
    /// one with the raw node under it is told from the other by that.
    #[test]
    fn both_bindings_at_one_phys_are_given_though_read_together() {
        use std::io::Write as _;
        use std::os::fd::AsFd as _;
        const TEST: &str = "both_bindings_at_one_phys_are_given_though_read_together";
        if !ctrlassist_test::can_make_steam_pads(TEST) {
            return;
        }
        let mut listener = Announcements::listen(&["hid"]).unwrap();
        let fake = ctrlassist_test::FakeSteamController::new().unwrap();
        let raw = fake.raw_node().unwrap();
        // Once udev is done with the raw node and the gamepad, it has
        // announced both bindings, and neither has been read yet.
        let _ = ctrlassist_test::may_open_once_udev_is_done(&raw, false);
        let gamepad = fake.gamepad().unwrap();
        let _ = ctrlassist_test::may_open_once_udev_is_done(&gamepad.event, false);
        // The other side speaks first, so that a binding that was lost
        // is a `None` here and not a wait without end.
        let (quiet, mut other) = std::os::unix::net::UnixStream::pair().unwrap();
        other.write_all(&[1]).unwrap();
        let first = listener
            .wait_for_hid(fake.phys(), quiet.as_fd())
            .unwrap()
            .unwrap();
        let second = listener
            .wait_for_hid(fake.phys(), quiet.as_fd())
            .unwrap()
            .unwrap();
        assert_eq!(first.driver, "hid-steam");
        assert_eq!(second.driver, "hid-steam");
        let raws: Vec<_> = [&first, &second]
            .iter()
            .filter_map(|bound| bound.raw.clone())
            .collect();
        assert_eq!(
            raws,
            [raw],
            "one of the two has the raw node: {first:?} {second:?}"
        );
        // And nothing is given twice.
        assert_eq!(
            listener.wait_for_hid(fake.phys(), quiet.as_fd()).unwrap(),
            None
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
        assert_eq!(NotAnnounced::of(&error), Some(NotAnnounced::Gone));
    }
}
