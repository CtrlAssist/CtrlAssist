//! A pad's battery, as the kernel's driver says it.
//!
//! Every gamepad driver that knows a battery registers a power supply
//! under the pad's device: the PlayStation driver, `hid-steam`, and the
//! generic HID code for a pad whose descriptor declares one. So one
//! reader serves every kind of pad, and the level is the driver's own
//! reading of the pad's report. A pad made through uinput has none.
//!
//! The files are plain sysfs attributes, readable by anyone, a hidden
//! pad's too. Reading one asks the driver, which answers from what it
//! last kept; nothing is asked of the pad.

use std::path::{Path, PathBuf};

/// A pad's battery.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Battery {
    /// How full it is, 0 to 100.
    pub percent: u8,
    /// What it is doing.
    pub state: BatteryState,
}

/// What a pad's battery is doing, of what the kernel says in `status`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum BatteryState {
    /// The pad runs on it.
    Discharging,
    /// It is being charged.
    Charging,
    /// It is full.
    Full,
    /// The pad is on a charger that isn't charging it.
    NotCharging,
}

/// What a pad a setup reads by its raw node has said of its battery.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum BatterySaid {
    /// A PlayStation pad's report says something else of its battery
    /// than its last did. Its driver stays bound and has read the same
    /// report, so the kernel's reading is the one to read again: this
    /// only says when, for a kernel whose driver doesn't.
    Changed,
    /// A Steam Controller's own battery report, the kernel having no
    /// battery of the pad's while its raw node is held; nothing where the
    /// report's state is one this doesn't know.
    Level(Option<Battery>),
}

/// What a raw reader last read of its pad's battery, to tell a change by.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Mark {
    /// The byte of a PlayStation pad's report that holds it.
    Byte(u8),
    /// A Steam Controller's report, read.
    Level(Option<Battery>),
}

impl Mark {
    pub(crate) fn said(self) -> BatterySaid {
        match self {
            Self::Byte(_) => BatterySaid::Changed,
            Self::Level(level) => BatterySaid::Level(level),
        }
    }
}

/// How far above a pad's event node its device is looked for: the input
/// device, the directory that holds it, and the device both hang from,
/// with one more for a driver that puts its inputs a level down.
const ABOVE: usize = 4;

/// The battery of the pad whose event node is at `syspath` in sysfs, or
/// nothing where it has none, or its driver hasn't read it yet.
#[must_use]
pub fn battery_of(syspath: &Path) -> Option<Battery> {
    syspath
        .ancestors()
        .skip(1)
        .take(ABOVE)
        .find_map(supply_under)
        .and_then(|supply| read(&supply))
}

/// The power supply of the device at `device`, if it has one that is a
/// device's own and not the machine's.
fn supply_under(device: &Path) -> Option<PathBuf> {
    let mut supplies: Vec<PathBuf> = std::fs::read_dir(device.join("power_supply"))
        .ok()?
        .filter_map(Result::ok)
        .map(|entry| entry.path())
        .filter(|supply| is_a_devices(supply))
        .collect();
    supplies.sort();
    supplies.into_iter().next()
}

/// Whether the power supply at `supply` says it powers a device, as a
/// pad's does, and not the machine.
fn is_a_devices(supply: &Path) -> bool {
    attribute(supply, "scope").as_deref() == Some("Device")
}

/// What the power supply at `supply` says, or nothing where it doesn't
/// say a level and a state this knows: a driver that hasn't read its pad
/// yet says `Unknown`.
pub(crate) fn read(supply: &Path) -> Option<Battery> {
    if !is_a_devices(supply) {
        return None;
    }
    parse(
        attribute(supply, "capacity").as_deref(),
        attribute(supply, "status").as_deref(),
    )
}

/// A battery from the `capacity` and `status` a power supply says.
fn parse(capacity: Option<&str>, status: Option<&str>) -> Option<Battery> {
    let percent = capacity?
        .parse::<u8>()
        .ok()
        .filter(|percent| *percent <= 100)?;
    let state = match status? {
        "Discharging" => BatteryState::Discharging,
        "Charging" => BatteryState::Charging,
        "Full" => BatteryState::Full,
        "Not charging" => BatteryState::NotCharging,
        _ => return None,
    };
    Some(Battery { percent, state })
}

/// An attribute's value, without the newline sysfs ends it with.
fn attribute(supply: &Path, name: &str) -> Option<String> {
    std::fs::read_to_string(supply.join(name))
        .ok()
        .map(|value| value.trim_end().to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A made-up sysfs under the test's own directory: a pad's device
    /// with an event node, and a power supply saying `said` if any.
    fn pad(name: &str, said: Option<(&str, &str, &str)>) -> (PathBuf, PathBuf) {
        let root =
            std::env::temp_dir().join(format!("ctrlassist-battery-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let device = root.join("0005:054C:0CE6.0001");
        let event = device.join("input/input7/event3");
        std::fs::create_dir_all(&event).unwrap();
        if let Some((scope, capacity, status)) = said {
            let supply = device.join("power_supply/ps-controller-battery-test");
            std::fs::create_dir_all(&supply).unwrap();
            std::fs::write(supply.join("scope"), format!("{scope}\n")).unwrap();
            std::fs::write(supply.join("capacity"), format!("{capacity}\n")).unwrap();
            std::fs::write(supply.join("status"), format!("{status}\n")).unwrap();
        }
        (root, event)
    }

    #[test]
    fn a_pads_battery_is_what_its_power_supply_says() {
        let (root, event) = pad("says", Some(("Device", "15", "Discharging")));
        assert_eq!(
            battery_of(&event),
            Some(Battery {
                percent: 15,
                state: BatteryState::Discharging
            })
        );
        std::fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn a_pad_with_no_power_supply_has_no_battery() {
        let (root, event) = pad("none", None);
        assert_eq!(battery_of(&event), None);
        std::fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn the_machines_own_battery_is_not_a_pads() {
        let (root, event) = pad("machine", Some(("System", "80", "Discharging")));
        assert_eq!(battery_of(&event), None);
        std::fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn a_driver_that_has_not_read_its_pad_says_nothing() {
        let (root, event) = pad("unread", Some(("Device", "100", "Unknown")));
        assert_eq!(battery_of(&event), None);
        std::fs::remove_dir_all(root).unwrap();
    }

    /// A PlayStation pad's byte says only that its battery moved; a
    /// Steam Controller's report says the battery itself.
    #[test]
    fn what_a_raw_reader_kept_is_said_as_a_cue_or_as_a_level() {
        assert_eq!(Mark::Byte(0x15).said(), BatterySaid::Changed);
        let level = Some(Battery {
            percent: 42,
            state: BatteryState::Charging,
        });
        assert_eq!(Mark::Level(level).said(), BatterySaid::Level(level));
        assert_eq!(Mark::Level(None).said(), BatterySaid::Level(None));
    }

    #[test]
    fn each_state_the_kernel_says_is_read() {
        let state = |status| parse(Some("40"), Some(status)).map(|battery| battery.state);
        assert_eq!(state("Charging"), Some(BatteryState::Charging));
        assert_eq!(state("Full"), Some(BatteryState::Full));
        assert_eq!(state("Not charging"), Some(BatteryState::NotCharging));
        assert_eq!(state("Discharging"), Some(BatteryState::Discharging));
        assert_eq!(parse(Some("101"), Some("Full")), None);
        assert_eq!(parse(Some("full"), Some("Full")), None);
        assert_eq!(parse(None, Some("Full")), None);
    }
}
