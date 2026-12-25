//! How a profile is, in a word: the interface model's status, which
//! every interface says alike, with the chip's tone the window draws it
//! in; and the names a row says a part and an identity by.

pub use ctrlassist::interface::Status;
use ctrlassist::interface::Tone;

/// The chip's tone a status's tone is drawn in, by the name the Slint
/// goes by, with `neutral` for the faint one.
#[must_use]
pub fn tone_name(tone: Tone) -> &'static str {
    match tone {
        Tone::Success => "success",
        Tone::Warn => "warn",
        Tone::Danger => "danger",
        Tone::Info => "info",
        Tone::Neutral => "neutral",
    }
}

/// A source's name as a row says it: `primary` as "Primary".
#[must_use]
pub fn capitalized(name: &str) -> String {
    let mut letters = name.chars();
    letters
        .next()
        .map(|first| first.to_uppercase().chain(letters).collect())
        .unwrap_or_default()
}

/// An identity as a sentence says it: `dualsense` as "DualSense".
#[must_use]
pub fn identity(id: &str) -> &str {
    match id {
        "xbox" => "Xbox",
        "dualsense" => "DualSense",
        "steam-controller" => "Steam Controller",
        other => other,
    }
}
