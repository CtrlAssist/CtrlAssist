//! How a profile is, in a word: one place, so that no two interfaces
//! disagree.

use ctrlassist_protocol::profile::{PadRef, Plan, Profile as Checked};

use super::i18n::gettext;
use crate::{Pad, Phase, Profile, Setup, binding};

/// How a profile is. Logic goes by this, and only [`word`](Self::word)
/// is shown, so a translated word can't change what an interface does.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Status {
    /// Its setup is on its way to running.
    Starting,
    /// Its setup runs, with its virtual pads there.
    Running,
    /// Its setup waits for a pad that left.
    Held,
    /// Its setup stopped working; stopping it clears it.
    Failed,
    /// Its pads are still to choose.
    NotSetUp,
    /// The daemon can't run it as it is written.
    Wrong,
    /// Every pad it names is connected and in no setup: started now, it
    /// would run.
    Ready,
    /// A pad it names is away, or in a setup.
    Waiting,
    /// A change an interface holds isn't a profile yet.
    Unfinished,
    /// Something an interface asked of it is still on its way: a change,
    /// a start, a copy or a delete.
    Saving,
    /// A change to it was kept, and the setup running it is taking it
    /// up, which may be a restart.
    Applying,
}

/// The tone a status is shown in. An interface has a color of its own
/// for each.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Tone {
    /// It is as it was asked to be.
    Success,
    /// It needs a look.
    Warn,
    /// It can't go on as it is.
    Danger,
    /// It is on its way, or could be.
    Info,
    /// Nothing to draw the eye.
    Neutral,
}

impl Status {
    /// The status of a profile whose setup is in `phase`.
    #[must_use]
    pub fn from_phase(phase: Phase) -> Self {
        match phase {
            Phase::Running => Self::Running,
            Phase::Held => Self::Held,
            Phase::Failed => Self::Failed,
            // Starting, and any phase a later daemon adds.
            _ => Self::Starting,
        }
    }

    /// The word a person reads.
    #[must_use]
    pub fn word(self) -> String {
        match self {
            Self::Starting => gettext("Starting"),
            Self::Running => gettext("Running"),
            Self::Held => gettext("Held"),
            Self::Failed => gettext("Failed"),
            Self::NotSetUp => gettext("Not set up"),
            Self::Wrong => gettext("Wrong"),
            Self::Ready => gettext("Ready"),
            Self::Waiting => gettext("Waiting"),
            Self::Unfinished => gettext("Unfinished"),
            Self::Saving => gettext("Saving…"),
            Self::Applying => gettext("Applying…"),
        }
    }

    /// The tone it is shown in.
    #[must_use]
    pub fn tone(self) -> Tone {
        match self {
            Self::Running => Tone::Success,
            Self::Held | Self::Unfinished => Tone::Warn,
            Self::Failed | Self::Wrong => Tone::Danger,
            Self::Starting | Self::Ready => Tone::Info,
            Self::NotSetUp | Self::Waiting | Self::Saving | Self::Applying => Tone::Neutral,
        }
    }

    /// Its mark in a list, each of a shape of its own so that none rests
    /// on its color, and a blank for one whose setup doesn't exist. A
    /// glyph, and so the same in every language.
    #[must_use]
    pub fn mark(self) -> &'static str {
        match self {
            Self::Starting => "⟳",
            Self::Running => "▶",
            Self::Held => "⏸",
            Self::Failed => "■",
            Self::NotSetUp => "○",
            Self::Wrong => "!",
            Self::Ready | Self::Waiting | Self::Unfinished | Self::Saving | Self::Applying => " ",
        }
    }

    /// Whether a setup of the profile exists, in whatever phase.
    #[must_use]
    pub fn has_setup(self) -> bool {
        matches!(
            self,
            Self::Starting | Self::Running | Self::Held | Self::Failed
        )
    }
}

/// The profile worked out, and whether its pads are still to choose.
/// The daemon keeps a preset that lacks only its pads, as not set up;
/// it is worked out here with stand-ins in their places, which are then
/// left out, so that the pads it does name can be told. Nothing for a
/// profile the daemon finds wrong.
#[must_use]
pub fn plan(profile: &Profile) -> Option<(Plan, bool)> {
    if let Ok(plan) = Checked::check(&profile.toml) {
        return Some((plan, false));
    }
    if profile.unset.is_empty() {
        return None;
    }
    let mut table: toml::Table = profile.toml.parse().ok()?;
    for (at, key) in profile.unset.iter().enumerate() {
        table.insert(
            key.clone(),
            toml::Value::String(format!("model:0000:{:04x}", at + 1)),
        );
    }
    let mut plan = Checked::check(&table.to_string()).ok()?;
    plan.sources
        .retain(|source| !profile.unset.contains(&source.name));
    Some((plan, true))
}

/// How the profile `name` is, for one an interface holds as well as one
/// the daemon keeps. `plan` is the profile worked out, or nothing for
/// one that can't be; `unset`, that its pads are still to choose.
///
/// A profile that runs says its setup's phase. One that doesn't is not
/// set up while its pads are still to choose, ready when every pad it
/// names is connected and in no setup, and waits for a pad otherwise.
#[must_use]
pub fn status(
    name: &str,
    plan: Option<&Plan>,
    unset: bool,
    setups: &[Setup],
    pads: &[Pad],
) -> Status {
    if let Some(setup) = setups.iter().find(|setup| setup.name == name) {
        return Status::from_phase(setup.phase);
    }
    if unset {
        return Status::NotSetUp;
    }
    let Some(plan) = plan else {
        return Status::Wrong;
    };
    // Each part a pad of its own, as a start would bind them.
    let parts: Vec<(&str, &PadRef)> = plan
        .sources
        .iter()
        .map(|source| (source.name.as_str(), &source.pad))
        .collect();
    if binding::is_ready(pads, &parts) {
        Status::Ready
    } else {
        Status::Waiting
    }
}

/// How the profile the daemon keeps is: as [`status`] has it, and wrong
/// where the daemon says something is wrong with it.
#[must_use]
pub fn profile_status(profile: &Profile, setups: &[Setup], pads: &[Pad]) -> Status {
    let unset = !profile.unset.is_empty();
    let wrong = profile.problem.is_some() && !unset;
    let plan = if wrong {
        None
    } else {
        plan(profile).map(|(plan, _)| plan)
    };
    status(&profile.name, plan.as_ref(), unset, setups, pads)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pad(id: &str, setup: Option<&str>) -> Pad {
        Pad {
            battery: None,
            id: id.to_string(),
            name: id.to_string(),
            vendor: 0x054c,
            product: 0x0ce6,
            connected: true,
            hidden: false,
            closed: false,
            setup: setup.map(str::to_string),
            rumble: Some(true),
            identify: true,
            bus: None,
            connection: None,
        }
    }

    fn profile(toml: &str, unset: &[&str], problem: Option<&str>) -> Profile {
        Profile {
            name: "couch".to_string(),
            toml: toml.to_string(),
            problem: problem.map(|message| crate::Problem {
                at: String::new(),
                message: message.to_string(),
            }),
            unset: unset.iter().map(|key| (*key).to_string()).collect(),
        }
    }

    /// Two parts named by one model are two pads of it: ready with two
    /// free, waiting with one.
    #[test]
    fn two_parts_of_one_model_need_two_free_pads_to_be_ready() {
        let toml =
            "mode = \"toggle\"\nprimary = \"model:054c:0ce6\"\nassist = \"model:054c:0ce6\"\n";
        let plan = Checked::check(toml).expect("a profile");
        let one = [pad("address:aa", None), pad("address:bb", Some("desk"))];
        assert_eq!(
            status("couch", Some(&plan), false, &[], &one),
            Status::Waiting
        );
        let two = [pad("address:aa", None), pad("address:bb", None)];
        assert_eq!(
            status("couch", Some(&plan), false, &[], &two),
            Status::Ready
        );
        // One this user may not open is no pad of the two.
        let mut closed = two;
        closed[1].closed = true;
        assert_eq!(
            status("couch", Some(&plan), false, &[], &closed),
            Status::Waiting
        );
    }

    /// A part named by model takes no pad another part names by its id,
    /// though it comes first in order: the daemon binds the parts named
    /// by id first. So the profile is ready with a second pad of the
    /// model, and waits without one.
    #[test]
    fn a_part_named_by_model_leaves_the_pads_named_by_id() {
        let toml =
            "mode = \"toggle\"\nassist = \"model:054c:0ce6\"\nprimary = \"serial:054c:0ce6:aa\"\n";
        let plan = Checked::check(toml).expect("a profile");
        let two = [
            pad("serial:054c:0ce6:aa", None),
            pad("serial:054c:0ce6:bb", None),
        ];
        assert_eq!(
            status("couch", Some(&plan), false, &[], &two),
            Status::Ready
        );
        let one = [pad("serial:054c:0ce6:aa", None)];
        assert_eq!(
            status("couch", Some(&plan), false, &[], &one),
            Status::Waiting
        );
    }

    /// A kept profile whose pads are still to choose is not set up,
    /// whatever else the daemon says of it; one it finds wrong is wrong,
    /// though it could be worked out here.
    #[test]
    fn a_kept_profile_is_not_set_up_before_it_is_wrong() {
        let whole = "mode = \"toggle\"\nprimary = \"address:aa\"\nassist = \"address:bb\"\n";
        let pads = [pad("address:aa", None), pad("address:bb", None)];
        assert_eq!(
            profile_status(&profile(whole, &[], None), &[], &pads),
            Status::Ready
        );
        assert_eq!(
            profile_status(&profile(whole, &[], Some("no such identity")), &[], &pads),
            Status::Wrong
        );
        let short = "mode = \"toggle\"\nprimary = \"address:aa\"\n";
        assert_eq!(
            profile_status(
                &profile(short, &["assist"], Some("assist: unset")),
                &[],
                &pads
            ),
            Status::NotSetUp
        );
        assert_eq!(
            profile_status(&profile("mode = 3\n", &[], None), &[], &pads),
            Status::Wrong
        );
    }

    /// Every status has a word, and only those of a setup say one
    /// exists.
    #[test]
    fn a_status_of_a_setup_says_one_exists() {
        for phase in [Phase::Starting, Phase::Running, Phase::Held, Phase::Failed] {
            assert!(Status::from_phase(phase).has_setup());
        }
        for status in [
            Status::Ready,
            Status::Waiting,
            Status::NotSetUp,
            Status::Wrong,
        ] {
            assert!(!status.has_setup());
            assert!(!status.word().is_empty());
        }
        assert_eq!(Status::Ready.tone(), Tone::Info);
        assert_eq!(Status::Held.mark(), "⏸");
    }
}
