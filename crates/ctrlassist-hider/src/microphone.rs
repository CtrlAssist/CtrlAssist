//! Has the microphone of a DualSense on Bluetooth kept from being read as
//! its buttons.
//!
//! The kernel's driver takes the microphone's frames for the pad's sticks
//! and buttons, and what keeps them from it is a filter in the kernel,
//! whose loading takes a privilege. This service has none: it asks
//! `ctrlassist-mic-filter`, which systemd starts for the one request and
//! which ends once it has answered, and passes on what it was given.

use std::io::{self, Write};
use std::os::fd::{AsFd, OwnedFd};
use std::os::unix::net::UnixStream;
use std::path::Path;

use ctrlassist_hider::{Refusal, receive};
use tracing::warn;

/// Where the helper is asked when installed.
pub(crate) const SOCKET: &str = "/run/ctrlassist/mic-filter.sock";

/// How the kernel names a DualSense on Bluetooth among its HID devices: by
/// its bus, its vendor and its product, and then its own number.
const DUALSENSE: &str = "0005:054C:0CE6.";

/// The kernel's number for the HID device at `path` in sysfs, if it is a
/// DualSense on Bluetooth.
fn number(path: &Path) -> Option<u32> {
    let name = path.file_name()?.to_str()?;
    let number = name.strip_prefix(DUALSENSE)?;
    // Digits alone: a sign would be read as one.
    let digits = number.bytes().all(|digit| digit.is_ascii_hexdigit());
    u32::from_str_radix(number, 16).ok().filter(|_| digits)
}

/// What the helper at `socket` answers of the HID device numbered `id`:
/// the filter's attachment and its ring, or why not.
fn asked(socket: &Path, id: u32) -> io::Result<Result<[OwnedFd; 2], String>> {
    let mut helper = UnixStream::connect(socket)?;
    helper.write_all(&id.to_ne_bytes())?;
    let mut said = [0; 256];
    let (length, descriptors) = receive(helper.as_fd(), &mut said)?;
    match (said.get(..length), <[OwnedFd; 2]>::try_from(descriptors)) {
        (Some([0]), Ok(descriptors)) => Ok(Ok(descriptors)),
        (Some([1, why @ ..]), _) => Ok(Err(String::from_utf8_lossy(why).into_owned())),
        _ => Err(io::Error::from(io::ErrorKind::InvalidData)),
    }
}

/// Has the microphone of the pad whose HID device is at `parent` kept from
/// its driver, by the helper at `socket`.
pub(crate) fn kept(socket: &Path, parent: &Path) -> Result<[OwnedFd; 2], Refusal> {
    let id = number(parent).ok_or(Refusal::Unsupported)?;
    match asked(socket, id) {
        Ok(Ok(descriptors)) => Ok(descriptors),
        Ok(Err(why)) => {
            warn!(why, "a pad's microphone can't be kept from its driver");
            Err(Refusal::Failed)
        }
        Err(error) => {
            warn!(socket = %socket.display(), %error, "the helper that keeps a pad's microphone from its driver can't be asked");
            Err(Refusal::Failed)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Read;
    use std::os::unix::net::UnixListener;

    #[test]
    fn only_a_dualsense_on_bluetooth_has_a_number() {
        let at = |name: &str| number(&Path::new("/sys/devices/virtual/misc/uhid").join(name));
        assert_eq!(at("0005:054C:0CE6.1FC2"), Some(0x1fc2));
        for other in [
            "0003:054C:0CE6.0002",
            "0005:054C:05C4.0002",
            "0005:054C:0CE6.",
            "0005:054C:0CE6.+1",
            "input5",
        ] {
            assert_eq!(at(other), None, "{other}");
        }
        assert_eq!(number(Path::new("/")), None);
    }

    /// A helper that is asked once and answers `said`, with as many
    /// descriptors.
    fn answering(said: &'static [u8], descriptors: usize) -> Result<[OwnedFd; 2], Refusal> {
        let dir = std::env::temp_dir().join(format!(
            "ca-mic-{}-{:?}",
            std::process::id(),
            std::thread::current().id()
        ));
        let _ = std::fs::remove_file(&dir);
        let listener = UnixListener::bind(&dir).unwrap();
        let helper = std::thread::spawn(move || {
            let (mut client, _) = listener.accept().unwrap();
            let mut id = [0; 4];
            client.read_exact(&mut id).unwrap();
            assert_eq!(u32::from_ne_bytes(id), 0x1fc2);
            let null = std::fs::File::open("/dev/null").unwrap();
            let fds = vec![null.as_fd(); descriptors];
            if !said.is_empty() {
                ctrlassist_hider::send(client.as_fd(), said, &fds).unwrap();
            }
        });
        let kept = kept(&dir, Path::new("/sys/0005:054C:0CE6.1FC2"));
        helper.join().unwrap();
        std::fs::remove_file(&dir).unwrap();
        kept
    }

    #[test]
    fn what_the_helper_gives_is_passed_on_and_nothing_less() {
        answering(&[0], 2).unwrap();
        for (said, descriptors) in [
            (&[0][..], 1),
            (&[0], 0),
            (b"\x01the kernel doesn't take the filter", 0),
            (&[], 0),
            (&[9], 2),
        ] {
            assert_eq!(answering(said, descriptors).unwrap_err(), Refusal::Failed);
        }
        let nobody = Path::new("/nonexistent/mic-filter.sock");
        let pad = Path::new("/sys/0005:054C:0CE6.1FC2");
        assert_eq!(kept(nobody, pad).unwrap_err(), Refusal::Failed);
        let wired = Path::new("/sys/0003:054C:0CE6.1FC2");
        assert_eq!(kept(nobody, wired).unwrap_err(), Refusal::Unsupported);
    }
}
