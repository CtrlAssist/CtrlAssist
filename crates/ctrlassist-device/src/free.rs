//! A pad no setup has, told apart by its raw node: its lights blinked,
//! its motors run and, a DualSense on Bluetooth, a tone played, with its
//! kernel driver left bound and its event nodes as they are.
//!
//! The driver doesn't see what is written here, so what it shows is given
//! back by the same way. A game or Steam can light a free pad past its
//! driver too, which nothing here could know or give back: so a
//! DualSense's lightbar, the light a game most often sets, is left alone
//! and its player LEDs blink; a DualShock 4 has the lightbar alone.

use std::fs::{File, OpenOptions};
use std::io::{self, Write as _};
use std::os::fd::{AsFd as _, OwnedFd};
use std::path::{Path, PathBuf};

use ctrlassist_core::Level;

use crate::dualsense::{Composer, Kind, Lights};
use crate::sound::{Sound, Way};

/// A free pad's raw node, open to tell the pad apart by.
#[must_use = "dropping it stops the pad's motors and gives its lights back to its driver"]
#[derive(Debug)]
pub struct FreeNode {
    out: File,
    kind: Kind,
    composer: Composer,
    /// The HID device the node is of, whose LED devices say what its
    /// driver shows.
    device: PathBuf,
    sound: Sound,
    /// Whether the pad has been set to play by its speaker.
    routed: bool,
    /// The level its motors were last told.
    level: Level,
    /// Whether its lights were blinked and not given back since.
    blinked: bool,
}

impl Drop for FreeNode {
    fn drop(&mut self) {
        if self.blinked || self.level != Level::default() {
            let _ = self.give_back();
        }
    }
}

impl FreeNode {
    /// The raw node of the HID device that the event node at `syspath` in
    /// sysfs is of, if it has one: its place in sysfs and its node in
    /// `/dev`, to open it by or to find what was handed over open for it.
    #[must_use]
    pub fn node_of(syspath: &Path) -> Option<(PathBuf, PathBuf)> {
        syspath.ancestors().find_map(|above| {
            let nodes = std::fs::read_dir(above.join("hidraw")).ok()?;
            let node = nodes.filter_map(Result::ok).next()?;
            Some((node.path(), Path::new("/dev").join(node.file_name())))
        })
    }

    /// Opens the raw node of the pad whose event node is at `syspath` in
    /// sysfs: a DualSense's or a DualShock 4's.
    ///
    /// # Errors
    ///
    /// Fails if the pad has no raw node, if this user may not open it, or
    /// if it is of another pad than those.
    pub fn open(syspath: &Path) -> io::Result<Self> {
        let none = || io::Error::new(io::ErrorKind::NotFound, "the pad has no raw node");
        let (place, node) = Self::node_of(syspath).ok_or_else(none)?;
        let options = OpenOptions::new().read(true).write(true).clone();
        Self::from_fd(crate::open_node(&node, &place, &options)?.into())
    }

    /// Takes a pad's raw node that is open already, however it was come
    /// by: a DualSense's or a DualShock 4's.
    ///
    /// # Errors
    ///
    /// Fails if it is of another pad than those, or can't be asked.
    pub fn from_fd(raw: OwnedFd) -> io::Result<Self> {
        let out = File::from(raw);
        let kind = Kind::of(out.as_fd())?;
        // The HID device the node is of, by the node's own number.
        let stat = rustix::fs::fstat(&out)?;
        let (major, minor) = (
            rustix::fs::major(stat.st_rdev),
            rustix::fs::minor(stat.st_rdev),
        );
        Ok(Self {
            out,
            kind,
            composer: Composer::new(kind),
            device: PathBuf::from(format!("/sys/dev/char/{major}:{minor}/device")),
            sound: Sound::default(),
            routed: false,
            level: Level::default(),
            blinked: false,
        })
    }

    /// Whether the pad is a DualSense on Bluetooth, which plays a tone
    /// it is [fed](Self::play).
    #[must_use]
    pub fn plays(&self) -> bool {
        matches!(
            self.kind,
            Kind::DualSense {
                bluetooth: true,
                ..
            }
        )
    }

    fn write(
        &mut self,
        (report, length): ([u8; crate::dualsense::RAW_SIZE], usize),
    ) -> io::Result<()> {
        self.out.write_all(report.get(..length).unwrap_or(&report))
    }

    /// Runs the pad's motors at `level` from here on, with nothing else
    /// changed.
    ///
    /// # Errors
    ///
    /// Fails if the pad refuses the write.
    pub fn rumble(&mut self, level: Level) -> io::Result<()> {
        self.level = level;
        let report = self.composer.show(Lights::default(), level);
        self.write(report)
    }

    /// Shows the pad's lights on or off: a DualSense's player LEDs, all
    /// five, and a DualShock 4's lightbar, in white.
    ///
    /// # Errors
    ///
    /// Fails if the pad refuses the write.
    pub fn blink(&mut self, on: bool) -> io::Result<()> {
        let lights = match self.kind {
            Kind::DualSense { .. } => Lights {
                color: None,
                players: Some(if on { 0x1f } else { 0 }),
            },
            Kind::DualShock4 { .. } => Lights {
                color: Some(if on { [0xff; 3] } else { [0; 3] }),
                players: None,
            },
        };
        self.blinked = true;
        let report = self.composer.show(lights, self.level);
        self.write(report)
    }

    /// Gives the pad's lights back as its driver has them, where they
    /// were blinked, and stops its motors. Dropping this does as much.
    ///
    /// # Errors
    ///
    /// Fails if the pad refuses the write.
    pub fn give_back(&mut self) -> io::Result<()> {
        self.level = Level::default();
        let mut back = Lights::default();
        if std::mem::take(&mut self.blinked) {
            let driver = self.kind.driver_lights(Some(&self.device));
            match self.kind {
                Kind::DualSense { .. } => back.players = driver.players,
                Kind::DualShock4 { .. } => back.color = driver.color,
            }
        }
        let report = self.composer.show(back, self.level);
        self.write(report)
    }

    /// Plays one block of sound by the pad's speaker: a frame of Opus, as
    /// [`SoundFeed::play`](crate::SoundFeed::play) takes one. The pad is
    /// set to its speaker first, at a volume that is heard, and left so.
    ///
    /// # Errors
    ///
    /// Fails if the pad refuses a write.
    pub fn play(&mut self, heard: &[u8; 200]) -> io::Result<()> {
        if !std::mem::replace(&mut self.routed, true) {
            let report = self.composer.route(Way::Speaker, self.level);
            self.write(report)?;
        }
        let report = self.sound.heard(&[0; 64], Way::Speaker, heard);
        self.out.write_all(&report)
    }
}
