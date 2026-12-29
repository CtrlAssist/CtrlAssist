//! Watching pads connect and disconnect, for the control side.
//!
//! udev's monitor can't move between threads, so it gets one of its own,
//! which sleeps until udev or the daemon has something for it, and reads
//! nothing but udev: a pad is said to have arrived as soon as it is seen.
//! Whether it can rumble is learned after, by opening its event node,
//! which can wait up to 30 seconds on whatever program makes the pad; so
//! a thread of its own opens the pads, one after another, and what it
//! learns follows the arrival. Nothing waits for that thread: it ends
//! once the watch has, after the opening under way, if any. The pads
//! there as the watch starts are opened as it starts, by its caller,
//! the monitor's thread reading udev meanwhile, so that the daemon's
//! first state says what they can do.

use std::io;
use std::os::fd::OwnedFd;
use std::path::{Path, PathBuf};
use std::sync::mpsc::{Sender, channel, sync_channel};
use std::thread::JoinHandle;

use ctrlassist_device::{Anchor, BatteryState, Change, Found, Monitor, Pad};
use ctrlassist_protocol::payload;
use rustix::event::{EventfdFlags, PollFd, PollFlags, eventfd, poll};
use tokio::sync::mpsc::UnboundedSender;
use tracing::warn;

/// A battery as the device crate read it, as the wire says one; nothing
/// for a state this version doesn't know.
pub(crate) fn on_the_wire(battery: ctrlassist_device::Battery) -> Option<payload::Battery> {
    let state = match battery.state {
        BatteryState::Discharging => payload::BatteryState::Discharging,
        BatteryState::Charging => payload::BatteryState::Charging,
        BatteryState::Full => payload::BatteryState::Full,
        BatteryState::NotCharging => payload::BatteryState::NotCharging,
        _ => return None,
    };
    Some(payload::Battery {
        percent: battery.percent,
        state,
    })
}

/// A battery as the wire says one, as the device crate has one; nothing
/// for a state this version doesn't know.
pub(crate) fn off_the_wire(battery: payload::Battery) -> Option<ctrlassist_device::Battery> {
    let state = match battery.state {
        payload::BatteryState::Discharging => BatteryState::Discharging,
        payload::BatteryState::Charging => BatteryState::Charging,
        payload::BatteryState::Full => BatteryState::Full,
        payload::BatteryState::NotCharging => BatteryState::NotCharging,
        _ => return None,
    };
    Some(ctrlassist_device::Battery {
        percent: battery.percent,
        state,
    })
}

/// The battery a virtual pad says for pads with `batteries`: the lowest
/// of them, the pad nearest empty being the one that will drop out
/// first; charging only when every one is charging or full, and full
/// only when all are. Nothing for none, a pad with no battery not
/// counting.
pub(crate) fn lowest(
    batteries: impl IntoIterator<Item = payload::Battery>,
) -> Option<payload::Battery> {
    use payload::BatteryState::{Charging, Discharging, Full, NotCharging};
    let batteries: Vec<payload::Battery> = batteries.into_iter().collect();
    let percent = batteries.iter().map(|battery| battery.percent).min()?;
    let all = |wanted: &[payload::BatteryState]| {
        batteries
            .iter()
            .all(|battery| wanted.contains(&battery.state))
    };
    let state = if all(&[Full]) {
        Full
    } else if all(&[Charging, Full]) {
        Charging
    } else if all(&[Charging, Full, NotCharging]) {
        NotCharging
    } else {
        Discharging
    };
    Some(payload::Battery { percent, state })
}

/// What the kernel says now of the battery of the pad `found`.
fn battery_seen(found: &Found) -> Seen {
    Seen::Battery {
        under: found.syspath.clone(),
        battery: ctrlassist_device::battery_of(&found.syspath).and_then(on_the_wire),
    }
}

/// What the watch saw.
#[derive(Debug)]
pub(crate) enum Seen {
    /// An audio thread says how the audio is: the user's own, or a
    /// stream's session's, by the socket of its PipeWire.
    Audio(Option<PathBuf>, crate::audio::Said),
    /// A pad connected, or changed.
    Arrived(Found),
    /// A Steam Controller pad's raw node came, or udev handled it again,
    /// as once a rule that gives it to the seat is installed: the pad is
    /// there, and a refusal to take it for its raw node is to be tried
    /// again.
    RawNodeChanged(Found),
    /// The pad on the event node at this place in sysfs has gone. Its
    /// place, not its node's name, which a node made since may have.
    Left(PathBuf),
    /// The device at this place in sysfs, which pads can be anchored to,
    /// has gone.
    Unplugged(PathBuf),
    /// The hiding service has asked a re-bind of the device at `anchor`,
    /// and of the event nodes under it only those at `present` are still
    /// there: see [`Change::Rebinding`](ctrlassist_device::Change).
    Rebinding {
        anchor: PathBuf,
        present: Vec<PathBuf>,
    },
    /// What the kernel says of the battery of every pad whose event node
    /// is at or under `under` in sysfs: read as a pad arrived, or as udev
    /// said the battery of the device there changed.
    Battery {
        under: PathBuf,
        battery: Option<payload::Battery>,
    },
    /// Whether the pad on the event node `node`, at `syspath` in sysfs,
    /// can rumble, learned by opening it once it arrived.
    Rumble {
        node: PathBuf,
        syspath: PathBuf,
        rumble: bool,
    },
    /// udev's events overran the watch, and some were lost: every pad
    /// connected now, and every device a pad can be anchored to, looked
    /// at once what was queued before the loss had been seen.
    Overran {
        connected: Vec<Found>,
        anchors: Vec<Anchor>,
    },
    /// The hiding service's socket was made, or made to take
    /// connections, as the [socket's watch](crate::hider_socket) heard.
    HiderSocket,
    /// A seat changed, as the [seats' watch](crate::seat) heard: which
    /// pads the user may open may have changed with it.
    SeatChanged,
    /// The raw node of the pad on the event node at this place in sysfs
    /// is about to be opened, which has the pad's driver take that node
    /// away: see [`Holds`].
    Holding(PathBuf),
    /// That raw node wasn't opened after all, or was let go with no
    /// effect.
    NotHolding(PathBuf),
    /// The pad, read through its raw node, has gone, as the input thread
    /// says: see [`Book::lost`](crate::book::Book::lost).
    Lost(String),
}

/// What says, on the hotplug watch's own queue, that a pad's raw node is
/// about to be opened, as a Steam Controller's is to be read. Said before
/// the opening, it is heard before every udev event the opening causes,
/// which the watch queues only after the kernel has acted on it: so the
/// book knows the pad's event node is going for the daemon's own hold
/// before it hears it go.
#[derive(Clone, Debug)]
pub(crate) struct Holds(UnboundedSender<Seen>);

impl Holds {
    /// Says so on `seen`, the queue the hotplug watch sends to.
    pub(crate) const fn new(seen: UnboundedSender<Seen>) -> Self {
        Self(seen)
    }

    /// The raw node of the pad on the event node at `syspath` is about to
    /// be opened. Not heard once the daemon has stopped, when nothing is
    /// left to know it.
    pub(crate) fn holding(&self, syspath: &Path) {
        let _ = self.0.send(Seen::Holding(syspath.to_path_buf()));
    }

    /// It wasn't opened after all, or was let go with no effect.
    pub(crate) fn not_holding(&self, syspath: &Path) {
        let _ = self.0.send(Seen::NotHolding(syspath.to_path_buf()));
    }

    /// The pad `id`, held by its raw node, has gone, as the input thread
    /// says. Said on this queue, so that the book hears it after the
    /// hold's mark and all udev said before: the input thread's reports
    /// come on a queue of their own, which can overtake this one when
    /// udev says much.
    pub(crate) fn lost(&self, id: &str) {
        let _ = self.0.send(Seen::Lost(id.to_string()));
    }
}

/// Whether the pad on `node`, at `syspath`, can rumble; `None` when it
/// can't be opened to ask, or `node` is another pad's by now.
fn can_rumble(node: &Path, syspath: &Path) -> Option<bool> {
    let reading = std::fs::OpenOptions::new().read(true).clone();
    let file = ctrlassist_device::open_node(node, syspath, &reading).ok()?;
    Some(Pad::from_fd(OwnedFd::from(file)).ok()?.can_rumble())
}

/// Starts the thread that opens each pad sent to it, to learn whether it
/// can rumble, and says so to `seen`. It ends once every sender has gone
/// and what was sent is done.
fn opener(seen: UnboundedSender<Seen>) -> io::Result<Sender<(PathBuf, PathBuf)>> {
    let (open, opening) = channel::<(PathBuf, PathBuf)>();
    std::thread::Builder::new()
        .name("rumble".into())
        .spawn(move || {
            for (node, syspath) in opening {
                let Some(rumble) = can_rumble(&node, &syspath) else {
                    continue;
                };
                let learned = Seen::Rumble {
                    node,
                    syspath,
                    rumble,
                };
                if seen.send(learned).is_err() {
                    return;
                }
            }
        })?;
    Ok(open)
}

/// What the opener is sent of a pad: its node, and its node's place.
fn to_open(found: &Found) -> (PathBuf, PathBuf) {
    (found.node.clone(), found.syspath.clone())
}

/// The pads connected now and the devices they can be anchored to, after
/// an overrun; `None`, with why logged, if udev can't be asked.
fn looked_again() -> Option<(Vec<Found>, Vec<Anchor>)> {
    let looked = ctrlassist_device::connected()
        .and_then(|connected| Ok((connected, ctrlassist_device::anchors()?)));
    match looked {
        Ok(looked) => Some(looked),
        Err(error) => {
            warn!(
                %error,
                "udev's events overran the hotplug watch, and what is connected couldn't be looked at again; the pads may be published wrong until udev next sends something, when it is looked at again"
            );
            None
        }
    }
}

/// The running watch.
#[must_use = "dropping the watch stops it, and pads connecting are no longer noticed"]
#[derive(Debug)]
pub(crate) struct Watch {
    wake: OwnedFd,
    thread: Option<JoinHandle<()>>,
}

impl Watch {
    /// Starts watching, and returns the pads connected now, each with
    /// its anchor, and then whether each can rumble. Every change after
    /// those goes to `seen`, whether each pad that arrives can rumble
    /// among them.
    pub(crate) fn start(seen: UnboundedSender<Seen>) -> io::Result<(Self, Vec<Seen>)> {
        let wake = eventfd(0, EventfdFlags::CLOEXEC | EventfdFlags::NONBLOCK)?;
        let stop = wake.try_clone()?;
        let open = opener(seen.clone())?;
        // Each pad once it is said to have arrived, so that what is
        // learned of it comes after.
        let learn = move |pads: Vec<(PathBuf, PathBuf)>| {
            for pad in pads {
                let _ = open.send(pad);
            }
        };
        let (started, start) = sync_channel(1);
        let thread = std::thread::Builder::new()
            .name("hotplug".into())
            .spawn(move || {
                // The monitor first, so nothing is missed between the
                // list and the first change.
                let begun = Monitor::new()
                    .and_then(|monitor| Ok((monitor, ctrlassist_device::connected()?)));
                let mut monitor = match begun {
                    Ok((monitor, now)) => {
                        let _ = started.send(Ok(now));
                        monitor
                    }
                    Err(error) => {
                        let _ = started.send(Err(error));
                        return;
                    }
                };
                // Whether an overrun is still to be looked at: one that
                // couldn't be is looked at once udev sends something else,
                // with what that says applied before it, as it came after
                // the loss.
                let mut overran = false;
                loop {
                    let mut fds = [
                        PollFd::new(&monitor, PollFlags::IN),
                        PollFd::new(&stop, PollFlags::IN),
                    ];
                    if poll(&mut fds, None).is_err() {
                        continue;
                    }
                    if !fds[1].revents().is_empty() {
                        return;
                    }
                    monitor.read(|change| match change {
                        Change::Arrived(found) => {
                            let opened = vec![to_open(&found)];
                            let battery = battery_seen(&found);
                            let _ = seen.send(Seen::Arrived(found));
                            let _ = seen.send(battery);
                            learn(opened);
                        }
                        Change::Battery { device, battery } => {
                            let _ = seen.send(Seen::Battery {
                                under: device,
                                battery: battery.and_then(on_the_wire),
                            });
                        }
                        Change::RawNodeChanged(found) => {
                            let opened = vec![to_open(&found)];
                            let _ = seen.send(Seen::RawNodeChanged(found));
                            learn(opened);
                        }
                        Change::Left { syspath, .. } => {
                            let _ = seen.send(Seen::Left(syspath));
                        }
                        Change::Unplugged(device) => {
                            let _ = seen.send(Seen::Unplugged(device));
                        }
                        Change::Rebinding { anchor, present } => {
                            let _ = seen.send(Seen::Rebinding { anchor, present });
                        }
                        // Said once the monitor has been read to its end.
                        Change::Overran => overran = true,
                        // A change this version doesn't know says nothing
                        // it can act on.
                        _ => {}
                    });
                    if overran && let Some((connected, anchors)) = looked_again() {
                        overran = false;
                        let opened = connected.iter().map(to_open).collect();
                        let batteries: Vec<Seen> = connected.iter().map(battery_seen).collect();
                        let _ = seen.send(Seen::Overran { connected, anchors });
                        for battery in batteries {
                            let _ = seen.send(battery);
                        }
                        learn(opened);
                    }
                }
            })?;
        let now: Vec<Found> = start
            .recv()
            .map_err(|_| io::Error::other("the hotplug thread ended before it began"))??;
        let learned: Vec<Seen> = now
            .iter()
            .filter_map(|found| {
                let (node, syspath) = to_open(found);
                let rumble = can_rumble(&node, &syspath)?;
                Some(Seen::Rumble {
                    node,
                    syspath,
                    rumble,
                })
            })
            .collect();
        let batteries: Vec<Seen> = now.iter().map(battery_seen).collect();
        let now = now
            .into_iter()
            .map(Seen::Arrived)
            .chain(learned)
            .chain(batteries)
            .collect();
        Ok((
            Self {
                wake,
                thread: Some(thread),
            },
            now,
        ))
    }
}

impl Drop for Watch {
    fn drop(&mut self) {
        let _ = rustix::io::write(&self.wake, &1u64.to_ne_bytes());
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}

#[cfg(test)]
mod tests {
    use payload::BatteryState::{Charging, Discharging, Full, NotCharging};

    use super::*;

    fn battery(percent: u8, state: payload::BatteryState) -> payload::Battery {
        payload::Battery { percent, state }
    }

    /// A virtual pad says the lowest of its pads' levels; charging only
    /// when every one is charging or full, and full only when all are.
    #[test]
    fn a_virtual_pad_says_the_lowest_of_its_pads_batteries() {
        assert_eq!(lowest([]), None);
        assert_eq!(
            lowest([battery(80, Charging), battery(30, Discharging)]),
            Some(battery(30, Discharging))
        );
        assert_eq!(
            lowest([battery(20, Charging), battery(90, Discharging)]),
            Some(battery(20, Discharging))
        );
        assert_eq!(
            lowest([battery(100, Full), battery(45, Charging)]),
            Some(battery(45, Charging))
        );
        assert_eq!(
            lowest([battery(100, Full), battery(100, Full)]),
            Some(battery(100, Full))
        );
        assert_eq!(
            lowest([battery(70, NotCharging), battery(100, Full)]),
            Some(battery(70, NotCharging))
        );
        assert_eq!(lowest([battery(55, Charging)]), Some(battery(55, Charging)));
    }

    #[test]
    fn a_battery_goes_to_the_wire_and_back_whole() {
        for state in [Discharging, Charging, Full, NotCharging] {
            let said = battery(37, state);
            assert_eq!(off_the_wire(said).and_then(on_the_wire), Some(said));
        }
    }
}
