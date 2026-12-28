//! What an interface shows of the daemon's state, written once for the
//! settings window, the terminal interface, the tray and whatever shows
//! it next: values to decide by, and the text a person reads.
//!
//! Nothing here names a toolkit. A status has a [`Tone`] and a mark, and
//! an interface turns the tone into a color of its own. Logic goes by the
//! values and never by the text, which is translated.
//!
//! The text is in a gettext domain of this module's own, [`DOMAIN`],
//! looked up by name, so that a process's default domain is left alone.
//! A process that never takes its locale is shown the source strings.

mod amiss;
mod asking;
mod choices;
mod fields;
mod health;
mod i18n;
mod labels;
mod lists;
mod notices;
mod requests;
mod setups;
mod status;
mod under_way;

pub use amiss::{Amiss, amiss};
pub use asking::{Answered, Asking, InTurn, Spawn, TokioTask, TokioTasks};
pub use choices::{
    ControlChoice, PadAvailability, control_choices, pad_availability, swapped_part,
};
pub use fields::{field_value, pad_value};
pub use health::{Health, Presence, health, hider_health};
#[cfg(not(target_family = "wasm"))]
pub use i18n::bind_catalogs;
pub use i18n::{DOMAIN, collect_messages, take_messages};
pub use labels::{identity_name, pad_label, part_name, transport_name, virtual_pad_name};
pub use lists::{PadUse, listed_pads, listed_profiles, listed_setups, profiles_naming};
pub use notices::{Notice, NoticeKind, notice, reload_line};
#[cfg(feature = "client")]
pub use requests::perform;
pub use requests::{IDENTIFY, Lane, Outcome, Request};
pub use setups::{
    VirtualPad, listed_virtual_pads, part_value, profile_line, setup_line, virtual_pad_value,
};
pub use status::{Status, Tone, plan, profile_status, status};
pub use under_way::UnderWay;
