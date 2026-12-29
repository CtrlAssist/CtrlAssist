//! One connection to PipeWire, from its start to its end: each virtual
//! pad's sink and source made there, the links between those and the
//! pads' sound cards kept as [`route`](super::route) has them, and all of
//! it gone as the connection closes, which is PipeWire's own doing.
//!
//! One thread runs all of this. The client calls back with what PipeWire
//! says, under PipeWire's own event loop, and those callbacks only queue
//! it: asking the client for anything there would find it holding its own
//! locks. A panic in them comes out of the call that runs the loop, by a
//! fix the project's fork of the client carries, for the caller to catch.

use std::collections::{BTreeMap, BTreeSet};
use std::io;
use std::os::fd::{AsRawFd, OwnedFd};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::Duration;

use pipewire_native::context::Context;
use pipewire_native::core::{Core, CoreEvents};
use pipewire_native::main_loop::{MainLoop, Source};
use pipewire_native::properties::Properties;
use pipewire_native::proxy::device::{Device, DeviceEvents};
use pipewire_native::proxy::registry::{Registry, RegistryEvents};
use pipewire_native::proxy::{HasProxy, ProxyEvents};
use pipewire_native::{keys, types};
use pipewire_native_spa::flags::Io;
use tracing::{debug, info, warn};

use super::carry::Carry;
use super::route::{self, CardNode, Link, Port, Wanted, World};
use super::{Inbox, Machine, Said};

/// Why a session ended.
#[derive(Debug)]
pub(super) enum Ended {
    /// Nothing wants audio any more, or the daemon is stopping.
    Told,
    /// PipeWire couldn't be reached, or went before it had answered.
    Unreached(String),
    /// PipeWire went away.
    Lost(String),
}

/// What PipeWire said.
enum Event {
    Device {
        id: u32,
        version: u32,
    },
    Node {
        id: u32,
        node: CardNode,
    },
    /// A sink of no sound card, by its name.
    Sink {
        id: u32,
        name: String,
    },
    Port {
        id: u32,
        port: Port,
    },
    Gone(u32),
    /// Where in sysfs the sound card of a device is.
    Card {
        device: u32,
        place: String,
    },
    /// A node of ours is there, under this id.
    Made {
        name: String,
        id: u32,
    },
    /// Something of ours was refused.
    Refused {
        what: String,
        why: String,
    },
    /// Everything asked before a sync has been answered.
    Synced,
    Lost(String),
}

/// What PipeWire said and the session hasn't taken in yet.
#[derive(Clone, Default)]
struct Queue(Arc<Mutex<Vec<Event>>>);

impl Queue {
    fn push(&self, event: Event) {
        self.0
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .push(event);
    }

    fn take(&self) -> Vec<Event> {
        std::mem::take(&mut *self.0.lock().unwrap_or_else(PoisonError::into_inner))
    }
}

/// Something made in PipeWire that is ours to take away.
struct Held {
    proxy: Box<dyn HasProxy>,
    /// Whether it has gone from there already, by its port going or by
    /// another program's hand. What another program took away isn't made
    /// again while it is wanted still: that would be a fight.
    gone: Arc<AtomicBool>,
}

impl Held {
    fn new(proxy: Box<dyn HasProxy>, what: &str, queue: &Queue) -> Self {
        let gone = Arc::new(AtomicBool::new(false));
        let (removed, refused) = (Arc::clone(&gone), queue.clone());
        let what = what.to_string();
        proxy.proxy().add_listener(ProxyEvents {
            removed: Some(Box::new(move || removed.store(true, Ordering::Relaxed))),
            error: Some(Box::new(move |_, _, why| {
                refused.push(Event::Refused {
                    what: what.clone(),
                    why: why.to_string(),
                });
            })),
            ..ProxyEvents::default()
        });
        Self { proxy, gone }
    }

    /// Takes it away, if it is there still. What has gone left its id in
    /// the client to whatever is made next, so it isn't asked for.
    fn end(self, core: &Core) -> io::Result<()> {
        if self.gone.load(Ordering::Relaxed) {
            return Ok(());
        }
        core.destroy(&*self.proxy)
    }
}

/// A node of ours.
struct Made {
    held: Held,
    /// PipeWire's id for it, once it is there.
    id: Option<u32>,
}

/// A connection, and what is made over it.
pub(super) struct Session {
    main_loop: MainLoop,
    _context: Context,
    core: Core,
    registry: Registry,
    _wake: Source,
    queue: Queue,
    /// The sound devices asked about, kept to hear their answers.
    devices: BTreeMap<u32, Box<dyn HasProxy>>,
    world: World,
    sysfs: PathBuf,
    /// The USB device of each pad wanted that is on one.
    usb: BTreeMap<String, PathBuf>,
    /// ALSA's number of each pad's sound card that hasn't been looked at
    /// for its own volume since it came.
    unheard: BTreeMap<u32, u32>,
    made: BTreeMap<String, Made>,
    links: BTreeMap<Link, Held>,
    /// The sound carried to pads with no card, by the name of the sink it
    /// is played to.
    carries: BTreeMap<String, Carry>,
    /// Where PipeWire's PulseAudio server listens, which that sound is had
    /// from, and whether it couldn't be had for what is wanted now.
    sound_server: PathBuf,
    soundless: bool,
    /// What wakes the loop.
    knock: OwnedFd,
    /// How many syncs have been answered. The first says that everything
    /// PipeWire has was told, and the sound devices asked about; the
    /// second, that those have answered.
    synced: u8,
    #[cfg(test)]
    rigged: super::tests::Rigged,
}

fn properties(pairs: &[(&str, &str)]) -> Properties {
    let mut properties = Properties::new();
    for (key, value) in pairs {
        properties.set(key, (*value).to_string());
    }
    properties
}

impl Session {
    /// Connects to the machine's server. A connection made to a socket
    /// that systemd holds open succeeds while the server is down, and
    /// what is asked on it waits there.
    pub(super) fn open(machine: &Machine, inbox: &Inbox) -> io::Result<Self> {
        let main_loop = MainLoop::new(&Properties::new())
            .ok_or_else(|| io::Error::other("PipeWire's event loop can't be made"))?;
        let socket = machine.server.to_string_lossy();
        // "null" skips PipeWire's client.conf, which the client parses
        // through a program that may not be there, and never reads.
        let context = Context::new(
            &main_loop,
            properties(&[
                (keys::CONFIG_NAME, "null"),
                (keys::REMOTE_NAME, &socket),
                (keys::APP_NAME, "CtrlAssist"),
                // Without it the client puts the program's name over ours.
                (keys::APP_PROCESS_BINARY, "ctrlassist"),
            ]),
        )?;
        let core = context.connect(None)?;
        let queue = Queue::default();
        let (lost, synced) = (queue.clone(), queue.clone());
        core.proxy().add_listener(ProxyEvents {
            error: Some(Box::new(move |_, result, why| {
                lost.push(if from_server(result) {
                    Event::Refused {
                        what: "a request".to_string(),
                        why: why.to_string(),
                    }
                } else {
                    Event::Lost(why.to_string())
                });
            })),
            ..ProxyEvents::default()
        });
        core.add_listener(CoreEvents::new(
            None,
            Some(Box::new(move |_, _| synced.push(Event::Synced))),
            None,
        ));
        let registry = core.registry()?;
        let (told, gone) = (queue.clone(), queue.clone());
        #[cfg(test)]
        let rigged = machine.rigged.clone();
        registry.add_listener(RegistryEvents {
            global: Some(Box::new(move |id, _, kind, version, properties| {
                #[cfg(test)]
                rigged.panic_if_told_to();
                if let Some(event) = heard(id, kind, version, properties) {
                    told.push(event);
                }
            })),
            global_remove: Some(Box::new(move |id| gone.push(Event::Gone(id)))),
        });
        core.sync()?;
        // Reading it empties it; that the loop has woken is the point.
        let wake = inbox.wake()?;
        let knock = inbox.wake()?;
        let wake = main_loop
            .add_io(
                wake.as_raw_fd(),
                Io::IN,
                false,
                Box::new(move |_, _| {
                    let _ = rustix::io::read(&wake, &mut [0u8; 8]);
                }),
            )
            .ok_or_else(|| io::Error::other("PipeWire's event loop takes no source"))?;
        Ok(Self {
            main_loop,
            _context: context,
            core,
            registry,
            _wake: wake,
            queue,
            devices: BTreeMap::new(),
            #[cfg(not(test))]
            world: World::default(),
            #[cfg(test)]
            world: machine.rigged.world(),
            sysfs: machine.sysfs.clone(),
            usb: BTreeMap::new(),
            unheard: BTreeMap::new(),
            made: BTreeMap::new(),
            links: BTreeMap::new(),
            carries: BTreeMap::new(),
            sound_server: machine.sound_server.clone(),
            soundless: false,
            knock,
            synced: 0,
            #[cfg(test)]
            rigged: machine.rigged.clone(),
        })
    }

    /// Keeps PipeWire as `inbox` has it wanted until the session ends,
    /// saying to `say` what came of it.
    pub(super) fn run(&mut self, inbox: &Inbox, say: &mut dyn FnMut(Said)) -> Ended {
        self.main_loop.enter();
        let ended = self.serve(inbox, say);
        self.main_loop.leave();
        match ended {
            Ok(ended) => ended,
            Err(error) if self.synced == 0 => Ended::Unreached(error.to_string()),
            Err(error) => Ended::Lost(error.to_string()),
        }
    }

    fn serve(&mut self, inbox: &Inbox, say: &mut dyn FnMut(Said)) -> io::Result<Ended> {
        let mut wanted = Wanted::default();
        loop {
            if let Some(now) = inbox.take() {
                match now {
                    Some(now) if !now.voices.is_empty() => wanted = now,
                    _ => return Ok(Ended::Told),
                }
                self.usb = route::usb_devices(&wanted.pads, &self.sysfs.join("class/input"));
                self.soundless = false;
                self.keep(&wanted)?;
                self.tell(&wanted, say);
            }
            if self.carries.values().any(|carry| carry.ended().is_some()) {
                self.carry(&wanted);
                self.tell(&wanted, say);
            }
            // One at a time: an id may go and come again as another
            // thing's within one queue.
            for event in self.queue.take() {
                if let Event::Lost(why) = event {
                    return Err(io::Error::other(why));
                }
                self.take_in(event, &wanted)?;
                self.keep(&wanted)?;
                self.tell(&wanted, say);
            }
            if let Err(error) = self.main_loop.iterate(Some(Duration::MAX))
                && error.kind() != io::ErrorKind::Interrupted
            {
                return Err(error);
            }
        }
    }

    /// Says how it is, once PipeWire has told all it has.
    fn tell(&self, wanted: &Wanted, say: &mut dyn FnMut(Said)) {
        if self.synced >= 2 {
            let mut cards = self.world.with_cards(&wanted.pads, &self.usb);
            if !self.soundless {
                for (pad, has) in &mut cards {
                    *has |= wanted.feeds.contains_key(pad);
                }
            }
            say(Said::On { cards });
        }
    }

    fn take_in(&mut self, event: Event, wanted: &Wanted) -> io::Result<()> {
        match event {
            Event::Device { id, version } => {
                let device = self.registry.bind(id, types::interface::DEVICE, version)?;
                if let Some(device) = device.downcast::<Device>() {
                    let queue = self.queue.clone();
                    device.add_listener(DeviceEvents {
                        // Told again as the card's profile or volume
                        // changes, without the properties: what isn't
                        // told hasn't changed.
                        info: Some(Box::new(move |info| {
                            if let Some(place) = info.props.get("device.sysfs.path") {
                                queue.push(Event::Card {
                                    device: id,
                                    place: place.to_string(),
                                });
                            }
                        })),
                        ..DeviceEvents::default()
                    });
                }
                self.devices.insert(id, device);
            }
            Event::Node { id, node } => {
                self.world.nodes.insert(id, node);
            }
            Event::Sink { id, name } => {
                self.world.sinks.insert(id, name);
            }
            Event::Port { id, port } => {
                self.world.ports.insert(id, port);
            }
            Event::Gone(id) => {
                self.devices.remove(&id);
                self.unheard.remove(&id);
                self.world.gone(id);
            }
            Event::Card { device, place } => {
                // As the kernel has it, from its root: "/devices/…".
                let place = self.sysfs.join(place.trim_start_matches('/'));
                if self.devices.contains_key(&device)
                    && let Some(usb) = route::usb_device(&place)
                {
                    // Said again of a card that is known, it is no new one.
                    if self.world.cards.insert(device, usb).is_none()
                        && let Some(card) = route::card_number(&place)
                    {
                        self.unheard.insert(device, card);
                    }
                    self.usb = route::usb_devices(&wanted.pads, &self.sysfs.join("class/input"));
                }
            }
            Event::Made { name, id } => {
                if let Some(made) = self.made.get_mut(&name) {
                    made.id = Some(id);
                }
            }
            Event::Refused { what, why } => {
                // Nothing to warn of: what was to go had gone.
                if why.starts_with("unknown resource") {
                    debug!(what, why, "PipeWire had already taken something away");
                } else {
                    warn!(
                        what,
                        why, "PipeWire refused something of a virtual pad's audio"
                    );
                }
            }
            Event::Synced => {
                if self.synced == 0 {
                    self.core.sync()?;
                }
                self.synced = self.synced.saturating_add(1);
            }
            // Taken before this.
            Event::Lost(_) => {}
        }
        Ok(())
    }

    /// Makes what is wanted and isn't there, and takes away what is
    /// there and isn't wanted.
    fn keep(&mut self, wanted: &Wanted) -> io::Result<()> {
        let nodes: BTreeMap<&str, (&str, bool)> = wanted
            .voices
            .iter()
            .flat_map(|voice| {
                [
                    (voice.output.as_str(), (voice.title.as_str(), true)),
                    (voice.input.as_str(), (voice.title.as_str(), false)),
                ]
            })
            .collect();
        let unwanted: Vec<String> = self
            .made
            .keys()
            .filter(|name| !nodes.contains_key(name.as_str()))
            .cloned()
            .collect();
        for name in unwanted {
            if let Some(made) = self.made.remove(&name) {
                debug!(name, "taking a virtual pad's audio away");
                made.held.end(&self.core)?;
            }
        }
        for (name, (title, sink)) in nodes {
            if !self.made.contains_key(name) {
                debug!(name, title, "making a virtual pad's audio");
                let made = self.make(name, title, sink)?;
                self.made.insert(name.to_string(), made);
            }
        }

        let made: BTreeMap<String, u32> = self
            .made
            .iter()
            .filter(|(_, made)| !made.held.gone.load(Ordering::Relaxed))
            .filter_map(|(name, made)| Some((name.clone(), made.id?)))
            .collect();
        self.turn_up(wanted);
        let links =
            (self.world).links(&wanted.voices, &made, &self.usb, wanted.fed_from.as_deref());
        let unwanted: BTreeSet<Link> = self
            .links
            .keys()
            .filter(|link| !links.contains(link))
            .copied()
            .collect();
        for link in unwanted {
            if let Some(held) = self.links.remove(&link) {
                #[cfg(test)]
                if self.rigged.late.load(Ordering::Relaxed) {
                    self.core.destroy(&*held.proxy)?;
                }
                held.end(&self.core)?;
            }
        }
        for link in links {
            if !self.links.contains_key(&link) {
                let held = self.link(link)?;
                self.links.insert(link, held);
            }
        }
        self.carry(wanted);
        Ok(())
    }

    /// Has the sound of each sink that is there carried to the pads that
    /// are to feel it and have no card, and no other's.
    ///
    /// One that ends by itself after it had begun, as where the server it
    /// came from was started again, is begun again at once; one that never
    /// began isn't until something else is wanted.
    fn carry(&mut self, wanted: &Wanted) {
        let carried = wanted.carried();
        let there = |made: &Made| made.id.is_some() && !made.held.gone.load(Ordering::Relaxed);
        self.carries.retain(|sink, carry| {
            let ended = carry.ended();
            self.soundless |= ended == Some(false);
            ended.is_none()
                && carried.contains_key(sink.as_str())
                && self.made.get(sink).is_some_and(there)
        });
        for (sink, felt) in carried {
            if !self.carries.contains_key(sink) {
                if self.soundless || !self.made.get(sink).is_some_and(there) {
                    continue;
                }
                let started = (self.knock.try_clone())
                    .and_then(|knock| Carry::start(&self.sound_server, sink, knock));
                match started {
                    Ok(carry) => {
                        debug!(sink, "carrying a virtual pad's sound to a pad with no card");
                        self.carries.insert(sink.to_string(), carry);
                    }
                    Err(error) => {
                        warn!(
                            server = %self.sound_server.display(),
                            %error,
                            "PipeWire's PulseAudio server can't be reached; a DualSense on Bluetooth has no sound"
                        );
                        self.soundless = true;
                        continue;
                    }
                }
            }
            if let Some(carry) = self.carries.get(sink) {
                carry.to(felt);
            }
        }
    }

    /// Turns up the sound card of each pad that is to be heard now and
    /// whose own volume is at nothing, as a DualSense's is whenever it is
    /// plugged in. Once for each time a card comes: who turns it down
    /// after has it down.
    fn turn_up(&mut self, wanted: &Wanted) {
        if self.unheard.is_empty() {
            return;
        }
        let heard = wanted.voices.iter().flat_map(|voice| &voice.speakers);
        let usb: Vec<&PathBuf> = heard.filter_map(|pad| self.usb.get(pad)).collect();
        let cards = &self.world.cards;
        let due = |device: &u32, _: &mut u32| cards.get(device).is_some_and(|at| usb.contains(&at));
        for (_, card) in self.unheard.extract_if(.., due) {
            match ctrlassist_device::turn_up(card) {
                Ok(true) => info!(card, "a pad's sound card was turned up from nothing"),
                Ok(false) => debug!(card, "a pad's sound card has a volume of its own already"),
                Err(error) => {
                    warn!(card, %error, "a pad's sound card can't be turned up; headphones in it may be silent");
                }
            }
        }
    }

    /// Makes a virtual pad's sink, or its source. PipeWire's null sink is
    /// both: what is played into one side comes out of the other.
    fn make(&self, name: &str, title: &str, sink: bool) -> io::Result<Made> {
        let (class, position) = if sink {
            // As a DualSense's own: the front pair is heard, and the
            // rear pair drives the actuators.
            ("Audio/Sink", "[FL,FR,RL,RR]")
        } else {
            ("Audio/Source/Virtual", "[FL,FR]")
        };
        let proxy = self.core.create_object(
            "adapter",
            types::interface::NODE,
            3,
            &properties(&[
                ("factory.name", "support.null-audio-sink"),
                ("node.name", name),
                ("node.description", title),
                ("media.class", class),
                ("audio.position", position),
                // The volume the user gives it is heard by the pads.
                ("monitor.channel-volumes", "true"),
            ]),
        )?;
        let (queue, name) = (self.queue.clone(), name.to_string());
        let held = Held::new(proxy, &name, &queue);
        held.proxy.proxy().add_listener(ProxyEvents {
            bound_props: Some(Box::new(move |id, _| {
                queue.push(Event::Made {
                    name: name.clone(),
                    id,
                });
            })),
            ..ProxyEvents::default()
        });
        Ok(Made { held, id: None })
    }

    fn link(&self, link: Link) -> io::Result<Held> {
        let Link { from, to } = link;
        let proxy = self.core.create_object(
            "link-factory",
            types::interface::LINK,
            3,
            &properties(&[
                ("link.output.node", &from.0.to_string()),
                ("link.output.port", &from.1.to_string()),
                ("link.input.node", &to.0.to_string()),
                ("link.input.port", &to.1.to_string()),
            ]),
        )?;
        Ok(Held::new(proxy, "a link", &self.queue))
    }

    /// Closes the connection, with which everything made over it goes.
    pub(super) fn close(self) {
        self.core.disconnect();
    }
}

/// Whether an error said of the core is the server's answer to a request,
/// and not the connection's end, which the client says the same way. The
/// server's is a negative error number, carried here unsigned; the
/// client's own is a positive one. A request refused costs that request
/// alone, as one for a link to be taken away that a pad unplugged had just
/// taken with it; a server that gives a client up closes the connection,
/// which is then heard of as that.
fn from_server(result: u32) -> bool {
    result.cast_signed() < 0
}

/// What the announcement of an object says that the session wants to
/// know, if anything.
fn heard(id: u32, kind: &str, version: u32, properties: &Properties) -> Option<Event> {
    let class = properties.get("media.class");
    if kind == types::interface::DEVICE {
        // Where its card is, is told only to who asks about it.
        (class == Some("Audio/Device")).then_some(Event::Device { id, version })
    } else if kind == types::interface::NODE {
        let Some(device) = properties.get("device.id") else {
            // A sink of no card is known by its name: as a stream's
            // session's own is.
            let name = properties
                .get("node.name")
                .filter(|_| class == Some("Audio/Sink"))?;
            return Some(Event::Sink {
                id,
                name: name.to_string(),
            });
        };
        Some(Event::Node {
            id,
            node: CardNode {
                device: device.parse().ok()?,
                class: class?.to_string(),
            },
        })
    } else if kind == types::interface::PORT {
        Some(Event::Port {
            id,
            port: Port {
                node: properties.get("node.id")?.parse().ok()?,
                out: properties.get("port.direction")? == "out",
                channel: properties.get("audio.channel")?.to_string(),
                monitor: properties.get("port.monitor") == Some("true"),
            },
        })
    } else {
        None
    }
}
