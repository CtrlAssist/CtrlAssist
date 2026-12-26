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
/// daemon says it among `identities`, cut as a pad's is where it is
/// long, or the identity's own name where the daemon hasn't said.
#[must_use]
pub fn virtual_pad_name(identities: &[Identity], identity: &str) -> String {
    identities
        .iter()
        .find(|known| known.id == identity)
        .map_or_else(
            || part_name(identity_name(identity)),
            |known| short_name(&known.name),
        )
}

/// The most of a pad's name its label shows, in characters. A kernel's
/// name for a pad can run to sixty, which widens a menu past the screen's
/// edge and wraps a tooltip's line; the usual names fit whole.
const NAME_MAX: usize = 32;

/// A pad's name cut to fit a label, with "…" for what was cut.
fn short_name(name: &str) -> String {
    if name.chars().count() <= NAME_MAX {
        return name.to_string();
    }
    let kept: String = name.chars().take(NAME_MAX - 1).collect();
    format!("{}…", kept.trim_end())
}

/// A pad's name with its tag, which tells it from another of its model:
/// "DualSense Wireless Controller · 4e:14". A long name is cut short,
/// the tag after it kept whole, so that the label fits a row of a menu
/// and a column of a terminal alike; the name alone for a pad that has
/// no tag.
#[must_use]
pub fn pad_label(pad: &Pad) -> String {
    let (name, tag) = (short_name(&pad.name), pad.tag());
    if tag.is_empty() {
        name
    } else {
        format!("{name} · {tag}")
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
        // A long name is cut, and its tag kept.
        let mut long = pad("address:0a:1b:2c:3d:4e:14", None);
        long.name = "Sony Interactive Entertainment DualSense Wireless Controller".to_string();
        assert_eq!(pad_label(&long), "Sony Interactive Entertainment… · 4e:14");
        long.name = "Nintendo Switch Pro Controller".to_string();
        assert_eq!(pad_label(&long), "Nintendo Switch Pro Controller · 4e:14");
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
        let long = [Identity {
            name: "Sony Interactive Entertainment DualSense Wireless Controller".to_string(),
            ..known[0].clone()
        }];
        assert_eq!(
            virtual_pad_name(&long, "dualsense"),
            "Sony Interactive Entertainment…"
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
