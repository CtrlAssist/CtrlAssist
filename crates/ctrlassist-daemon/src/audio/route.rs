//! Which links a virtual pad's audio comes to, as plain data: what the
//! setups want on one side, what PipeWire has on the other, and the links
//! there should be between the two. Nothing here speaks to PipeWire.

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

use super::Feed;
use super::carry::To;

/// One virtual pad's audio, as its setup wants it now.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Voice {
    /// The name PipeWire knows its sink by, which the user's volume and
    /// choice of it are kept under.
    pub(crate) output: String,
    /// The name PipeWire knows its source by.
    pub(crate) input: String,
    /// What the desktop shows both as.
    pub(crate) title: String,
    /// The pads whose speakers its sound reaches, by id.
    pub(crate) speakers: Vec<String>,
    /// The pads whose microphones it hears, by id.
    pub(crate) microphones: Vec<String>,
    /// The pads whose actuators its sound for them drives, by id.
    pub(crate) haptics: Vec<String>,
}

impl Voice {
    /// The audio of the virtual pad `sink` of `setup`, joined to nothing
    /// yet. `alone` says it is the setup's only virtual pad, which then
    /// goes by the setup's name.
    pub(crate) fn new(setup: &str, sink: &str, alone: bool) -> Self {
        Self {
            output: format!("ctrlassist_output.{setup}.{sink}"),
            input: format!("ctrlassist_input.{setup}.{sink}"),
            title: if alone {
                format!("CtrlAssist {setup}")
            } else {
                format!("CtrlAssist {setup}: {sink}")
            },
            speakers: Vec::new(),
            microphones: Vec::new(),
            haptics: Vec::new(),
        }
    }
}

/// Everything the running setups want of PipeWire.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct Wanted {
    /// Every virtual pad with audio.
    pub(crate) voices: Vec<Voice>,
    /// Every pad an audio node of theirs names, whether it is joined now
    /// or not, and any other their sound for the actuators reaches: its
    /// id, and its event node.
    pub(crate) pads: BTreeMap<String, PathBuf>,
    /// The ones of them that take their sound from the daemon and not
    /// from a link, having no sound card for one, and how.
    pub(crate) feeds: BTreeMap<String, Feed>,
    /// The sink whose sound each virtual pad's actuators also play, by its
    /// name: a stream's session's own, which its applications play to.
    pub(crate) fed_from: Option<String>,
    /// How many times a setup with audio has started or changed its
    /// profile. Once the client has failed it is tried again only when
    /// this moves on.
    pub(crate) attempt: u64,
}

impl Wanted {
    /// Whom each sink's sound is to be carried to, by the sink's name: the
    /// pads that feel or hear it and have a feed. A pad is fed by one sink
    /// at a time, the first of those that reach it, since its reports come
    /// at its own pace and hold one sound.
    pub(super) fn carried(&self) -> BTreeMap<&str, Vec<To>> {
        let mut carried = BTreeMap::new();
        let mut fed = BTreeSet::new();
        for voice in &self.voices {
            let to: Vec<To> = self
                .feeds
                .iter()
                .filter_map(|(pad, feed)| {
                    let felt = voice.haptics.contains(pad);
                    let heard = voice.speakers.contains(pad);
                    ((felt || heard) && fed.insert(pad)).then(|| To {
                        feed: feed.clone(),
                        felt,
                        heard,
                    })
                })
                .collect();
            if !to.is_empty() {
                carried.insert(voice.output.as_str(), to);
            }
        }
        carried
    }
}

/// One port of a node.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct Port {
    pub(super) node: u32,
    /// Whether sound leaves the node by it.
    pub(super) out: bool,
    /// Its channel, in PipeWire's words.
    pub(super) channel: String,
    /// Whether it gives what a sink is played, and not what a source
    /// hears.
    pub(super) monitor: bool,
}

/// One node that belongs to a sound card.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct CardNode {
    pub(super) device: u32,
    /// Its `media.class`.
    pub(super) class: String,
}

/// What PipeWire has, by its own ids.
#[derive(Debug, Default)]
pub(super) struct World {
    /// The USB device each sound card is on, for the ones on USB.
    pub(super) cards: BTreeMap<u32, PathBuf>,
    pub(super) nodes: BTreeMap<u32, CardNode>,
    pub(super) ports: BTreeMap<u32, Port>,
    /// The sinks of no sound card, by their names.
    pub(super) sinks: BTreeMap<u32, String>,
}

/// One link: the output and the input it joins, each a node and its port.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(super) struct Link {
    pub(super) from: (u32, u32),
    pub(super) to: (u32, u32),
}

/// One of the two pairs of channels a DualSense's card plays.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Pair {
    /// What is heard: the speaker or the headphones, and a microphone's.
    Heard,
    /// What is felt: the left actuator and the right.
    Felt,
}

impl Pair {
    /// Which sides of this pair a channel is: the left, the right.
    fn sides(self, channel: &str) -> (bool, bool) {
        match (self, channel) {
            // A card in PipeWire's `pro-audio` profile has its channels
            // numbered.
            (Self::Heard, "FL" | "AUX0") | (Self::Felt, "RL" | "AUX2") => (true, false),
            (Self::Heard, "FR" | "AUX1") | (Self::Felt, "RR" | "AUX3") => (false, true),
            (Self::Heard, "MONO") => (true, true),
            _ => (false, false),
        }
    }
}

impl World {
    /// What went with the object `id`.
    pub(super) fn gone(&mut self, id: u32) {
        self.cards.remove(&id);
        self.nodes.remove(&id);
        self.ports.remove(&id);
        self.sinks.remove(&id);
    }

    /// The nodes of `class` on the sound card of the USB device `usb`.
    fn of_pad<'a>(&'a self, usb: &'a Path, class: &'a str) -> impl Iterator<Item = u32> + 'a {
        self.nodes
            .iter()
            .filter(move |(_, node)| {
                node.class == class && self.cards.get(&node.device).is_some_and(|at| at == usb)
            })
            .map(|(id, _)| *id)
    }

    /// The ports of `node` on the side asked for.
    fn ports_of(&self, node: u32, out: bool) -> impl Iterator<Item = (u32, &Port)> {
        self.ports
            .iter()
            .filter(move |(_, port)| port.node == node && port.out == out)
            .map(|(id, port)| (*id, port))
    }

    /// The links that carry one `pair` of `from`'s channels to the same
    /// pair of `to`'s, side by side: none where either hasn't that pair, as
    /// a card that isn't a DualSense's has no actuators. `monitor` says
    /// which of `from`'s outputs are meant, where it is a sink.
    fn join(&self, pair: Pair, from: u32, monitor: bool, to: u32) -> impl Iterator<Item = Link> {
        self.join_across((pair, pair), from, monitor, to)
    }

    /// The links that carry the first of `pairs` of `from`'s channels to
    /// the second of `to`'s, left to left and right to right.
    fn join_across(
        &self,
        (pair, into): (Pair, Pair),
        from: u32,
        monitor: bool,
        to: u32,
    ) -> impl Iterator<Item = Link> {
        self.ports_of(from, true)
            .filter(move |(_, port)| port.monitor == monitor)
            .flat_map(move |(out, port)| {
                let (left, right) = pair.sides(&port.channel);
                self.ports_of(to, false)
                    .filter(move |(_, port)| {
                        let sides = into.sides(&port.channel);
                        (left && sides.0) || (right && sides.1)
                    })
                    .map(move |(into, _)| Link {
                        from: (from, out),
                        to: (to, into),
                    })
            })
    }

    /// Every link there should be now. `made` has the id of each node of
    /// ours that is there, by its name, `usb` the USB device of each pad
    /// that is on one, by its id, and `fed_from` the name of a sink whose
    /// sound each virtual pad's actuators also play: its front pair into
    /// their sink's rear pair.
    pub(super) fn links(
        &self,
        voices: &[Voice],
        made: &BTreeMap<String, u32>,
        usb: &BTreeMap<String, PathBuf>,
        fed_from: Option<&str>,
    ) -> BTreeSet<Link> {
        let mut links = BTreeSet::new();
        let feeder = fed_from.and_then(|name| {
            let (id, _) = self.sinks.iter().find(|(_, sink)| *sink == name)?;
            Some(*id)
        });
        for voice in voices {
            if let Some(&ours) = made.get(&voice.output) {
                if let Some(feeder) = feeder {
                    links.extend(self.join_across((Pair::Heard, Pair::Felt), feeder, true, ours));
                }
                for (pair, pads) in [(Pair::Heard, &voice.speakers), (Pair::Felt, &voice.haptics)] {
                    for usb in pads.iter().filter_map(|pad| usb.get(pad)) {
                        for card in self.of_pad(usb, "Audio/Sink") {
                            links.extend(self.join(pair, ours, true, card));
                        }
                    }
                }
            }
            if let Some(&ours) = made.get(&voice.input) {
                for usb in voice.microphones.iter().filter_map(|pad| usb.get(pad)) {
                    for microphone in self.of_pad(usb, "Audio/Source") {
                        links.extend(self.join(Pair::Heard, microphone, false, ours));
                    }
                }
            }
        }
        links
    }

    /// Whether each of `pads` has a sound card, with `usb` the USB device
    /// of each that is on one.
    pub(super) fn with_cards(
        &self,
        pads: &BTreeMap<String, PathBuf>,
        usb: &BTreeMap<String, PathBuf>,
    ) -> BTreeMap<String, bool> {
        let has = |pad| {
            let usb = usb.get(pad);
            usb.is_some_and(|usb| self.cards.values().any(|at| at == usb))
        };
        pads.keys().map(|pad| (pad.clone(), has(pad))).collect()
    }
}

/// The USB device a place in sysfs is on: the nearest directory above it
/// that has a device number. None for what isn't on USB, a pad on
/// Bluetooth and a virtual pad among them.
pub(super) fn usb_device(place: &Path) -> Option<PathBuf> {
    let place = std::fs::canonicalize(place).ok()?;
    place
        .ancestors()
        .find(|above| above.join("devnum").exists())
        .map(Path::to_path_buf)
}

/// ALSA's number of the sound card at a place in sysfs, which ends in
/// `card2` for its second.
pub(super) fn card_number(place: &Path) -> Option<u32> {
    place
        .file_name()?
        .to_str()?
        .strip_prefix("card")?
        .parse()
        .ok()
}

/// The USB device each of `pads` is on, for the ones on USB, by their
/// event nodes. `input` is where sysfs lists those.
pub(super) fn usb_devices(
    pads: &BTreeMap<String, PathBuf>,
    input: &Path,
) -> BTreeMap<String, PathBuf> {
    pads.iter()
        .filter_map(|(id, node)| {
            let usb = usb_device(&input.join(node.file_name()?))?;
            Some((id.clone(), usb))
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    const OURS_OUT: u32 = 10;
    const OURS_IN: u32 = 11;

    fn usb(port: u32) -> PathBuf {
        PathBuf::from(format!("/sys/devices/usb1/1-{port}"))
    }

    fn add_ports(world: &mut World, node: u32, out: bool, monitor: bool, channels: &[&str]) {
        for channel in channels {
            // A port's id says whose it is: the node's, then its place.
            let id = node * 100 + u32::try_from(world.ports.len()).unwrap();
            let channel = (*channel).to_string();
            world.ports.insert(
                id,
                Port {
                    node,
                    out,
                    channel,
                    monitor,
                },
            );
        }
    }

    /// A DualSense on the USB port `port`, as PipeWire lists one.
    fn dualsense(world: &mut World, port: u32) {
        let (device, sink, source) = (port * 10 + 10, port * 10 + 11, port * 10 + 12);
        world.cards.insert(device, usb(port));
        for (node, class) in [(sink, "Audio/Sink"), (source, "Audio/Source")] {
            let class = class.to_string();
            world.nodes.insert(node, CardNode { device, class });
        }
        add_ports(world, sink, false, false, &["FL", "FR", "RL", "RR"]);
        add_ports(world, sink, true, true, &["FL", "FR", "RL", "RR"]);
        add_ports(world, source, true, false, &["FL", "FR"]);
    }

    /// Two DualSenses, and a virtual pad's two nodes.
    fn world() -> World {
        let mut world = World::default();
        dualsense(&mut world, 1);
        dualsense(&mut world, 2);
        add_ports(
            &mut world,
            OURS_OUT,
            false,
            false,
            &["FL", "FR", "RL", "RR"],
        );
        add_ports(&mut world, OURS_OUT, true, true, &["FL", "FR", "RL", "RR"]);
        add_ports(&mut world, OURS_IN, false, false, &["FL", "FR"]);
        add_ports(&mut world, OURS_IN, true, false, &["FL", "FR"]);
        world
    }

    fn made() -> BTreeMap<String, u32> {
        let voice = Voice::new("couch", "pad", true);
        BTreeMap::from([(voice.output, OURS_OUT), (voice.input, OURS_IN)])
    }

    fn pads() -> BTreeMap<String, PathBuf> {
        BTreeMap::from([("one".into(), usb(1)), ("two".into(), usb(2))])
    }

    /// A pad with a feed has what it is to feel and to hear carried to it,
    /// from one sink alone; one without has its links, if it has a card.
    #[test]
    fn a_pad_with_a_feed_is_carried_one_sink_s_sound() {
        let (one, two) = (Feed::deaf(), Feed::deaf());
        let of = |setup: &str, haptics: &[&str], speakers: &[&str]| Voice {
            haptics: haptics.iter().map(ToString::to_string).collect(),
            ..Voice {
                output: Voice::new(setup, "pad", true).output,
                ..voice(speakers, &[])
            }
        };
        let wanted = Wanted {
            voices: vec![
                of("a", &["one", "wired"], &[]),
                of("b", &["one", "two"], &["two"]),
                of("c", &["wired"], &["wired", "one"]),
            ],
            feeds: BTreeMap::from([
                ("one".to_string(), one.clone()),
                ("two".to_string(), two.clone()),
            ]),
            ..Wanted::default()
        };
        let to = |feed, heard| To {
            feed,
            felt: true,
            heard,
        };
        assert_eq!(
            wanted.carried(),
            BTreeMap::from([
                ("ctrlassist_output.a.pad", vec![to(one, false)]),
                ("ctrlassist_output.b.pad", vec![to(two, true)]),
            ])
        );
        assert!(Wanted::default().carried().is_empty());
    }

    fn voice(speakers: &[&str], microphones: &[&str]) -> Voice {
        let owned = |pads: &[&str]| pads.iter().map(ToString::to_string).collect();
        Voice {
            speakers: owned(speakers),
            microphones: owned(microphones),
            ..Voice::new("couch", "pad", true)
        }
    }

    /// The links as the nodes they join and the channels, in order.
    fn said(world: &World, links: &BTreeSet<Link>) -> Vec<String> {
        links
            .iter()
            .map(|link| {
                let (from, to) = (&world.ports[&link.from.1], &world.ports[&link.to.1]);
                assert_eq!((from.node, to.node), (link.from.0, link.to.0));
                assert!(from.out && !to.out);
                format!(
                    "{}:{} > {}:{}",
                    from.node, from.channel, to.node, to.channel
                )
            })
            .collect()
    }

    /// A sink of no card named to feed the actuators, as a stream's
    /// session's is: what it is played, its front pair, goes into the rear
    /// pair of each virtual pad's sink, left to left and right to right;
    /// nothing where none is named, or the one named isn't there.
    #[test]
    fn a_sink_named_feeds_the_rear_pair_of_each_virtual_pad() {
        const SESSION: u32 = 50;
        let mut world = world();
        world.sinks.insert(SESSION, "moonshine".to_string());
        add_ports(&mut world, SESSION, false, false, &["FL", "FR"]);
        add_ports(&mut world, SESSION, true, true, &["FL", "FR"]);
        let voices = [voice(&[], &[])];
        let links = world.links(&voices, &made(), &pads(), Some("moonshine"));
        assert_eq!(said(&world, &links), ["50:FL > 10:RL", "50:FR > 10:RR"]);
        assert!(world.links(&voices, &made(), &pads(), None).is_empty());
        assert!(
            world
                .links(&voices, &made(), &pads(), Some("other"))
                .is_empty()
        );
        world.gone(SESSION);
        assert!(
            world
                .links(&voices, &made(), &pads(), Some("moonshine"))
                .is_empty()
        );
    }

    #[test]
    fn sound_goes_to_the_front_pair_of_each_pad_joined() {
        let world = world();
        let links = world.links(&[voice(&["one"], &[])], &made(), &pads(), None);
        assert_eq!(said(&world, &links), ["10:FL > 21:FL", "10:FR > 21:FR"]);
        let links = world.links(&[voice(&["one", "two"], &[])], &made(), &pads(), None);
        assert_eq!(
            said(&world, &links),
            [
                "10:FL > 21:FL",
                "10:FL > 31:FL",
                "10:FR > 21:FR",
                "10:FR > 31:FR"
            ]
        );
    }

    /// The two pairs go apart: sound by the audio nodes, and what is felt
    /// wherever a rumble would go.
    #[test]
    fn what_is_felt_goes_to_the_rear_pair_of_its_own_pads() {
        let mut world = world();
        let felt = |speakers: &[&str], haptics: &[&str]| Voice {
            haptics: haptics.iter().map(ToString::to_string).collect(),
            ..voice(speakers, &[])
        };
        let links = world.links(&[felt(&["one"], &["two"])], &made(), &pads(), None);
        assert_eq!(
            said(&world, &links),
            [
                "10:FL > 21:FL",
                "10:FR > 21:FR",
                "10:RL > 31:RL",
                "10:RR > 31:RR"
            ]
        );
        // A card with a speaker and no actuators, as a headset's.
        world
            .ports
            .retain(|_, port| port.node != 31 || !port.channel.starts_with('R'));
        assert!(
            world
                .links(&[felt(&[], &["two"])], &made(), &pads(), None)
                .is_empty()
        );
    }

    /// Never what the pad's own speaker is played, which its sink gives
    /// as an output too.
    #[test]
    fn a_microphone_is_heard_from_its_source() {
        let world = world();
        let links = world.links(&[voice(&[], &["two"])], &made(), &pads(), None);
        assert_eq!(said(&world, &links), ["32:FL > 11:FL", "32:FR > 11:FR"]);
    }

    /// Two pads of one model share every name, and are told apart by
    /// where they are plugged in.
    #[test]
    fn a_pad_s_card_is_the_one_on_its_usb_device() {
        let world = world();
        let swapped = BTreeMap::from([("one".into(), usb(2)), ("two".into(), usb(1))]);
        let links = world.links(&[voice(&["one"], &[])], &made(), &swapped, None);
        assert_eq!(said(&world, &links), ["10:FL > 31:FL", "10:FR > 31:FR"]);
    }

    #[test]
    fn nothing_is_linked_that_is_not_all_there() {
        let mut world = world();
        let voices = [voice(&["one", "three"], &["three"])];
        // A pad with no card is passed over.
        assert_eq!(world.links(&voices, &made(), &pads(), None).len(), 2);
        // Our nodes aren't there yet.
        assert!(
            world
                .links(&voices, &BTreeMap::new(), &pads(), None)
                .is_empty()
        );
        // Ours are, and have no ports until the session manager gives
        // them some.
        let ours = world.ports.clone();
        world.ports.retain(|_, port| port.node != OURS_OUT);
        assert!(world.links(&voices, &made(), &pads(), None).is_empty());
        world.ports = ours;
        // The pad is unplugged: its card goes first, then its nodes.
        world.gone(20);
        assert!(world.links(&voices, &made(), &pads(), None).is_empty());
    }

    #[test]
    fn one_channel_is_for_both_ears() {
        let mut world = world();
        world.ports.retain(|_, port| port.node != 22);
        add_ports(&mut world, 22, true, false, &["MONO"]);
        let links = world.links(&[voice(&[], &["one"])], &made(), &pads(), None);
        assert_eq!(said(&world, &links), ["22:MONO > 11:FL", "22:MONO > 11:FR"]);
    }

    #[test]
    fn numbered_channels_are_taken_in_order() {
        let mut world = world();
        for port in world.ports.values_mut().filter(|port| port.node == 21) {
            port.channel = match port.channel.as_str() {
                "FL" => "AUX0",
                "FR" => "AUX1",
                "RL" => "AUX2",
                _ => "AUX3",
            }
            .into();
        }
        let links = world.links(&[voice(&["one"], &[])], &made(), &pads(), None);
        assert_eq!(said(&world, &links), ["10:FL > 21:AUX0", "10:FR > 21:AUX1"]);
    }

    #[test]
    fn a_pad_has_a_card_once_one_is_on_its_usb_device() {
        let mut world = world();
        let usb = BTreeMap::from([("one".into(), usb(1)), ("three".into(), usb(3))]);
        // The last is on no USB device, as one on Bluetooth.
        let pads = ["one", "three", "two"].map(|pad| (pad.to_string(), PathBuf::new()));
        let pads = BTreeMap::from(pads);
        let have =
            |world: &World| -> Vec<bool> { world.with_cards(&pads, &usb).into_values().collect() };
        assert_eq!(have(&world), [true, false, false]);
        world.gone(20);
        assert_eq!(have(&world), [false, false, false]);
    }

    #[test]
    fn a_virtual_pad_alone_goes_by_its_setup_s_name() {
        assert_eq!(Voice::new("couch", "pad", true).title, "CtrlAssist couch");
        assert_eq!(
            Voice::new("couch", "player-one", false).title,
            "CtrlAssist couch: player-one"
        );
    }

    /// The pad's event node and its sound card are on two interfaces of
    /// one device, behind a hub that is a USB device too.
    #[test]
    fn a_pad_is_on_the_nearest_usb_device_above_it() {
        let sysfs = tempfile::tempdir().unwrap();
        let root = std::fs::canonicalize(sysfs.path()).unwrap();
        let pad = root.join("devices/usb1/1-1/1-1.2");
        let event = pad.join("1-1.2:1.3/0003:054C:0CE6.0001/input/input5/event8");
        let card = pad.join("1-1.2:1.0/sound/card2");
        let virtual_pad = root.join("devices/virtual/misc/uhid/input/input6/event9");
        for dir in [&event, &card, &virtual_pad] {
            std::fs::create_dir_all(dir).unwrap();
        }
        for usb in [root.join("devices/usb1/1-1"), pad.clone()] {
            std::fs::write(usb.join("devnum"), "5\n").unwrap();
        }
        let input = root.join("class/input");
        std::fs::create_dir_all(&input).unwrap();
        std::os::unix::fs::symlink(&event, input.join("event8")).unwrap();
        std::os::unix::fs::symlink(&virtual_pad, input.join("event9")).unwrap();

        assert_eq!(usb_device(&card), Some(pad.clone()));
        assert_eq!(card_number(&card), Some(2));
        assert_eq!(card_number(&pad), None);
        let pads = ["event8", "event9", "event10"]
            .map(|node| (node.to_string(), Path::new("/dev/input").join(node)));
        assert_eq!(
            usb_devices(&BTreeMap::from(pads), &input),
            BTreeMap::from([("event8".to_string(), pad)])
        );
    }
}
