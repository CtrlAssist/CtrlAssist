//! How a profile is, in a word: the interface model's status, which
//! every interface says alike, with the chip's tone the window draws it
//! in.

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
