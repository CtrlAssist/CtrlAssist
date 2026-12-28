//! A pad's battery as the window shows it: an icon from the desktop's
//! theme where a dot stood, and the level in words in the pad's detail.
//!
//! Breeze's symbolic icons name their colors by role, a class on each
//! part: the body is text, a charging mark positive, an empty battery
//! negative. The roles are given the window's own colors here as an icon
//! is loaded, so that an icon is right on the window's light theme and
//! its dark one whatever the desktop's icon theme draws for, and says a
//! low level by the window's warning and danger colors. An icon of a
//! theme with no such roles is left as it is, for the window to tint.

use std::cell::RefCell;
use std::collections::HashMap;

use ctrlassist::{Battery, BatteryState};

use crate::platform::{self, IconFile, IconForm, gettext};

/// The battery in words: its level, and what it is doing where it is on
/// a charger.
pub(crate) fn words(battery: Battery) -> String {
    let percent = battery.percent.to_string();
    match battery.state {
        BatteryState::Charging => gettext("{0}%, charging"),
        BatteryState::Full => gettext("{0}%, full"),
        BatteryState::NotCharging => gettext("{0}%, not charging"),
        _ => gettext("{0}%"),
    }
    .replace("{0}", &percent)
}

/// The names a theme may have the battery's icon under: Breeze's, by the
/// ten KDE Plasma shows a level by; then Adwaita's and Yaru's for the
/// same ten; then any battery at all.
fn names(battery: Battery) -> Vec<String> {
    let level = battery.icon_level();
    let charging = battery.has_charging_icon();
    let breeze = format!(
        "battery-{level:03}{}",
        if charging { "-charging" } else { "" }
    );
    let adwaita = match (level, charging) {
        (100, true) => "battery-level-100-charged".to_string(),
        (level, true) => format!("battery-level-{level}-charging"),
        (level, false) => format!("battery-level-{level}"),
    };
    vec![breeze, adwaita, "battery".to_string()]
}

/// A pad's own icon, for one with no battery.
const PAD: &[&str] = &["input-gamepad", "input-gaming", "applications-games"];

/// The window's colors for an icon's roles, as `theme.slint` has them:
/// text on its dark theme and on its light one, and the three that are
/// the same on both.
const TEXT: [&str; 2] = ["#fcfcfc", "#232629"];
const POSITIVE: &str = "#27ae60";
const WARNING: &str = "#f67400";
const NEGATIVE: &str = "#da4453";

/// How low a battery is, by the level its icon shows: "danger" when all
/// but empty, "warn" at the step above, and nothing otherwise. The tone
/// an icon with no roles is tinted by.
pub(crate) fn tone(battery: Option<Battery>) -> &'static str {
    match battery.map(|battery| battery.icon_level()) {
        Some(0 | 10) => "danger",
        Some(20) => "warn",
        _ => "",
    }
}

/// The color of a battery's body, by [`tone`]: the window's danger
/// color, its warning color, or its text.
fn body(battery: Option<Battery>, text: &'static str) -> &'static str {
    match tone(battery) {
        "danger" => NEGATIVE,
        "warn" => WARNING,
        _ => text,
    }
}

/// An icon's SVG with its roles given colors: a style sheet after the
/// icon's own, whose rules for the same classes it overrides. Nothing
/// for an icon that names no role.
fn recolored(svg: &str, body: &str) -> Option<String> {
    if !svg.contains("ColorScheme-") {
        return None;
    }
    let at = svg.rfind("</svg>")?;
    let (before, after) = svg.split_at(at);
    Some(format!(
        "{before}<style type=\"text/css\">.ColorScheme-Text{{color:{body};}}\
         .ColorScheme-PositiveText{{color:{POSITIVE};}}\
         .ColorScheme-NegativeText{{color:{body_low};}}</style>{after}",
        body_low = if body == WARNING { WARNING } else { NEGATIVE },
    ))
}

/// An icon for the window's dark theme and for its light one, and
/// whether it is plain.
pub(crate) type Icons = ([slint::Image; 2], bool);

thread_local! {
    /// Each icon asked for, by the names it was looked for under: as
    /// it was found, or empty until it is.
    static LOADED: RefCell<HashMap<Vec<String>, Icons>> = RefCell::default();
    /// What is told that an icon was found after the rows that wanted
    /// it were made.
    static ON_FOUND: RefCell<Option<Box<dyn Fn()>>> = RefCell::default();
}

/// Has `told` called each time an icon is found after it was asked
/// for, as in a browser, where it is fetched: for the rows that were
/// made without it to be made again.
#[cfg_attr(
    not(target_family = "wasm"),
    expect(
        dead_code,
        reason = "a desktop's icons are found as they are asked for"
    )
)]
pub(crate) fn on_found(told: impl Fn() + 'static) {
    ON_FOUND.set(Some(Box::new(told)));
}

/// The icon that stands beside how a pad is, for the window's dark
/// theme and for its light one, and whether it is plain, its theme
/// naming no roles to color: its battery's, or a pad's for one with
/// none. Empty where the theme has neither, and until it is found.
/// Each is looked for once.
pub(crate) fn icons(battery: Option<Battery>) -> Icons {
    let names = battery.map_or_else(|| PAD.iter().map(ToString::to_string).collect(), names);
    if let Some(loaded) = LOADED.with_borrow(|loaded| loaded.get(&names).cloned()) {
        return loaded;
    }
    let empty = ([slint::Image::default(), slint::Image::default()], true);
    LOADED.with_borrow_mut(|loaded| loaded.insert(names.clone(), empty));
    // Whether this is still waiting for it: a desktop finds it before
    // the search returns, and nothing then needs telling.
    let waiting = std::rc::Rc::new(std::cell::Cell::new(true));
    let (kept, late) = (names.clone(), std::rc::Rc::clone(&waiting));
    let looked_for: Vec<&str> = names.iter().map(String::as_str).collect();
    platform::with_icon(&looked_for, IconForm::Symbolic, move |found| {
        let Some(found) = found else { return };
        let [dark, light] = TEXT.map(|text| colored(&found, body(battery, text)));
        let plain = dark.1;
        LOADED.with_borrow_mut(|loaded| loaded.insert(kept, ([dark.0, light.0], plain)));
        if !late.get() {
            ON_FOUND.with_borrow(|told| {
                if let Some(told) = told {
                    told();
                }
            });
        }
    });
    waiting.set(false);
    LOADED.with_borrow(|loaded| loaded.get(&names).cloned().unwrap_or_default())
}

/// The icon `found` with its roles colored, and whether it had none.
fn colored(found: &IconFile, body: &str) -> (slint::Image, bool) {
    let recolored = found.svg.as_deref().and_then(|svg| recolored(svg, body));
    match recolored {
        Some(svg) => (
            slint::Image::load_from_svg_data(svg.as_bytes()).unwrap_or_default(),
            false,
        ),
        None => (found.image.clone(), true),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn battery(percent: u8, state: BatteryState) -> Battery {
        Battery { percent, state }
    }

    #[test]
    fn a_found_icon_s_roles_are_colored_and_one_with_none_is_left_plain() {
        let svg = |class: &str| {
            format!(
                "<svg xmlns=\"http://www.w3.org/2000/svg\" viewBox=\"0 0 16 16\">\
                 <path class=\"{class}\" fill=\"currentColor\" d=\"M0 0h16v16H0z\"/></svg>"
            )
        };
        let found = |text: String| IconFile {
            image: slint::Image::load_from_svg_data(text.as_bytes()).unwrap(),
            svg: Some(text),
        };
        let (colored_icon, plain) = colored(&found(svg("ColorScheme-Text")), WARNING);
        assert!(!plain);
        assert_eq!(colored_icon.size().width, 16);
        // No roles to color, or not an SVG at all: as it was found.
        let (_, plain) = colored(&found(svg("other")), WARNING);
        assert!(plain);
        let pixels = IconFile {
            image: slint::Image::default(),
            svg: None,
        };
        assert!(colored(&pixels, WARNING).1);
    }

    #[test]
    fn a_battery_is_said_as_its_level_and_what_it_is_doing() {
        assert_eq!(words(battery(65, BatteryState::Discharging)), "65%");
        assert_eq!(words(battery(25, BatteryState::Charging)), "25%, charging");
        assert_eq!(words(battery(100, BatteryState::Full)), "100%, full");
        assert_eq!(
            words(battery(60, BatteryState::NotCharging)),
            "60%, not charging"
        );
    }

    /// Breeze's name first, by the ten Plasma shows, then GNOME's for the
    /// same ten, whose full battery on a charger has a name of its own.
    #[test]
    fn an_icon_is_asked_for_by_each_theme_s_name_for_it() {
        assert_eq!(
            names(battery(15, BatteryState::Discharging)),
            ["battery-020", "battery-level-20", "battery"]
        );
        assert_eq!(
            names(battery(25, BatteryState::Charging)),
            [
                "battery-030-charging",
                "battery-level-30-charging",
                "battery"
            ]
        );
        assert_eq!(
            names(battery(100, BatteryState::Full)),
            [
                "battery-100-charging",
                "battery-level-100-charged",
                "battery"
            ]
        );
        assert_eq!(
            names(battery(5, BatteryState::NotCharging)),
            ["battery-000", "battery-level-0", "battery"]
        );
    }

    /// A battery all but empty is the danger color, the step above the
    /// warning color, and any other the window's text, as a pad's icon is.
    #[test]
    fn a_low_battery_is_colored_by_how_low_it_is() {
        let of = |percent| {
            let battery = Some(battery(percent, BatteryState::Discharging));
            (tone(battery), body(battery, TEXT[0]))
        };
        assert_eq!(of(5), ("danger", NEGATIVE));
        assert_eq!(of(14), ("danger", NEGATIVE));
        assert_eq!(of(15), ("warn", WARNING));
        assert_eq!(of(24), ("warn", WARNING));
        assert_eq!(of(25), ("", TEXT[0]));
        assert_eq!(of(100), ("", TEXT[0]));
        assert_eq!((tone(None), body(None, TEXT[1])), ("", TEXT[1]));
    }

    /// An icon that names its colors by role is given the window's, by a
    /// style sheet after its own; one that names none is left alone.
    #[test]
    fn an_icon_s_roles_are_given_the_window_s_colors() {
        let breeze = "<svg><style>.ColorScheme-Text{color:#fcfcfc;}</style>\
                      <path class=\"ColorScheme-Text\" fill=\"currentColor\"/></svg>";
        let colored = recolored(breeze, WARNING).unwrap();
        let ours = colored.rfind(".ColorScheme-Text{color:#f67400;}").unwrap();
        assert!(ours > colored.find("#fcfcfc").unwrap(), "{colored}");
        assert!(colored.contains(".ColorScheme-PositiveText{color:#27ae60;}"));
        assert!(colored.ends_with("</svg>"));
        assert_eq!(
            recolored("<svg><path fill=\"#2e3436\"/></svg>", TEXT[0]),
            None
        );
    }

    /// The colors are the window's own, which are written in its theme.
    #[test]
    fn the_colors_are_the_window_theme_s() {
        let theme = include_str!("../../ctrlassist-gui/ui/theme.slint");
        for color in [TEXT[0], TEXT[1], POSITIVE, WARNING, NEGATIVE] {
            assert!(theme.contains(color), "{color} isn't in theme.slint");
        }
    }
}
