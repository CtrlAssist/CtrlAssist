//! What a pad, a part and an identity are called when shown: one place,
//! so that a pad has one name on every interface.

use crate::{Identity, Pad};

/// The bus numbers the kernel gives the two a pad is usually on.
const BUS_USB: u16 = 3;
const BUS_BLUETOOTH: u16 = 5;

/// A part's name as a row says it: `primary` as "Primary". A profile
/// writes the name, so it is in no catalog.
#[must_use]
pub fn part_name(name: &str) -> String {
    let mut letters = name.chars();
    letters
        .next()
        .map(|first| first.to_uppercase().chain(letters).collect())
        .unwrap_or_default()
}

/// An identity as a sentence says it: `dualsense` as "DualSense". A
/// brand's name, the same in every language; one this version doesn't
/// know goes by what a profile writes.
#[must_use]
pub fn identity_name(id: &str) -> &str {
    match id {
        "xbox" => "Xbox",
        "dualsense" => "DualSense",
        "steam-controller" => "Steam Controller",
        other => other,
    }
}

/// The name a game sees a virtual pad of `identity` under, as the
/// daemon says it among `identities`, or the identity's own name where
/// the daemon hasn't said.
#[must_use]
pub fn virtual_pad_name(identities: &[Identity], identity: &str) -> String {
    identities
        .iter()
        .find(|known| known.id == identity)
        .map_or_else(
            || part_name(identity_name(identity)),
            |known| known.name.clone(),
        )
}

/// A pad's name with its tag, which tells it from another of its model:
/// "DualSense Wireless Controller · 4e:14". The name alone for a pad
/// that has no tag.
#[must_use]
pub fn pad_label(pad: &Pad) -> String {
    let tag = pad.tag();
    if tag.is_empty() {
        pad.name.clone()
    } else {
        format!("{} · {tag}", pad.name)
    }
}

/// How a pad is connected, by the name the transport goes by in every
/// language, or nothing where the daemon doesn't say or it is neither.
#[must_use]
pub fn transport_name(pad: &Pad) -> &'static str {
    match pad.bus {
        Some(BUS_USB) => "USB",
        Some(BUS_BLUETOOTH) => "Bluetooth",
        _ => "",
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pad(id: &str, bus: Option<u16>) -> Pad {
        Pad {
            battery: None,
            id: id.to_string(),
            name: "DualSense Wireless Controller".to_string(),
            vendor: 0x054c,
            product: 0x0ce6,
            connected: true,
            hidden: false,
            closed: false,
            setup: None,
            rumble: Some(true),
            identify: true,
            bus,
            connection: None,
        }
    }

    #[test]
    fn a_pad_is_labeled_by_its_name_and_its_tag_where_it_has_one() {
        assert_eq!(
            pad_label(&pad("address:0a:1b:2c:3d:4e:14", None)),
            "DualSense Wireless Controller · 4e:14"
        );
        assert_eq!(
            pad_label(&pad("model:054c:0ce6", None)),
            "DualSense Wireless Controller"
        );
    }

    #[test]
    fn a_transport_is_named_only_where_it_is_one_of_the_two() {
        assert_eq!(transport_name(&pad("address:aa", Some(3))), "USB");
        assert_eq!(transport_name(&pad("address:aa", Some(5))), "Bluetooth");
        assert_eq!(transport_name(&pad("address:aa", Some(6))), "");
        assert_eq!(transport_name(&pad("address:aa", None)), "");
    }

    #[test]
    fn a_virtual_pad_goes_by_the_daemon_s_name_for_it_or_its_identity_s() {
        let known = [Identity {
            id: "dualsense".to_string(),
            name: "DualSense Wireless Controller".to_string(),
            vendor: 0x054c,
            product: 0x0ce6,
            available: true,
        }];
        assert_eq!(
            virtual_pad_name(&known, "dualsense"),
            "DualSense Wireless Controller"
        );
        assert_eq!(
            virtual_pad_name(&[], "steam-controller"),
            "Steam Controller"
        );
        assert_eq!(virtual_pad_name(&[], "later"), "Later");
        assert_eq!(part_name("primary"), "Primary");
        assert_eq!(part_name(""), "");
    }
}
