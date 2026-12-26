//! What a field of a profile stands at, as a person reads it: one text
//! for every interface.

use ctrlassist_protocol::profile::PadRef;

use super::i18n::gettext;
use super::labels::pad_label;
use crate::form::{Field, Kind};
use crate::{Pad, binding};

/// A pad as a field's value or a choice for one says it: its label, and
/// that it isn't connected.
#[must_use]
pub fn pad_value(pad: &Pad) -> String {
    let label = pad_label(pad);
    if pad.connected {
        label
    } else {
        gettext("{0} (not connected)").replace("{0}", &label)
    }
}

/// What `field` stands at with `value`, as a person reads it. `pads` are
/// the known pads, and `meant` the pad a part named by model has while
/// its setup runs or a start would give it, as
/// [`binding::pads_meant`] has it.
///
/// A choice by its label; a switch as on or off; a pad by its label, or
/// that none is chosen. A part named by model says the pad it means and
/// that any of its model would do, and with no such pad, the model by a
/// remembered pad's name or else by its numbers. A pad the daemon
/// doesn't know says so by its tag.
#[must_use]
pub fn field_value(field: &Field, value: &str, pads: &[Pad], meant: Option<&Pad>) -> String {
    match &field.kind {
        Kind::Choice { choices } => choices
            .iter()
            .find(|choice| choice.value == value)
            .map_or_else(|| value.to_string(), |choice| choice.label.clone()),
        Kind::Switch if value == "true" => gettext("On"),
        Kind::Switch => gettext("Off"),
        Kind::Pad if value.is_empty() => gettext("Not chosen"),
        Kind::Pad => match (binding::pad_named(value, pads), PadRef::parse(value)) {
            (Some(pad), _) => pad_value(pad),
            (None, Some(PadRef::Model(vendor, product))) => match meant {
                Some(pad) => gettext("{0} (any of its model)").replace("{0}", &pad_value(pad)),
                None => match pads
                    .iter()
                    .find(|pad| (pad.vendor, pad.product) == (vendor, product))
                {
                    // Translators: any pad of a model, by the name pads of the model go by, as in "Any DualSense Wireless Controller"
                    Some(known) => gettext("Any {0}").replace("{0}", &known.name),
                    None => gettext("Any pad of model {0}")
                        .replace("{0}", &format!("{vendor:04x}:{product:04x}")),
                },
            },
            (None, _) => gettext("{0} (not known)").replace("{0}", Pad::tag_of(value)),
        },
        // A number, and a kind a later daemon serves: as it is written.
        _ => value.to_string(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::form;

    fn pad(id: &str, name: &str, connected: bool) -> Pad {
        Pad {
            battery: None,
            id: id.to_string(),
            name: name.to_string(),
            vendor: 0x054c,
            product: 0x0ce6,
            connected,
            hidden: false,
            closed: false,
            setup: None,
            rumble: Some(true),
            identify: true,
            bus: None,
            connection: None,
        }
    }

    fn field(key: &str) -> Field {
        form::fields()
            .into_iter()
            .find(|field| field.key == key)
            .expect("a field of the form")
    }

    #[test]
    fn a_pad_field_says_its_pad_or_what_stands_in_its_place() {
        let primary = field("primary");
        let here = pad("address:0a:1b:2c:3d:4e:14", "DualSense", true);
        let away = pad("address:0a:1b:2c:3d:4e:15", "DualSense", false);
        let pads = [here.clone(), away.clone()];
        let says = |value: &str, meant: Option<&Pad>| field_value(&primary, value, &pads, meant);
        assert_eq!(says("", None), "Not chosen");
        assert_eq!(says(&here.id, None), "DualSense · 4e:14");
        assert_eq!(says(&away.id, None), "DualSense · 4e:15 (not connected)");
        assert_eq!(says("address:ff:ff:ff:ff:ff:ff", None), "ff:ff (not known)");
        // Any pad of a model: the pad it means, and that any would do.
        assert_eq!(
            says("model:054c:0ce6", Some(&here)),
            "DualSense · 4e:14 (any of its model)"
        );
        // With none it means, the model by a remembered pad's name, or
        // by its numbers where the daemon knows no pad of it.
        assert_eq!(says("model:054c:0ce6", None), "Any DualSense");
        assert_eq!(says("model:045e:0b12", None), "Any pad of model 045e:0b12");
    }

    #[test]
    fn a_choice_says_its_label_and_a_switch_on_or_off() {
        let mode = field(form::PRESET);
        assert_eq!(field_value(&mode, "toggle", &[], None), "Toggle");
        assert_eq!(field_value(&mode, "later", &[], None), "later");
        let switch = form::fields()
            .into_iter()
            .find(|field| field.kind == Kind::Switch)
            .expect("the form has a switch");
        assert_eq!(field_value(&switch, "true", &[], None), "On");
        assert_eq!(field_value(&switch, "false", &[], None), "Off");
        let number = form::fields()
            .into_iter()
            .find(|field| matches!(field.kind, Kind::Number { .. }))
            .expect("the form has a number");
        assert_eq!(field_value(&number, "3", &[], None), "3");
    }
}
