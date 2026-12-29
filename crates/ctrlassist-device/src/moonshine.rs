//! What is known of Moonshine, a game-streaming host, in the one place:
//! how the devices of one of its streams are told, and whose they are.
//!
//! Moonshine runs each streamed application in a sandbox with a `/dev`
//! of its own, and makes the client's controllers on the host as pads
//! through uhid. Every device of a stream carries the stream's *tag* at
//! the start of its `phys`, or of its HID device's where a HID driver
//! leaves an input device's own empty: `moonshine/<user>/<session>/`,
//! the user by number. Moonshine's udev rule closes a node so tagged to
//! everyone but the stream's user, or but that user's Moonshine. After
//! the tag a client's pad has its index, and a pad's address says the
//! same: `00:11:`, the user's number in two bytes, the index, `00`. A
//! session is named anew each time, so of one stream and the next only
//! the user is the same.
//!
//! This is the tag as the changes offered to Moonshine have it. Moonshine
//! as released has no user in it, and one stream's devices aren't told
//! from another user's.

use std::path::Path;

/// What starts the `phys` of every device of a Moonshine stream.
const MARKER: &str = "moonshine/";

/// What stands for the session in the tag of a stream known by its user
/// alone: no session of Moonshine's own is named so.
const STAND_IN_SESSION: &str = "moonshine";

/// What starts the address of every pad Moonshine makes for a client.
const ADDRESS: &str = "00:11:";

/// The name of the sink Moonshine makes in each session's PipeWire: what
/// the session's applications play to by default, and what the client
/// hears.
pub const SESSION_SINK: &str = "moonshine";

/// A Moonshine stream: a user's session of it, as its devices' tag says.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Stream {
    user: u32,
    tag: String,
}

impl Stream {
    /// The stream a device with `phys` is of, with what follows the tag,
    /// if it is one's: the tag whole, with a user's number and a session
    /// that isn't empty.
    #[must_use]
    pub fn of_phys(phys: &str) -> Option<(Self, &str)> {
        let mut parts = phys.strip_prefix(MARKER)?.splitn(3, '/');
        let (user, session, rest) = (parts.next()?, parts.next()?, parts.next()?);
        if session.is_empty() || user.is_empty() || !user.bytes().all(|byte| byte.is_ascii_digit())
        {
            return None;
        }
        let stream = Self {
            user: user.parse().ok()?,
            tag: format!("{MARKER}{user}/{session}/"),
        };
        Some((stream, rest))
    }

    /// The stream the pad at `event_node` is of, where it is a stream's
    /// own device: a client's pad, or one an application in the stream
    /// made. A virtual pad the daemon made for a stream carries the tag
    /// too and is no pad of the stream's.
    #[must_use]
    pub fn of_pad(event_node: &Path) -> Option<Self> {
        let name = event_node.file_name()?;
        let input = Path::new("/sys/class/input").join(name).join("device");
        let read = |file: &str| std::fs::read_to_string(input.join(file)).ok();
        Self::of_input(read("phys"), || read("device/uevent"))
    }

    /// The stream a pad is of, as [`of_pad`](Self::of_pad) has it, by
    /// what sysfs says of its input device: its `phys`, and where that is
    /// empty, the `HID_PHYS` of its HID device's `uevent`. Its tag alone
    /// says so: an address any pad may have says nothing.
    fn of_input(phys: Option<String>, uevent: impl FnOnce() -> Option<String>) -> Option<Self> {
        let own = phys
            .map(|phys| phys.trim().to_string())
            .filter(|phys| !phys.is_empty());
        let phys = own.or_else(|| {
            let uevent = uevent()?;
            let line = uevent
                .lines()
                .find_map(|line| line.strip_prefix("HID_PHYS="))?;
            Some(line.to_string())
        })?;
        let (stream, rest) = Self::of_phys(&phys)?;
        (!rest.starts_with(crate::OWN_MARKER)).then_some(stream)
    }

    /// The stream that the pad known as `id` would be of, where `id` is
    /// the address of a client's pad of the user numbered `user`: known
    /// before the pad has ever connected, as a profile names it. Only the
    /// user can be known then, Moonshine naming each session anew, so the
    /// session in its tag is a stand-in: a virtual pad made with it is
    /// closed by Moonshine's rule as the stream's own devices are, by the
    /// user alone, and taken into whichever of that user's streams it is
    /// named to. A pad of another user's, by the two bytes of the user's
    /// number the address has, is none of this one's.
    #[must_use]
    pub fn of_named(id: &str, user: u32) -> Option<Self> {
        let (theirs, _) = client_pad(id.strip_prefix("address:")?)?;
        (u32::from(theirs) == user & 0xffff).then(|| Self {
            user,
            tag: format!("{MARKER}{user}/{STAND_IN_SESSION}/"),
        })
    }

    /// The tag: what the `phys` of each of the stream's devices starts
    /// with, and of a virtual pad made for it.
    #[must_use]
    pub fn tag(&self) -> &str {
        &self.tag
    }

    /// The user whose stream it is, by number.
    #[must_use]
    pub const fn user(&self) -> u32 {
        self.user
    }
}

/// The user and the index of the client's pad with `address`, if it is
/// the address of a pad Moonshine made for a client: the user by number,
/// of which the address has the low two bytes.
#[must_use]
pub fn client_pad(address: &str) -> Option<(u16, u8)> {
    let bytes: Vec<u8> = address
        .strip_prefix(ADDRESS)?
        .split(':')
        .map(|byte| {
            let hex = byte.len() == 2 && byte.bytes().all(|digit| digit.is_ascii_hexdigit());
            u8::from_str_radix(byte, 16).ok().filter(|_| hex)
        })
        .collect::<Option<_>>()?;
    match bytes[..] {
        [high, low, index, 0] => Some((u16::from_be_bytes([high, low]), index)),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_tag_is_the_user_s_number_and_a_session_and_is_followed_by_something() {
        let (stream, rest) = Stream::of_phys("moonshine/1000/moonshine/0").unwrap();
        assert_eq!(
            (stream.user(), stream.tag()),
            (1000, "moonshine/1000/moonshine/")
        );
        assert_eq!(rest, "0");
        // What a HID driver adds after a client pad's index stays with it.
        let (stream, rest) = Stream::of_phys("moonshine/1001/test/1/input0").unwrap();
        assert_eq!(
            (stream.user(), stream.tag()),
            (1001, "moonshine/1001/test/")
        );
        assert_eq!(rest, "1/input0");
        // The tag alone names a stream, and nothing of it.
        let (_, rest) = Stream::of_phys("moonshine/1000/test/").unwrap();
        assert_eq!(rest, "");

        // As released, with no user; a user that is no number; no session;
        // the tag cut short; and another program's `phys`.
        for phys in [
            "moonshine/moonshine/0",
            "moonshine/alice/test/0",
            "moonshine/1000//0",
            "moonshine/1000/test",
            "moonshine/-1/test/0",
            "usb-0000:00:14.0-1/input0",
            "",
        ] {
            assert_eq!(Stream::of_phys(phys), None, "{phys}");
        }
    }

    #[test]
    fn a_virtual_pad_made_for_a_stream_is_the_daemon_s_own_and_no_pad_of_the_stream_s() {
        let (stream, _) = Stream::of_phys("moonshine/1000/test/0").unwrap();
        let made = format!("{}7/0", crate::sink::own_marker(Some(&stream)));
        assert_eq!(made, "moonshine/1000/test/ctrlassist/virtual/7/0");
        let (of, rest) = Stream::of_phys(&made).unwrap();
        assert_eq!(of, stream);
        assert!(rest.starts_with(crate::OWN_MARKER));
        let with_port = |port: &str| crate::Identifiers {
            name: "Pad".to_string(),
            bus: 3,
            vendor: 0x1209,
            product: 0x5eed,
            version: 1,
            address: None,
            serial: None,
            port: Some(port.to_string()),
            made_through_uinput: false,
        };
        assert!(with_port(&made).is_own_output());
        assert!(with_port(&format!("{}7/0", crate::sink::own_marker(None))).is_own_output());
        // A pad an application in the stream made, a client's pad, and a
        // pad whose `phys` only has the marker somewhere in it.
        assert!(!with_port("moonshine/1000/test/uinput0").is_own_output());
        assert!(!with_port("moonshine/1000/test/0").is_own_output());
        assert!(!with_port("usb-1/ctrlassist/virtual/7/0").is_own_output());
    }

    /// A pad is a stream's by its tag: on its input device's `phys`, or on
    /// its HID device's where a HID driver left that empty. An address
    /// says nothing: Moonshine as released gives every client's pad
    /// `00:11:22:33:<index>:00`, which a vendor's pad may have too, and
    /// such a pad with no tag of a user's is the desk's, hidden as any is.
    #[test]
    fn a_pad_is_a_stream_s_by_its_tag_and_not_by_its_address() {
        let of = |phys: &str, hid_phys: &str| {
            let uevent = format!("HID_NAME=Pad\nHID_PHYS={hid_phys}\nHID_UNIQ=00:11:22:33:00:00\n");
            Stream::of_input(Some(format!("{phys}\n")), || Some(uevent))
        };
        // A client's pad, by its HID device's tag, and one an application
        // in the stream made, by its own.
        let client = of("", "moonshine/1000/a1b2c3d4/0").unwrap();
        assert_eq!(
            (client.user(), client.tag()),
            (1000, "moonshine/1000/a1b2c3d4/")
        );
        let made_in_it = of("moonshine/1000/a1b2c3d4/uinput0", "").unwrap();
        assert_eq!(made_in_it, client);
        // The daemon's own virtual pad made for the stream is none of its
        // pads.
        let own = format!("{}7/0", crate::sink::own_marker(Some(&client)));
        assert_eq!(of(&own, ""), None);
        assert_eq!(of("", &own), None);

        // Moonshine as released, whose tag names no user, and a pad on a
        // cable: each with the address a client's pad has there.
        assert!(client_pad("00:11:22:33:00:00").is_some());
        assert_eq!(of("", "moonshine/a1b2c3d4/0"), None);
        assert_eq!(of("usb-0000:00:14.0-1/input0", ""), None);
        assert_eq!(of("", "usb-0000:00:14.0-1/input0"), None);
        assert_eq!(Stream::of_input(None, || None), None);
    }

    /// A virtual pad's `phys` fits what a device holds, for a stream of a
    /// user and a process each numbered as high as they go, with the
    /// session that stands in for one known by its user alone, longer than
    /// those Moonshine names, and each kind's ending; one that wouldn't is
    /// refused, not cut short.
    #[test]
    fn a_virtual_pad_s_phys_fits_a_device_or_is_refused() {
        let named = format!("moonshine/4294967295/{STAND_IN_SESSION}/0");
        let (stream, _) = Stream::of_phys(&named).unwrap();
        for tail in ["", "/input3", "/steam"] {
            let phys = crate::sink::own_phys_of(Some(&stream), 4_194_304, 9, tail).unwrap();
            assert!(phys.len() <= 63, "{phys}");
            assert!(phys.ends_with(tail));
            let (of, rest) = Stream::of_phys(&phys).unwrap();
            assert_eq!(of, stream);
            assert!(rest.starts_with(crate::OWN_MARKER));
        }
        assert_eq!(
            crate::sink::own_phys_of(None, 2_165_038, 12, "/input3").unwrap(),
            "ctrlassist/virtual/1aejy12/input3"
        );
        let (long, _) =
            Stream::of_phys("moonshine/1000/a-session-with-a-very-long-name/0").unwrap();
        let refused = crate::sink::own_phys_of(Some(&long), 1, 0, "/input3").unwrap_err();
        assert_eq!(refused.kind(), std::io::ErrorKind::InvalidInput);
    }

    /// A virtual pad's number is one no pad has had, where its `phys` has
    /// room for that, and otherwise the least none has now: a daemon that
    /// makes pads all day stays within the one digit a long tag leaves.
    #[test]
    fn a_virtual_pad_s_number_is_a_new_one_or_where_there_is_no_room_a_free_one() {
        let (long, _) = Stream::of_phys("moonshine/4294967295/moonshine/0").unwrap();
        // With room, never one a pad had before.
        let (first, _) = crate::sink::numbered(None, "/input3").unwrap();
        let had = first.get();
        drop(first);
        let (second, _) = crate::sink::numbered(None, "/input3").unwrap();
        assert!(second.get() > had);
        // With a long tag, a pad made after many have come and gone
        // still has a `phys` a device holds.
        for _ in 0..40 {
            drop(crate::sink::Number::fresh());
        }
        let (number, phys) = crate::sink::numbered(Some(&long), "/input3").unwrap();
        assert!(phys.len() <= 63, "{phys}");
        assert!(number.get() < 10, "{phys}");
    }

    #[test]
    fn a_client_pad_s_address_says_whose_it_is_and_which() {
        assert_eq!(client_pad("00:11:03:e8:00:00"), Some((1000, 0)));
        assert_eq!(client_pad("00:11:03:e9:0f:00"), Some((1001, 15)));
        // Named in a profile before it has ever connected, its stream is
        // known by the user it is of: this one's, or nobody's here. The
        // session in its tag stands in for whichever the user streams.
        let named = Stream::of_named("address:00:11:03:e8:00:00", 1000).unwrap();
        assert_eq!(
            (named.user(), named.tag()),
            (1000, "moonshine/1000/moonshine/")
        );
        assert_eq!(Stream::of_named("address:00:11:03:e8:00:00", 1001), None);
        assert_eq!(Stream::of_named("address:a4:53:85:12:34:56", 1000), None);
        assert_eq!(Stream::of_named("serial:054c:0ce6:x", 1000), None);
        // A user numbered past two bytes is told by the two it has.
        let long = Stream::of_named("address:00:11:03:e8:00:00", 0x0001_03e8).unwrap();
        assert_eq!(long.tag(), "moonshine/66536/moonshine/");
        for address in [
            "00:11:03:e8:00",
            "00:11:03:e8:00:01",
            "00:11:03:e8:00:00:00",
            "00:11:3:e8:00:00",
            "00:11:03:e8:+0:00",
            "02:ca:55:00:00:01",
            "a4:53:85:12:34:56",
        ] {
            assert_eq!(client_pad(address), None, "{address}");
        }
    }
}
