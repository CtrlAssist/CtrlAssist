//! Setups: profiles being run.
//!
//! A setup goes by the name of its profile. Starting one finds a pad
//! for each of the profile's sources, then, off the reactor, opens those
//! pads, makes the virtual pads and builds the graph, and hands the
//! whole to the input thread. From then on the reactor follows it by the
//! input thread's reports and by the pads that come and go: a setup
//! missing a pad is held, and takes the pad back when it returns.

use std::collections::{BTreeMap, BTreeSet};
use std::fs::{File, OpenOptions};
use std::os::fd::{AsFd, OwnedFd};
use std::os::unix::fs::OpenOptionsExt as _;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use ctrlassist_core::{
    AudioId, AudioMode, Graph, Input, Level, NodeId, NodeSpec, SourceId, SourceSet,
};
use ctrlassist_device::moonshine::Stream;
use ctrlassist_device::{
    Command, Database, DualSenseData, Found, InputThread, NewGraph, Pad, Place, Report, Rested,
    SendError, Setup, SetupId, SteamRawError, Views, VirtualPad, Writes, own_address,
};
use ctrlassist_protocol::binding::{self, Candidate, Part};
use ctrlassist_protocol::endpoint::{profile, setup};
use ctrlassist_protocol::error::{ErrorCode, WireError};
use ctrlassist_protocol::payload::{self, Phase};
use ctrlassist_protocol::profile::{
    HapticsSource, HideMode, Identity, PadRef, Plan, PlannedSink, Profile, ProfileError,
};
use ctrlassist_protocol::serve::Responder;
use ctrlassist_protocol::{keys, rpc};
use tracing::{debug, error, info, warn};
use zenoh::query::Query;

use crate::audio;
use crate::blacklist::Blacklist;
use crate::book::{Book, Handed};
use crate::hiding::{Errand, Hidden, Hiding, Reading, Token, Unhidden};
use crate::hotplug::Holds;
use crate::mirror::{Mirrored, Of};
use crate::reactor::Reactor;
use crate::{device_haptics_source, device_identity};

/// One of a setup's pads.
#[derive(Debug)]
struct Slot {
    /// Its name in the profile.
    name: String,
    /// Which pad the profile wants there.
    wanted: PadRef,
    /// The pad it is, once one that fits has been found.
    pad: Option<String>,
    /// Whether the input thread holds that pad now.
    present: bool,
    /// Whether the pad is being opened to go back, or hidden where it
    /// was grabbed for want of the hiding service.
    returning: bool,
    /// Whether it was asked for again while it was being opened: the
    /// pad may have come back meanwhile, so an opening that fails is
    /// tried once more.
    again: bool,
    /// The hiding service's name for the pad, while it has it hidden.
    token: Option<Token>,
    /// Why its pad, there, wasn't taken back as the profile asks, if it
    /// wasn't: it isn't sent for again until it is plugged in afresh.
    /// Taking a Steam Controller back can make its node go and come back
    /// whether it is taken or not, which would send for it again for
    /// ever.
    refused: Option<String>,
    /// The pad's model as Steam's blacklist writes it, from when the
    /// setup takes the pad only grabbed where its profile asks for it
    /// hidden until the pad is hidden or given up: kept while the pad is
    /// away, which is not given up. See [`listing`].
    listed: Option<String>,
}

impl Slot {
    fn new(name: String, wanted: PadRef, pad: Option<String>) -> Self {
        Self {
            name,
            wanted,
            pad,
            present: false,
            returning: false,
            again: false,
            token: None,
            refused: None,
            listed: None,
        }
    }
}

/// A setup, as the reactor follows it.
#[derive(Debug)]
struct Entry {
    /// Its name to the input thread.
    id: SetupId,
    phase: Phase,
    reason: Option<String>,
    slots: Vec<Slot>,
    sinks: Vec<payload::SetupSink>,
    /// Where each virtual pad has the actuators of the Bluetooth DualSenses
    /// behind it take their haptics from, by sink number: what it was made
    /// with.
    haptics: Vec<HapticsSource>,
    /// Every node, by node number: its name, and what it would select
    /// between if it selects.
    nodes: Vec<(String, Vec<String>)>,
    /// What each node has selected, by node number, as the input thread
    /// last reported; none for a node that doesn't select.
    selected: Vec<Option<usize>>,
    /// Every audio node, by its number.
    audio: Vec<AudioNode>,
    /// Who is owed something once the input thread hands it back.
    stopping: Option<Waiting>,
    /// A change it is taking as it runs, until the input thread has the
    /// new graph.
    taking: Option<Taking>,
    /// The profile's text it runs.
    toml: String,
    /// Whether the profile as kept now is another text, or gone.
    stale: bool,
    /// Why it runs another text than is kept, where something says:
    /// what the daemon's own asking it to take the change was refused
    /// with, or what it is on its way to before it can.
    untaken: Option<String>,
    /// How its pads are kept from games, as its profile says: how each
    /// was taken, and how one that returns is taken again.
    hide: HideMode,
    /// The models its virtual pads present themselves as, by vendor and
    /// product, once they are made: Steam is never told to leave one of
    /// those alone.
    presents: Vec<(u16, u16)>,
    /// Whether, failed, what it made is still being dropped: a stop or a
    /// start afresh waits for that, and not for its pads to be shown
    /// again, which a start that wants one waits for within its work.
    retiring: bool,
    /// What each of its pads and virtual pads holds, for the mirrors,
    /// once the input thread has been sent the setup.
    views: Option<Arc<Views>>,
    /// Its requests to the hiding service, ended as it stops or fails.
    errand: Arc<Errand>,
    /// The Moonshine stream its virtual pads were made for, if one, once
    /// they are made.
    stream: Option<Stream>,
}

/// A change a running setup is taking: what it will be once the input
/// thread has the new graph. Until then the setup is as it was, and what
/// the input thread reports is numbered by the old graph, so nothing
/// that names a pad or a node by number is sent meanwhile.
#[derive(Debug)]
struct Taking {
    responder: Updating,
    /// The profile's text it will run.
    toml: String,
    /// Its pads as they will be, by the new graph's source number.
    slots: Vec<Slot>,
    /// By the new graph's source number: which slot it has now whose pad
    /// that source keeps.
    keep: Vec<Option<usize>>,
    /// Its virtual pads' names, as the profile has them now.
    sinks: Vec<String>,
    /// Its nodes as they will be.
    nodes: Vec<(String, Vec<String>)>,
    /// Its audio nodes as they will be.
    audio: Vec<AudioNode>,
    /// Whether the input thread has been sent the graph. Before that,
    /// the pads it brings are being taken.
    sent: bool,
}

impl Taking {
    /// The pads this brings that the setup doesn't have.
    fn fresh(&self) -> impl Iterator<Item = &Slot> {
        let places = self.slots.iter().zip(&self.keep);
        places
            .filter(|(_, keep)| keep.is_none())
            .map(|(slot, _)| slot)
    }
}

/// The refusal of a profile that has one pad as two of its sources.
fn twice(source: &str, id: &str) -> WireError {
    WireError::refusal(
        ErrorCode::InvalidProfile,
        format!("source.{source}.pad: {id} is another source's pad too"),
    )
}

/// Works out a running setup's pads for `plan`: the slots as they will
/// be, and, by the plan's source number, which slot it has now whose pad
/// each source keeps. A source keeps the pad of the slot of its name
/// that wants the same pad; failing that, of a slot that wants the same
/// pad under another name; failing that, a pad the setup has that the
/// source could mean. So a pad stays open wherever the new profile has a
/// use for it. Any other source is found a pad as at a start. As at a
/// start, a pad a source names exactly is that source's: no source that
/// names a model keeps it or takes it.
fn rebind(
    book: &Book,
    name: &str,
    has: &[Slot],
    plan: &Plan,
) -> Result<(Vec<Slot>, Vec<Option<usize>>), WireError> {
    let named = named_exactly(plan);
    let mut keep: Vec<Option<usize>> = vec![None; plan.sources.len()];
    let mut kept = vec![false; has.len()];
    for pass in 0..3 {
        for (place, source) in keep.iter_mut().zip(&plan.sources) {
            if place.is_some() {
                continue;
            }
            let by_model = !matches!(source.pad, PadRef::Exact(_));
            let found = has.iter().zip(&kept).position(|(slot, kept)| {
                let reserved = slot
                    .pad
                    .as_deref()
                    .is_some_and(|pad| by_model && named.contains(&pad));
                !kept
                    && !reserved
                    && match pass {
                        0 => slot.name == source.name && slot.wanted == source.pad,
                        1 => slot.wanted == source.pad,
                        _ => slot
                            .pad
                            .as_deref()
                            .is_some_and(|pad| book.fits(pad, &source.pad)),
                    }
            });
            if let Some(found) = found {
                *place = Some(found);
                kept[found] = true;
            }
        }
    }
    // A pad a source names exactly and doesn't keep has to be free for
    // it: no other setup's, and no other source's that names one exactly.
    let mut exact: Vec<&str> = Vec::new();
    for (source, keep) in plan.sources.iter().zip(&keep) {
        let PadRef::Exact(id) = &source.pad else {
            continue;
        };
        if let Some(kept) = keep.and_then(|kept| has.get(kept)) {
            exact.extend(kept.pad.as_deref());
            continue;
        }
        match book.user(id) {
            // Its own pad, which another source keeps.
            Some(user) if user == name => return Err(twice(&source.name, id)),
            Some(user) => {
                return Err(WireError::refusal(
                    ErrorCode::PadInUse,
                    format!("{id} is part of the setup {user}"),
                ));
            }
            None if exact.contains(&id.as_str()) => return Err(twice(&source.name, id)),
            None => {}
        }
        exact.push(id);
    }
    // A source that keeps a slot has that slot's pad; any other is found
    // one as at a start.
    let parts: Vec<Part> = plan
        .sources
        .iter()
        .zip(&keep)
        .map(|(source, keep)| Part {
            wanted: &source.pad,
            kept: keep
                .and_then(|kept| has.get(kept))
                .map(|kept| kept.pad.as_deref()),
        })
        .collect();
    let pads: Vec<Option<String>> = binding::bind(&parts, &book.candidates())
        .into_iter()
        .map(|pad| pad.map(str::to_string))
        .collect();
    let slots = plan
        .sources
        .iter()
        .zip(&keep)
        .zip(pads)
        .map(|((source, keep), pad)| {
            let kept = keep.and_then(|kept| has.get(kept));
            Slot {
                present: kept.is_some_and(|kept| kept.present),
                token: kept.and_then(|kept| kept.token),
                refused: kept.and_then(|kept| kept.refused.clone()),
                ..Slot::new(source.name.clone(), source.pad.clone(), pad)
            }
        })
        .collect();
    Ok((slots, keep))
}

/// The pads `plan`'s sources name exactly: each is that source's, and
/// no source that names a model takes it.
fn named_exactly(plan: &Plan) -> Vec<&str> {
    binding::named_exactly(plan.sources.iter().map(|source| &source.pad))
}

/// The pads a setup's sources name exactly, as [`named_exactly`].
fn named_by(slots: &[Slot]) -> Vec<String> {
    slots
        .iter()
        .filter_map(|slot| match &slot.wanted {
            PadRef::Exact(id) => Some(id.clone()),
            _ => None,
        })
        .collect()
}

/// For whom a setup takes up its profile as it is kept now, and who is
/// told how it went.
#[derive(Debug)]
pub(crate) enum Updating {
    /// The daemon itself, for a profile a reload found changed.
    Reload,
    /// The daemon itself, for a setup whose virtual pads were made for
    /// no stream, or another user's, before a pad of a stream's came to it.
    Stream,
    /// A client that kept a profile, which is owed what came of that
    /// for the setup running it.
    Put(Responder<profile::Put>),
    /// The daemon itself, for a change a setup owed: one kept while it
    /// was on its way to something else, or refused for a pad that has
    /// come since.
    Owed,
}

impl Updating {
    async fn ok(self, updated: &rpc::UpdateReport) {
        match self {
            Self::Put(responder) => {
                let report = rpc::PutReport {
                    taken: Some(*updated),
                    untaken: None,
                    owed: false,
                };
                responder.ok(&report).await;
            }
            Self::Reload => {
                info!(
                    disruptive = updated.disruptive,
                    start = updated.start,
                    "a setup took up its reloaded profile"
                );
            }
            Self::Stream => {
                info!(
                    start = updated.start,
                    "a setup started again, its virtual pads made for its pad's stream"
                );
            }
            Self::Owed => {
                info!(
                    disruptive = updated.disruptive,
                    start = updated.start,
                    "a setup took up the change it owed"
                );
            }
        }
    }

    async fn err(self, refusal: &WireError) {
        match self {
            // The profile is kept all the same: the put isn't refused,
            // and says why its setup runs what it had.
            Self::Put(responder) => {
                warn!(code = %refusal.code, reason = refusal.message, "a setup couldn't take up the profile kept for it");
                responder.ok(&untaken(refusal.clone())).await;
            }
            Self::Reload => {
                warn!(code = %refusal.code, reason = refusal.message, "a setup couldn't take up its reloaded profile");
            }
            Self::Stream => {
                warn!(code = %refusal.code, reason = refusal.message, "a setup couldn't start again for its pad's stream");
            }
            // Tried again at each pad that comes: said once, where it
            // was first refused.
            Self::Owed => {
                debug!(code = %refusal.code, reason = refusal.message, "a setup still can't take up the change it owes");
            }
        }
    }

    /// The setup is on its way to something else, and takes the change
    /// once it has: nothing is refused for when it was asked.
    async fn owed(self) {
        if let Self::Put(responder) = self {
            let report = rpc::PutReport {
                taken: None,
                untaken: None,
                owed: true,
            };
            responder.ok(&report).await;
        }
    }

    /// The setup `setup` was stopped as the change restarted it: a put
    /// says so, and a reload's has nothing gone wrong to warn of, the
    /// stop being what the user asked.
    async fn stopped(self, setup: &str) {
        match self {
            Self::Put(responder) => responder.ok(&untaken(stopped_as_it_started())).await,
            Self::Reload | Self::Owed => {
                info!(
                    setup,
                    "a setup was stopped as it restarted for its reloaded profile"
                );
            }
            Self::Stream => {
                info!(
                    setup,
                    "a setup was stopped as it started again for its pad's stream"
                );
            }
        }
    }
}

/// A put's answer for a profile kept and not taken up by its setup.
fn untaken(why: WireError) -> rpc::PutReport {
    rpc::PutReport {
        taken: None,
        untaken: Some(why),
        owed: false,
    }
}

/// Who waits for a setup the input thread was asked to stop.
#[derive(Debug)]
pub(crate) enum Waiting {
    /// A stop, owed its reply.
    Stop(Responder<setup::Stop>),
    /// An update, for which the setup is started again.
    Update(Updating),
}

/// What a start is refused with when its setup is stopped as it starts,
/// and an update when its setup is stopped as it restarts.
fn stopped_as_it_started() -> WireError {
    WireError::refusal(ErrorCode::SetupFailed, STOPPED)
}

/// What an update by stopping and starting costs, and the start it comes
/// to.
const fn restarted(start: SetupId) -> rpc::UpdateReport {
    rpc::UpdateReport {
        disruptive: true,
        start: start.0,
    }
}

/// What an update by a new graph costs, and the start that takes it.
const fn taken(start: SetupId) -> rpc::UpdateReport {
    rpc::UpdateReport {
        disruptive: false,
        start: start.0,
    }
}

/// For each node of a new graph, the node of the old one it carries on
/// from, which is the one of its name, and where each of the old node's
/// choices is among its own, by what the profile calls them. A node that
/// selects then goes on selecting what it had.
fn carry(
    old: &[(String, Vec<String>)],
    new: &[(String, Vec<String>)],
) -> Vec<Option<(NodeId, Vec<Option<usize>>)>> {
    new.iter()
        .map(|(name, choices)| {
            let (node, (_, were)) = old.iter().enumerate().find(|(_, (was, _))| was == name)?;
            let places = were
                .iter()
                .map(|was| choices.iter().position(|choice| choice == was))
                .collect();
            Some((NodeId(node), places))
        })
        .collect()
}

/// Each node of `plan`, by node number: its name, and what it selects
/// between, in the words of the profile.
fn choosers(plan: &Plan) -> Vec<(String, Vec<String>)> {
    let named = |input: &Input| match *input {
        Input::Source(SourceId(source)) => plan
            .sources
            .get(source)
            .map_or_else(String::new, |source| source.name.clone()),
        Input::Node(NodeId(node), output) => {
            let name = plan.nodes.get(node).cloned().unwrap_or_default();
            match plan.graph.nodes.get(node) {
                // A demux's outputs are told apart by number.
                Some(NodeSpec::Demux { .. }) => format!("{name}.{output}"),
                _ => name,
            }
        }
    };
    plan.graph
        .nodes
        .iter()
        .zip(&plan.nodes)
        .map(|(spec, name)| {
            let choices = match spec {
                NodeSpec::Mux { inputs, .. } => inputs.iter().map(named).collect(),
                NodeSpec::Demux { config, .. } => (0..config.outputs)
                    .map(|output| output.to_string())
                    .collect(),
            };
            (name.clone(), choices)
        })
        .collect()
}

/// One of a setup's audio nodes, in the words of its profile.
#[derive(Clone, Debug)]
struct AudioNode {
    name: String,
    /// The pads it selects between, by name: none for one that doesn't
    /// select.
    choices: Vec<String>,
    /// Which of the setup's virtual pads it is of.
    sink: usize,
    /// Which of the setup's pads it names.
    pads: Vec<usize>,
}

/// A plan's audio nodes, by their number.
fn audio_nodes(plan: &Plan) -> Vec<AudioNode> {
    plan.graph
        .audio
        .iter()
        .zip(&plan.audio)
        .map(|(spec, name)| AudioNode {
            name: name.clone(),
            choices: if spec.mode == AudioMode::Selected {
                spec.pads
                    .iter()
                    .filter_map(|pad| plan.sources.get(pad.0))
                    .map(|source| source.name.clone())
                    .collect()
            } else {
                Vec::new()
            },
            sink: spec.sink.0,
            pads: spec.pads.iter().map(|pad| pad.0).collect(),
        })
        .collect()
}

impl Entry {
    /// Whether `plan` is of the virtual pads this setup has: as many, of
    /// the same identities, on the same bus and taking the haptics of the
    /// pads behind from the same place, in the same order. Then the setup
    /// can take it as it runs, whatever else differs, its pads included:
    /// a virtual pad is made anew only to be another thing to a game, or
    /// to the pads behind it.
    fn has_the_virtual_pads_of(&self, plan: &Plan) -> bool {
        self.sinks.len() == plan.sinks.len()
            && self.sinks.iter().zip(&plan.sinks).all(|(has, sink)| {
                has.identity == sink.identity.as_str() && has.bluetooth == sink.bluetooth
            })
            && self
                .haptics
                .iter()
                .eq(plan.sinks.iter().map(|sink| &sink.haptics_source))
    }

    /// Running with every pad there, held without one.
    fn settle(&mut self) {
        self.phase = if self.slots.iter().all(|slot| slot.present) {
            Phase::Running
        } else {
            Phase::Held
        };
    }
}

/// What the setups want of audio, by the PipeWire it is wanted in.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub(crate) struct Placed {
    /// In the user's own.
    pub(crate) own: audio::Wanted,
    /// In a stream's session's, by its socket: only those with a virtual
    /// pad with audio.
    pub(crate) streams: BTreeMap<PathBuf, audio::Wanted>,
}

/// The setups that exist, by name.
#[derive(Debug, Default)]
pub(crate) struct Setups {
    /// How many have been started, for the next one's [`SetupId`].
    started: u32,
    entries: BTreeMap<String, Entry>,
    /// The setups an update stopped to start again, each gone and being
    /// dropped: what the update is [owed](Owed) under, by name.
    restarting: BTreeMap<String, Owing>,
    /// The pads each setup stopped to start again let go of, by its name,
    /// until it has started again and taken them, or not: a stream isn't
    /// told meanwhile that no setup has one, which would have its host put
    /// the pad in front of the stream's games for that moment.
    resuming: BTreeMap<String, Vec<String>>,
    /// How many times a setup with audio has started or taken another
    /// profile: each has the audio tried again, where it had failed.
    sounding: u64,
    /// Whether each pad of the setups' audio nodes has a sound card, by
    /// id, for the ones the audio thread has looked at; none of them while
    /// the audio is off.
    cards: BTreeMap<String, bool>,
}

impl Setups {
    /// Whether a setup reads the pad `id` now: the input thread holds it
    /// for one of its slots, which hasn't refused it.
    pub(crate) fn reads(&self, id: &str) -> bool {
        self.entries.values().any(|entry| {
            entry.slots.iter().any(|slot| {
                slot.present && slot.refused.is_none() && slot.pad.as_deref() == Some(id)
            })
        })
    }

    /// Whether a setup has the pad `id` hidden now, and so could be given
    /// its raw node.
    pub(crate) fn hides(&self, id: &str) -> bool {
        self.entries.values().any(|entry| {
            entry
                .slots
                .iter()
                .any(|slot| slot.present && slot.token.is_some() && slot.pad.as_deref() == Some(id))
        })
    }

    /// The pads the setup `name` has hidden now, by id.
    pub(crate) fn hidden<'a>(&'a self, name: &str) -> impl Iterator<Item = &'a str> + use<'a> {
        let slots = self.entries.get(name).map(|entry| entry.slots.iter());
        slots.into_iter().flatten().filter_map(|slot| {
            (slot.present && slot.token.is_some())
                .then_some(slot.pad.as_deref())
                .flatten()
        })
    }

    fn name_of(&self, id: SetupId) -> Option<String> {
        self.entries
            .iter()
            .find(|(_, entry)| entry.id == id)
            .map(|(name, _)| name.clone())
    }

    /// Whether the pad of `entry`'s slot `index` is one its audio nodes
    /// name, is there, and has no sound card. False for one that hasn't been
    /// looked at, as none is while the audio is off.
    fn lacks_a_card(&self, entry: &Entry, index: usize) -> bool {
        let named = entry.audio.iter().any(|node| node.pads.contains(&index));
        let pad = entry
            .slots
            .get(index)
            .filter(|slot| slot.present)
            .and_then(|slot| slot.pad.as_ref());
        named && pad.is_some_and(|pad| self.cards.get(pad) == Some(&false))
    }

    /// What the setups want of the audio threads: each virtual pad with
    /// audio of a setup that has its virtual pads, joined as the input
    /// thread last said, and the pads their audio nodes name that are
    /// there; in the user's own PipeWire, or for a setup made for a
    /// stream, in the PipeWire of the session streamed now, `sound`. A
    /// stream's setup has none while no session is streamed, and the
    /// user's where the session's host named no PipeWire of its own.
    fn audio(&self, book: &Book, sound: Option<Option<&Path>>) -> Placed {
        let fresh = || audio::Wanted {
            attempt: self.sounding,
            ..audio::Wanted::default()
        };
        let mut placed = Placed {
            own: fresh(),
            streams: BTreeMap::new(),
        };
        for (name, entry) in &self.entries {
            if !matches!(entry.phase, Phase::Running | Phase::Held) {
                continue;
            }
            let wanted = match (entry.stream.is_some(), sound) {
                (false, _) | (true, Some(None)) => &mut placed.own,
                // Its actuators also play what the session's applications
                // play to its own sink, whatever the haptics source says of
                // it.
                (true, Some(Some(server))) => placed
                    .streams
                    .entry(server.to_path_buf())
                    .or_insert_with(|| audio::Wanted {
                        fed_from: Some(ctrlassist_device::moonshine::SESSION_SINK.to_string()),
                        ..fresh()
                    }),
                (true, None) => continue,
            };
            // A pad of the profile's by its name, as the one it is.
            let pads = |names: &[String]| -> Vec<String> {
                entry
                    .slots
                    .iter()
                    .filter(|slot| names.contains(&slot.name))
                    .filter_map(|slot| slot.pad.clone())
                    .collect()
            };
            for (index, sink) in entry.sinks.iter().enumerate() {
                if entry.audio.iter().any(|node| node.sink == index) {
                    wanted.voices.push(audio::Voice {
                        speakers: pads(&sink.speakers),
                        microphones: pads(&sink.microphones),
                        haptics: pads(&sink.haptics),
                        ..audio::Voice::new(name, &sink.name, entry.sinks.len() == 1)
                    });
                }
            }
            // The pads the audio nodes name, and any other a virtual pad's
            // sound for the actuators reaches.
            let named = entry.slots.iter().enumerate().filter(|(index, slot)| {
                entry.audio.iter().any(|node| node.pads.contains(index))
                    || entry
                        .sinks
                        .iter()
                        .any(|sink| sink.haptics.contains(&slot.name))
            });
            for (_, slot) in named {
                if let Some(pad) = slot.pad.as_ref().filter(|_| slot.present)
                    && let Some(node) = book.node(pad)
                {
                    wanted.pads.insert(pad.clone(), node.to_path_buf());
                }
            }
        }
        placed
    }

    pub(crate) fn setup(&self, name: &str) -> Option<payload::Setup> {
        let entry = self.entries.get(name)?;
        Some(payload::Setup {
            name: name.to_string(),
            start: entry.id.0,
            phase: entry.phase,
            // Why it failed, or else why a pad it waits for, there, was
            // refused.
            reason: entry
                .reason
                .clone()
                .or_else(|| entry.slots.iter().find_map(|slot| slot.refused.clone())),
            sources: entry
                .slots
                .iter()
                .enumerate()
                .map(|(index, slot)| payload::SetupSource {
                    name: slot.name.clone(),
                    pad: slot.pad.clone(),
                    present: slot.present,
                    no_card: self.lacks_a_card(entry, index),
                })
                .collect(),
            sinks: entry.sinks.clone(),
            behind: entry.stale.then(|| {
                entry
                    .untaken
                    .clone()
                    .unwrap_or_else(|| "it hasn't taken the change yet".to_string())
            }),
            nodes: entry
                .nodes
                .iter()
                .zip(&entry.selected)
                .filter_map(|((name, choices), selected)| {
                    Some(payload::SetupNode {
                        name: name.clone(),
                        choices: choices.clone(),
                        selected: (*selected)?,
                    })
                })
                .collect(),
        })
    }
}

/// Runs `work`, or if it panics, logs that and runs `instead`: work done
/// off the reactor comes back to it whatever happens, or what waits on
/// it waits for good.
pub(crate) fn caught<T>(what: &str, work: impl FnOnce() -> T, instead: impl FnOnce() -> T) -> T {
    std::panic::catch_unwind(std::panic::AssertUnwindSafe(work)).unwrap_or_else(|_| {
        error!(work = what, "work done off the reactor panicked");
        instead()
    })
}

/// What the blocking work of a start made.
#[derive(Debug)]
pub(crate) struct Made {
    setup: Box<Setup>,
    /// Each virtual pad's event node, by sink number.
    nodes: Vec<PathBuf>,
    /// Which sources' pads were opened, by source number, and the hiding
    /// service's name for each it hid.
    pads: Vec<(bool, Option<Token>)>,
    /// What Steam's blacklist has for each source's pad, by source
    /// number, as [`listing`] has it: set already, for the start to be
    /// answered with Steam's files written.
    listed: Vec<Option<String>>,
    /// The models the virtual pads present themselves as, by vendor and
    /// product.
    presents: Vec<(u16, u16)>,
    /// The Moonshine stream its virtual pads were made for, if one.
    stream: Option<Stream>,
}

/// Why a start made nothing.
#[derive(Debug)]
enum Why {
    /// It was stopped first.
    Stopped,
    /// It failed, for the reason given.
    Failed(String),
}

/// Why a start's blocking work made nothing, and what of it is left to
/// undo: the pads it had the hiding service hide, which are shown again.
#[derive(Debug)]
pub(crate) struct Unmade {
    why: Why,
    /// The hiding service's name for each pad it hid, by source number.
    tokens: Vec<Option<Token>>,
    /// What says when each pad it opened, dropped since, has been left at
    /// rest, by what the pad is known by.
    rested: Vec<(String, Rested)>,
}

impl Unmade {
    /// A start that failed with nothing left to undo.
    fn new(reason: impl Into<String>) -> Self {
        Self {
            why: Why::Failed(reason.into()),
            tokens: Vec::new(),
            rested: Vec::new(),
        }
    }

    /// A start stopped with nothing left to undo.
    #[cfg(test)]
    fn stopped() -> Self {
        Self {
            why: Why::Stopped,
            tokens: Vec::new(),
            rested: Vec::new(),
        }
    }
}

/// Who asked for a setup to start.
#[derive(Debug)]
pub(crate) enum Asker {
    /// A client, which is owed a reply.
    Client(Responder<setup::Start>),
    /// The daemon itself, for a profile that starts by itself.
    Daemon,
    /// A client that asked for an update, which is owed its reply once
    /// the setup runs again.
    Update(Updating),
}

impl Asker {
    /// The setup started, as the start `start`.
    async fn ok(self, start: SetupId) {
        match self {
            Self::Client(responder) => responder.ok(&rpc::Ack {}).await,
            Self::Update(responder) => responder.ok(&restarted(start)).await,
            Self::Daemon => {}
        }
    }

    async fn err(self, refusal: &WireError) {
        match self {
            Self::Client(responder) => responder.err(refusal).await,
            Self::Update(responder) => responder.err(refusal).await,
            Self::Daemon => {
                warn!(code = %refusal.code, reason = refusal.message, "a profile that starts by itself couldn't");
            }
        }
    }

    /// The setup `setup` was stopped as it started.
    async fn stopped(self, setup: &str) {
        match self {
            Self::Update(updating) => updating.stopped(setup).await,
            asker @ (Self::Client(_) | Self::Daemon) => asker.err(&stopped_as_it_started()).await,
        }
    }
}

/// Who is owed an answer once work off the reactor comes back. Kept by
/// the reactor and not by the work, so that a daemon that stops answers
/// it that it is stopping, whatever has become of the work.
#[derive(Debug)]
pub(crate) enum Owed {
    /// Whoever asked for a start.
    Start(Asker),
    /// Whoever asked for an update the setup took as it ran.
    Update(Updating),
    /// Whoever waits for a setup to have stopped.
    Wait(Waiting),
}

impl Owed {
    /// Answers that the daemon is stopping.
    pub(crate) async fn stopping(self) {
        let refusal = WireError::daemon_shutting_down();
        match self {
            Self::Start(asker) => asker.err(&refusal).await,
            Self::Update(responder) | Self::Wait(Waiting::Update(responder)) => {
                responder.err(&refusal).await;
            }
            Self::Wait(Waiting::Stop(responder)) => responder.err(&refusal).await,
        }
    }
}

/// The reactor's note of what it [owes](Owed) while work is out.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug)]
pub(crate) struct Owing(u64);

/// Work done off the reactor, come back to it.
#[derive(Debug)]
pub(crate) enum Done {
    /// What a pad a stream asked about, and the book doesn't know, was
    /// found to be.
    Stranger {
        stream: u64,
        index: u8,
        /// Nothing where it couldn't be told.
        verdict: Option<crate::streams::Verdict>,
    },
    /// A start's pads are open and its virtual pads made, or not.
    Started {
        name: String,
        outcome: Result<Made, Unmade>,
        asker: Owing,
    },
    /// The pads a change brings are open, each that could be, by the
    /// new graph's source number, with the hiding service's name for
    /// each it hid; `ids` says what each source's pad is known by.
    Retaken {
        name: String,
        /// The setup's start that asked for the change.
        setup: SetupId,
        graph: Box<Graph>,
        ids: Vec<Option<String>>,
        pads: Vec<Option<(Pad, Option<Token>)>>,
        /// Why a pad it brings, there, couldn't be taken as the profile
        /// asks, if one couldn't: the change isn't made.
        refused: Option<String>,
    },
    /// A graph the input thread replaced is gone, and the pads it had no
    /// place for are to be shown again: the update is answered.
    Taken {
        responder: Owing,
        /// The setup's start, which took the change.
        start: SetupId,
        shows: Vec<Show>,
    },
    /// A pad that returned is open again, or couldn't be opened.
    Returned {
        name: String,
        /// The setup that sent for it.
        setup: SetupId,
        /// The pad, by what it is known by.
        id: String,
        pad: Option<Box<Pad>>,
        /// The hiding service's name for it as it has it hidden now: the
        /// one the setup had, which it opened the pad again under, or one
        /// it hid it under just now; none for a pad only grabbed, or left
        /// as it is.
        token: Option<Token>,
        /// Whether it was there and couldn't be taken back as the profile
        /// asks: see [`Untaken::Refused`].
        refused: Option<String>,
    },
    /// A pad a setup holds grabbed for want of the hiding service has
    /// been hidden now that the service is back, or couldn't be.
    Rehidden {
        name: String,
        /// The setup that had it hidden.
        setup: SetupId,
        /// The pad, by what it is known by.
        id: String,
        /// The hiding service's name for it, if it hid it.
        token: Option<Token>,
    },
    /// A setup the input thread handed back is gone, virtual pads and
    /// all, and its pads are to be shown again; a stop that was waiting
    /// for that is seen to.
    Retired {
        name: String,
        setup: SetupId,
        waiting: Option<Owing>,
        shows: Vec<Show>,
    },
    /// The hiding service has shown a pad again, or let go of it.
    Shown { pad: String },
    /// A connected pad was copied, or couldn't be.
    Copied(Option<DualSenseData>),
    /// The hiding service has been looked for, as the daemon starts or as
    /// its socket was made.
    Looked,
    /// Something was dropped where dropping may block, and then these
    /// pads are to be shown again.
    Dropped(Vec<Show>),
    /// Steam's blacklist was brought to what the setups want of it, as
    /// the pads one holds grabbed changed.
    Listed,
}

/// A pad the reactor has set about showing again, published as hidden
/// until it is: the reading asks it of the hiding service, once whatever
/// still reads the pad has been dropped and its writer, if it is to be
/// waited for, has left it at rest.
#[derive(Debug)]
pub(crate) struct Show {
    pad: String,
    reading: Reading,
    /// What the reading waits for before it asks.
    rest: Option<Rest>,
}

/// What showing a pad again waits for first: the thread that writes to
/// the pad's raw node having written the report that leaves the pad at
/// rest, and closed the node. Showing the pad re-binds its driver, which
/// cuts off a write not yet made and puts back what the driver keeps,
/// its lights and its motors stopped, but not a DualSense's trigger
/// effects, which only that report turns off. Waited for on the
/// reading's own task, never the reactor, and only once the pad has been
/// dropped, which is what starts the writer on it: until then the wait
/// would never end. A wait is bounded by the writer alone, each write by
/// the kernel's five seconds on a pad that stalls.
pub(crate) struct Rest(Box<dyn FnOnce() + Send>);

impl std::fmt::Debug for Rest {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("Rest")
    }
}

impl Rest {
    /// What to wait for before showing again a pad whose writer is
    /// `rested`, if anything.
    fn of(rested: Rested) -> Option<Self> {
        match rested.writes() {
            Writes::Reports => Some(Self(Box::new(move || rested.wait()))),
            // A pad sent its level through a kernel effect has nothing a
            // re-bind leaves on: trigger effects are a raw node's. Its
            // effect's erase can wait 30 seconds on whatever program
            // makes the pad, which its showing again needn't. A pad sent
            // nothing is at rest already.
            _ => None,
        }
    }

    fn wait(self) {
        (self.0)();
    }
}

/// Each of `pads` by what it is known by, with what says when its writer
/// has left it at rest: taken before the pads are dropped.
fn rested_of<'a>(pads: impl IntoIterator<Item = &'a Pad>) -> Vec<(String, Rested)> {
    pads.into_iter()
        .map(|pad| (pad.identifiers().id().to_string(), pad.rested()))
        .collect()
}

/// [`rested_of`] the pads a command to the input thread carries.
fn rested_in(command: &Command) -> Vec<(String, Rested)> {
    match command {
        Command::Start(_, setup) => rested_of(setup.pads().iter().flatten().map(|pad| &**pad)),
        Command::NewGraph { graph, .. } => {
            rested_of(graph.pads().iter().flatten().map(|pad| &**pad))
        }
        Command::PadBack { pad, .. } => rested_of([&**pad]),
        _ => Vec::new(),
    }
}

/// Has each of `shows` whose pad is in `rested` wait for that pad's
/// writer, and no other's, before the hiding service is asked.
fn after_rest(shows: &mut [Show], rested: Vec<(String, Rested)>) {
    for (pad, rested) in rested {
        if let Some(show) = shows.iter_mut().find(|show| show.pad == pad) {
            show.rest = Rest::of(rested);
        }
    }
}

/// Drops `dropped`, which holds the pads of `shows`, as work off the
/// reactor, and hands `shows` back to be asked. Should dropping panic, no
/// show waits for its pad's writer: a pad not dropped wouldn't have it
/// start, and the wait would never end.
fn drop_before(dropped: impl Send, mut shows: Vec<Show>) -> Vec<Show> {
    let whole = caught(
        "dropping",
        || {
            drop(dropped);
            true
        },
        || false,
    );
    if !whole {
        for show in &mut shows {
            show.rest = None;
        }
    }
    shows
}

/// Opens a pad for writing too: rumble is written to the node it is
/// read from.
fn open(node: &Path, handed: &Handed) -> Result<OwnedFd, String> {
    OpenOptions::new()
        .read(true)
        .write(true)
        .open(node)
        .or_else(|_| File::open(node))
        .map(OwnedFd::from)
        // A node closed to this user that a stream handed over open is
        // read from what was handed.
        .or_else(|error| handed.open(node).ok_or(error))
        .map_err(|error| format!("opening {}: {error}", node.display()))
}

/// Whether `node` is closed to the daemon's user: [`open`] would be
/// refused it for who the user is. Asked of the node's mode and ACL, with
/// nothing opened, so it waits on nothing; what else may refuse an open
/// is found by opening.
pub(crate) fn closed_to_us(node: &Path, handed: &Handed) -> bool {
    use rustix::fs::{Access, AtFlags, CWD, accessat};
    use rustix::io::Errno;

    matches!(
        accessat(CWD, node, Access::READ_OK, AtFlags::empty()),
        Err(Errno::ACCESS | Errno::PERM)
    ) && !handed.has(node)
}

fn read(fd: OwnedFd, node: &Path, database: &Database) -> Result<Pad, String> {
    Pad::with_database(fd, database).map_err(|error| format!("reading {}: {error}", node.display()))
}

/// The device a node handed over is of, by its place in sysfs: the HID
/// device of a raw node, and of an event node the device above its input
/// device, which is the HID device of a pad that has one.
fn device_of(node: &Path) -> Option<PathBuf> {
    let name = node.file_name()?;
    let class = if name.to_str()?.starts_with("hidraw") {
        Path::new("/sys/class/hidraw").join(name).join("device")
    } else {
        Path::new("/sys/class/input")
            .join(name)
            .join("device/device")
    };
    std::fs::canonicalize(class).ok()
}

/// What the pad a stream handed `nodes` of is, among the pads `connected`
/// now: the one whose event node is among them, or is under the device
/// one of them is of, by the name the book has or will have it by; or
/// none the book will have, where the daemon sets that pad aside, as its
/// own virtual pads and, unless it takes them, its tests' pads. Nothing
/// where no pad connected is it: udev may not have finished with it, or
/// the daemon takes it for no pad, and which can't be told.
fn stranger(
    nodes: &[PathBuf],
    connected: &[Found],
    test_pads: bool,
) -> Option<crate::streams::Verdict> {
    use crate::streams::Verdict;

    let devices: Vec<PathBuf> = nodes.iter().filter_map(|node| device_of(node)).collect();
    let found = connected.iter().find(|found| {
        nodes.contains(&found.node)
            || devices
                .iter()
                .any(|device| found.syspath.starts_with(device))
    })?;
    if found.is_own_output() || (found.identifiers.is_test_pad() && !test_pads) {
        Some(Verdict::Aside)
    } else {
        Some(Verdict::Known(found.identifiers.id().to_string()))
    }
}

/// A pad to take: what it is known by, and the node it was last seen on.
#[derive(Debug)]
pub(crate) struct Wanted {
    id: String,
    node: PathBuf,
    /// What was handed over open, its node perhaps among it.
    handed: Handed,
}

/// The hiding service, and the errand of the setup a piece of work asks
/// it for.
type Asking<'a> = (&'a Hiding, &'a Arc<Errand>);

/// Why a setup's pads weren't taken: it was stopped first.
const STOPPED: &str = "it was stopped as it started";

/// What the audio threads together said, from what each last said: on
/// where any is, else off where any is, the user's own reason first, and
/// else idle; and of each pad looked at, whether any found it a sound
/// card.
fn heard(
    said: &BTreeMap<Option<PathBuf>, audio::Said>,
) -> (payload::Audio, BTreeMap<String, bool>) {
    let (mut on, mut off) = (false, None);
    let mut cards = BTreeMap::new();
    // The user's own comes first, by none.
    for said in said.values() {
        match said {
            audio::Said::Idle => {}
            audio::Said::On { cards: found } => {
                on = true;
                for (pad, has) in found {
                    *cards.entry(pad.clone()).or_insert(false) |= *has;
                }
            }
            audio::Said::Off(reason) => {
                off.get_or_insert_with(|| reason.clone());
            }
        }
    }
    let state = match (on, off) {
        (true, _) => payload::Audio::On,
        (false, Some(reason)) => payload::Audio::Off { reason },
        (false, None) => payload::Audio::Idle,
    };
    (state, cards)
}

/// Gives a hidden DualSense on USB, or a hidden DualShock 4, its raw
/// node, which only the hiding service can open: what a game sends a
/// virtual DualSense beyond rumble is written there, the whole of it to
/// a DualSense and the lightbar's color to a DualShock 4. Either's is
/// read as well, on a duplicate of the same descriptor, for its motion
/// sensors, touchpad and click. Any other pad, and one whose raw
/// node isn't to be had, is left to rumble through the kernel and is
/// sent nothing else, its motion and touchpad at rest.
fn give_raw(pad: &mut Pad, token: Token, (hiding, errand): Asking<'_>) {
    if !pad.could_take_output() {
        return;
    }
    if let Some(raw) = hiding.raw_of(errand, token)
        && let Err(error) = pad.set_raw(raw)
    {
        warn!(%error, "a pad's raw node can't be written to or read; it gets rumble and nothing else, and its motion and touchpad rest");
    }
    note_feed(pad, hiding);
}

/// Notes how the daemon feeds `pad` its sound, once it has its raw node:
/// a DualSense on Bluetooth has no sound card, so what it is to feel is
/// written there too. None for any other, nor for one that was on
/// Bluetooth before and isn't now.
fn note_feed(pad: &mut Pad, hiding: &Hiding) {
    let id = pad.identifiers().id().to_string();
    let feed = pad
        .take_sound()
        .map(|sound| audio::Feed::new(std::sync::Mutex::new(sound)));
    let mut feeds = hiding
        .feeds
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    match feed {
        Some(feed) => feeds.insert(id, feed),
        None => feeds.remove(&id),
    };
}

/// Opens the pad `wanted` where it was last seen: a descriptor on its
/// node, and the pad read from it. The kernel hands a freed node to the
/// next pad to connect, so what was opened is looked at before it is
/// taken for the pad wanted.
fn opened(wanted: &Wanted, database: &Database) -> Result<(OwnedFd, Pad), String> {
    let node = wanted.node.as_path();
    let fd = open(node, &wanted.handed)?;
    let dup = fd.try_clone().map_err(|error| error.to_string())?;
    let opened = read(dup, node, database)?;
    let found = opened.identifiers().id().to_string();
    if found != wanted.id {
        return Err(format!(
            "{} is {found} now, not {}",
            node.display(),
            wanted.id
        ));
    }
    Ok((fd, opened))
}

/// Why a pad wasn't taken.
#[derive(Debug)]
pub(crate) enum Untaken {
    /// It isn't there to take, or its node is another pad's by now: the
    /// setup goes on without it, and takes it when it comes back.
    Missing(String),
    /// It is there, and can't be taken as its setup's profile asks, for a
    /// reason a person can act on: a setup doesn't start with it, and
    /// doesn't send for it again until it is plugged in afresh.
    Refused(String),
}

impl Untaken {
    fn why(&self) -> &str {
        match self {
            Self::Missing(why) | Self::Refused(why) => why,
        }
    }
}

/// Who opens a Steam Controller's raw node for a setup.
#[derive(Clone, Copy)]
enum RawFrom<'a> {
    /// The daemon, by the node's path: the pad isn't hidden, and the
    /// packaged rule gives the seat its raw node.
    Path,
    /// The daemon, by the node's path, for a pad of a game-streaming
    /// host's stream: the host's rule gives the node to the user, unless
    /// it keeps it to the host's own group. What the host hands over of
    /// it isn't kept: open, it would take the pad's event nodes away.
    Stream,
    /// The hiding service, which has hidden the pad under this name: the
    /// node is the service's group's alone.
    Service(Asking<'a>, Token),
}

/// Why a Steam Controller's raw node wasn't opened.
enum Unopened {
    /// By the system's own error.
    Io(std::io::Error),
    /// The hiding service, asked for it, gave none.
    Service,
}

impl RawFrom<'_> {
    fn open(self, node: &Path) -> Result<OwnedFd, Unopened> {
        match self {
            Self::Path | Self::Stream => OpenOptions::new()
                .read(true)
                .write(true)
                .open(node)
                .map(OwnedFd::from)
                .map_err(Unopened::Io),
            Self::Service((hiding, errand), token) => {
                hiding.raw_of(errand, token).ok_or(Unopened::Service)
            }
        }
    }
}

/// Takes a Steam Controller opened on its event node for a setup: gives
/// it its raw node, which it is read through. Its driver takes its event
/// node away while that is open, which is told to the book first, through
/// `holds`. Opened by the daemon itself, that is as games see it grabbed:
/// those that read event nodes see nothing of it, and a program that
/// reads its raw node, as Steam and SDL's own driver do, still does.
/// Opened by the hiding service for a pad it has hidden, nothing else
/// reads the pad at all. Either way nothing can leave the pad to games,
/// so a profile that asks for that is refused.
fn hold_raw(
    mut pad: Pad,
    id: &str,
    hide: HideMode,
    holds: &Holds,
    from: RawFrom<'_>,
) -> Result<Pad, Untaken> {
    if hide == HideMode::None {
        return Err(Untaken::Refused(cant_be_left(id)));
    }
    let raw = match ctrlassist_device::steam_raw_node(pad.as_fd()) {
        Ok(raw) => raw,
        // Gone as it was taken, or its raw node not made yet: the pad is
        // taken as it comes.
        Err(SteamRawError::Missing(error)) => {
            return Err(Untaken::Missing(format!(
                "{id}'s raw node isn't there: {error}"
            )));
        }
        // What a person reads says what happened and what to do; the
        // node, the device and the system's error go to the log.
        Err(error) => {
            warn!(pad = id, %error, "a Steam Controller's raw node can't be told");
            let why = match error {
                SteamRawError::Ambiguous { .. } => format!(
                    "{id} is a Steam Controller that can't be told apart from another on the same Bluetooth adapter: connect one of them by its cable, or use one at a time"
                ),
                _ => format!(
                    "{id} is a Steam Controller whose raw interface can't be found. Unplug it and plug it in again to have it tried once more"
                ),
            };
            return Err(Untaken::Refused(why));
        }
    };
    // Kept to ask, once the hold ends, whether it had any effect.
    let event = pad
        .as_fd()
        .try_clone_to_owned()
        .map_err(|error| Untaken::Missing(format!("{id}'s event node: {error}")))?;
    holds.holding(&raw.syspath);
    let file = match from.open(&raw.node) {
        Ok(file) => file,
        Err(Unopened::Service) => {
            // Never opened, so its driver leaves its event node be.
            holds.not_holding(&raw.syspath);
            warn!(
                pad = id,
                "the hiding service gave no raw node for a Steam Controller it has hidden"
            );
            return Err(Untaken::Refused(format!(
                "{id} is a Steam Controller the hiding service hid and then couldn't open the raw interface of. Unplug it and plug it in again to have it tried once more"
            )));
        }
        Err(Unopened::Io(error)) => {
            // Never opened, so its driver leaves its event node be.
            holds.not_holding(&raw.syspath);
            let gone = error.kind() == std::io::ErrorKind::NotFound
                || error.raw_os_error() == Some(rustix::io::Errno::NODEV.raw_os_error());
            if gone {
                return Err(Untaken::Missing(format!(
                    "{id}'s raw node went as it was opened: {error}"
                )));
            }
            warn!(pad = id, node = %raw.node.display(), %error, "a Steam Controller's raw node can't be opened");
            let refused = error.kind() == std::io::ErrorKind::PermissionDenied;
            let why = if refused && matches!(from, RawFrom::Stream) {
                format!(
                    "{id} is a Steam Controller of a Moonshine stream, which keeps its raw interface closed to you, and CtrlAssist reads a Steam Controller through nothing else"
                )
            } else if refused {
                format!(
                    "{id} is a Steam Controller whose raw interface isn't yours to open. CtrlAssist's udev rule gives it to the person at the machine, and comes with its packages and its NixOS module: with the rule installed, and you at the machine, unplug the controller and plug it in again"
                )
            } else {
                format!(
                    "{id} is a Steam Controller whose raw interface can't be opened. Unplug it and plug it in again to have it tried once more"
                )
            };
            return Err(Untaken::Refused(why));
        }
    };
    if let Err(error) = pad.set_raw(file) {
        // A node that isn't the pad's own took nothing away. Any other
        // was opened, and the driver may be taking the event node away:
        // the pad holds a descriptor on a node that is going, and is let
        // go, to come back as its node does, or to be seen not to.
        if error.kind() == std::io::ErrorKind::InvalidInput {
            holds.not_holding(&raw.syspath);
        } else {
            drop(pad);
            hold_ended(&event, &raw.syspath, holds);
        }
        warn!(pad = id, node = %raw.node.display(), %error, "a Steam Controller's raw node can't be read");
        return Err(Untaken::Refused(format!(
            "{id} is a Steam Controller whose raw interface can't be read. Unplug it and plug it in again to have it tried once more"
        )));
    }
    watch_the_hold(&pad, event, raw.syspath, holds.clone());
    Ok(pad)
}

/// What a profile that asks for its pads to be left to games is told of
/// a Steam Controller, `what` naming it.
fn cant_be_left(what: &str) -> String {
    format!(
        "{what} is a Steam Controller, which CtrlAssist reads in a way that takes it from games, so it can't be left visible to them. Choose Hidden or Grabbed for Visibility (`hide = \"full\"` or `\"grab\"`)"
    )
}

/// The hold of the raw node of the pad on the event node at `syspath`
/// has ended, the raw node closed. If the pad's driver had taken the
/// event node away for it, `event`, opened on that node before, has hung
/// up, and the node's return is coming. If not, the hold had no effect,
/// as when the raw node was closed before the driver's work ran, which
/// looks at whether it is open only as it runs: no removal is coming, and
/// the mark on the node goes now, or a going of it later, as the pad
/// leaving a receiver's slot, would be taken for the hold's. What is left:
/// a hold closed while the driver's work is between seeing it open and
/// removing the node; the node's going is then taken for the pad's own,
/// and its return for a plugging in.
fn hold_ended(event: &OwnedFd, syspath: &Path, holds: &Holds) {
    if !ctrlassist_device::event_node_gone(event.as_fd()) {
        holds.not_holding(syspath);
    }
}

/// Has a thread of its own wait for `pad`'s hold of its raw node to end,
/// its writer done, which is once the pad is dropped and the raw node
/// closed for good, and then see [whether it had effect](hold_ended).
/// Nothing waits for the thread; a thread that can't be started leaves
/// the mark to its node's going.
fn watch_the_hold(pad: &Pad, event: OwnedFd, syspath: PathBuf, holds: Holds) {
    let rested = pad.rested();
    let started = std::thread::Builder::new()
        .name("hold".into())
        .spawn(move || {
            rested.wait();
            hold_ended(&event, &syspath, &holds);
        });
    if let Err(error) = started {
        warn!(%error, "the end of a raw node's hold can't be watched; a pad whose node it never took may be taken for away when the node goes");
    }
}

/// Takes a pad for a setup, keeping it from games as far as the setup's
/// profile asks: hidden by the hiding service, which hands back the
/// only descriptor left open on it, or else grabbed; grabbed only; or
/// left as it is. A Steam Controller is [read through its raw
/// node](hold_raw) besides, which the service opens for one it has
/// hidden; one it hasn't is as good as grabbed by that alone. Returns the
/// daemon's name for the pad if the service hid it. A setup stopped
/// meanwhile takes nothing more. A pad whose node went from under the
/// descriptor it was opened on is not taken: the pad is taken once it is
/// back. Where that was the hiding service's doing, a hide it refused
/// after re-binding the pad's driver, the pad is left grabbed for as long
/// as the setup runs.
fn take(
    wanted: &Wanted,
    database: &Database,
    (asking, holds): (Asking<'_>, &Holds),
    hide: HideMode,
) -> Result<(Pad, Option<Token>), Untaken> {
    let (hiding, errand) = asking;
    let node = wanted.node.as_path();
    let (fd, opened) = opened(wanted, database).map_err(Untaken::Missing)?;
    let steam = opened.identifiers().is_steam_controller();
    // A stream's own pad is kept from its games by the stream's host, and
    // is no pad the service knows: it is asked of the desk's pads alone.
    let of_a_stream = Stream::of_pad(node).is_some();
    // Holding the pad open is what shows the service it is ours to hide.
    let mut refused = false;
    if hide == HideMode::Full && !of_a_stream {
        match hiding.hide(errand, &wanted.id, fd.as_fd()) {
            Ok(Hidden { event, hold }) => {
                drop(opened);
                drop(fd);
                // Shown again, the hold dropped, should this fail or
                // panic before it is kept.
                let mut pad = read(event, node, database).map_err(Untaken::Missing)?;
                if steam {
                    let from = RawFrom::Service(asking, hold.token());
                    pad = hold_raw(pad, &wanted.id, hide, holds, from)?;
                } else {
                    give_raw(&mut pad, hold.token(), asking);
                }
                return Ok((pad, Some(hold.keep())));
            }
            Err(Unhidden::Ended) => return Err(Untaken::Missing(STOPPED.to_string())),
            // Grabbed instead.
            Err(Unhidden::Not) => {}
            Err(Unhidden::Refused) => refused = true,
        }
    }
    drop(fd);
    // A pad whose node went from under the descriptor it was opened on
    // would be lost the moment it was handed over.
    let went = || {
        if refused {
            // The service refused only after it had re-bound the pad's
            // driver, and asked again as the pad returns would re-bind
            // and refuse again, each time taking the pad from every
            // program for a moment.
            warn!(
                pad = wanted.id,
                "the hiding service refused a pad after re-binding its driver; the pad is grabbed for as long as its setup runs"
            );
            errand.leave_grabbed(&wanted.id);
        }
        Untaken::Missing(format!("{} went as the pad was taken", node.display()))
    };
    if steam {
        // Held by its raw node and never grabbed, so its node's going is
        // asked of the descriptor.
        if ctrlassist_device::event_node_gone(opened.as_fd()) {
            return Err(went());
        }
        let from = if of_a_stream {
            RawFrom::Stream
        } else {
            RawFrom::Path
        };
        return hold_raw(opened, &wanted.id, hide, holds, from).map(|pad| (pad, None));
    }
    let mut pad = opened;
    if hide != HideMode::None
        && let Err(error) = pad.grab()
    {
        // The kernel answers for a node that was removed with ENODEV.
        if error.raw_os_error() == Some(rustix::io::Errno::NODEV.raw_os_error()) {
            return Err(went());
        }
        warn!(node = %node.display(), %error, "a pad couldn't be grabbed; games will see it beside the virtual pad");
    }
    // A Moonshine stream's pad is never hidden, so its raw node isn't the
    // hiding service's to give: it is handed over with the pad's other
    // nodes, or the user's to open. With it, the pad's motion, touchpad and
    // what a game sends it are read and written as a hidden pad's are.
    if of_a_stream
        && pad.could_take_output()
        && let Some(raw) = stream_raw(node, &wanted.handed)
    {
        match pad.set_raw(raw) {
            // Fed its sound there as a hidden pad on Bluetooth is.
            Ok(()) => note_feed(&mut pad, hiding),
            Err(error) => {
                warn!(node = %node.display(), %error, "a stream's pad's raw node can't be read; its motion and touchpad stay at rest");
            }
        }
    }
    Ok((pad, None))
}

/// The raw node of the stream pad at `event_node`, as it was handed over
/// or failing that opened, found as the
/// hiding service finds one: the one under the pad's HID device.
fn stream_raw(event_node: &Path, handed: &Handed) -> Option<OwnedFd> {
    let name = event_node.file_name()?;
    let raws = Path::new("/sys/class/input")
        .join(name)
        .join("device/device/hidraw");
    let raw = std::fs::read_dir(raws).ok()?.flatten().next()?.file_name();
    let raw = Path::new("/dev").join(raw);
    if let Some(handed) = handed.open(&raw) {
        return Some(handed);
    }
    OpenOptions::new()
        .read(true)
        .write(true)
        .custom_flags((rustix::fs::OFlags::NONBLOCK | rustix::fs::OFlags::CLOEXEC).bits() as i32)
        .open(raw)
        .ok()
        .map(OwnedFd::from)
}

/// Takes back a pad that returned. One the service still has hidden is
/// opened through it: the pad was never visible in between. Returns the
/// daemon's name for the pad as the service has it hidden now: the one
/// it had, or a new one; none for a pad only grabbed, as when the
/// service was gone as it returned, or left as it is.
fn retake(
    wanted: &Wanted,
    token: Option<Token>,
    database: &Database,
    (asking, holds): (Asking<'_>, &Holds),
    hide: HideMode,
) -> Result<(Pad, Option<Token>), Untaken> {
    let (hiding, errand) = asking;
    if let Some(token) = token
        && let Some(event) = hiding.reopen(errand, token)
    {
        // The service knows the pad by what it is, not by its node.
        let mut pad = read(event, &wanted.node, database).map_err(Untaken::Missing)?;
        if pad.identifiers().is_steam_controller() {
            let from = RawFrom::Service(asking, token);
            pad = hold_raw(pad, &wanted.id, hide, holds, from)?;
        } else {
            give_raw(&mut pad, token, asking);
        }
        return Ok((pad, Some(token)));
    }
    let taken = take(wanted, database, (asking, holds), hide);
    // Taken, and not under the old name: hidden afresh, or grabbed. The
    // old name is given up, so that what it hid isn't left for the
    // connection's end to show again, nor the pad said to be hidden by
    // it. Its pad was let go as it went, and has no writer to wait for.
    if let (Ok((_, new)), Some(old)) = (&taken, token)
        && *new != Some(old)
    {
        hiding.give_up(&wanted.id, old);
    }
    taken
}

/// Hides a pad a setup holds grabbed for want of the hiding service, now
/// that the service is back: opened again beside the setup's own
/// descriptor, checked to be the pad wanted, and hidden, which re-binds
/// its driver. The re-bind removes the node the setup reads, so the
/// setup loses the pad, and takes it back through the service under the
/// name returned, as it takes back any hidden pad that returns. Returns
/// none, the pad left grabbed, if it wasn't hidden.
fn rehide(wanted: &Wanted, database: &Database, asking: Asking<'_>) -> Option<Token> {
    let (hiding, errand) = asking;
    let (fd, opened) = opened(wanted, database)
        .inspect_err(|error| {
            warn!(
                error,
                "a pad grabbed for want of the hiding service couldn't be hidden"
            );
        })
        .ok()?;
    let hidden = hiding.hide(errand, &wanted.id, fd.as_fd()).ok()?;
    drop(opened);
    drop(fd);
    // Opened again by its name as the setup takes it back, once its old
    // node has gone.
    drop(hidden.event);
    Some(hidden.hold.keep())
}

/// The address of the virtual pad `sink` of the setup `setup`: the same
/// each time that setup runs, since Steam keeps what it knows of a pad
/// by its address, and another for every other sink. `home` is where
/// this daemon keeps its state, so that two daemons on one machine, as
/// two users', don't give a pad the same address: the kernel's driver
/// refuses the second.
fn address_of(home: &Path, setup: &str, sink: &str) -> [u8; 6] {
    let hash = keys::pad_id(&format!("{}/{setup}/{sink}", home.display()));
    let number = u64::from_str_radix(&hash, 16).unwrap_or(0);
    own_address((number & 0x00ff_ffff) as u32)
}

/// The serial of the virtual Steam Controller `sink` of the setup
/// `setup`: the same each time that setup runs, since Steam keeps what it
/// knows of a pad by its serial, and another for every other sink and
/// every other daemon, as [`address_of`] is. Thirteen characters, the
/// most the kernel's driver can name the pad's battery by: a capital `F`,
/// which Steam asks a pad's serial to start with, giving every pad whose
/// serial doesn't one serial of its own making between them, and twelve
/// hex digits.
fn serial_of(home: &Path, setup: &str, sink: &str) -> String {
    let hash = keys::pad_id(&format!("{}/{setup}/{sink}", home.display()));
    let tail: String = hash.chars().take(12).collect();
    format!("F{}", tail.to_uppercase())
}

/// Makes one virtual pad of a setup.
fn make_sink(
    setup: &str,
    sink: &PlannedSink,
    dualsense: &(PathBuf, DualSenseData),
    steam: &[PathBuf],
    stream: Option<&Stream>,
) -> std::io::Result<VirtualPad> {
    let (home, data) = dualsense;
    let name = &sink.name;
    let made = match sink.identity {
        Identity::DualSense => {
            VirtualPad::dualsense_for(data, address_of(home, setup, name), sink.bluetooth, stream)
        }
        Identity::SteamController => {
            // What the installed Steam has for the pad, read as the pad
            // is made, so that Steam has nothing to offer it.
            let firmware = crate::blacklist::steam_controller_firmware(steam)
                .unwrap_or(ctrlassist_device::STEAM_CONTROLLER_FIRMWARE);
            VirtualPad::steam_controller_for(&serial_of(home, setup, name), firmware, stream)
        }
        identity @ (Identity::Generic | Identity::Xbox) => {
            VirtualPad::create_for(device_identity(identity), stream)
        }
    };
    made.map(|pad| pad.with_haptics_source(device_haptics_source(sink.haptics_source)))
}

/// What the start `id` of the setup `setup` goes by in Steam's
/// blacklist: a key of its own to each start. A start takes its entries
/// out once what it made is dropped, which a later start of the same
/// name doesn't wait for, and under the name alone that would take out
/// the later start's.
fn listing_key(setup: &str, id: SetupId) -> String {
    format!("{setup}/{}", id.0)
}

/// What Steam's blacklist is to have for `pad`, taken for a setup under
/// `hide` with the hiding service's name for it `token`, if anything. A
/// pad that is only grabbed is still Steam's to read some other way, so
/// Steam is told to leave its model alone, unless a virtual pad of the
/// setup is of that model too, as `presents` says: Steam goes by the
/// numbers. That is for a pad that was to be hidden and couldn't be: a
/// profile that asks for less than hiding is left with what it asks.
/// Nothing for a pad of a game-streaming host's stream, told by the tag
/// on the pad's `node`, which the host keeps from the stream's games, and
/// which is no pad of the desktop's Steam: the list is one file for every
/// Steam the user runs, and its model there would hide the stream's other
/// pads of that model from the stream's own Steam.
fn listing(
    pad: &Pad,
    node: Option<&Path>,
    token: Option<Token>,
    hide: HideMode,
    presents: &[(u16, u16)],
) -> Option<String> {
    let ids = pad.identifiers();
    let model = (ids.vendor, ids.product);
    let grabbed = hide == HideMode::Full && token.is_none();
    let of_a_stream = || node.and_then(Stream::of_pad).is_some();
    (grabbed && !presents.contains(&model) && !of_a_stream())
        .then(|| crate::blacklist::entry(model.0, model.1))
}

/// The user the daemon runs as, by number: whose stream's pads a profile
/// can name by their address before they have ever connected.
fn own_user() -> Option<u32> {
    let process = std::fs::metadata("/proc/self").ok()?;
    Some(std::os::unix::fs::MetadataExt::uid(&process))
}

/// Whether virtual pads made for the Moonshine stream `made`, or for none,
/// serve pads of the stream `pads` are of, or of none. Of a stream only its
/// user counts: Moonshine's rule closes a virtual pad made for one to all
/// but that user, whichever session its tag names, and Moonshine takes it
/// into whichever of the user's streams it is named to.
fn serves(made: Option<&Stream>, pads: Option<&Stream>) -> bool {
    made.map(Stream::user) == pads.map(Stream::user)
}

/// The Moonshine stream that a setup with `pads` would make its virtual
/// pads for, as far as each can be told now: a connected pad by its tag,
/// and one that isn't by its address, a client's pad of the daemon's user.
fn stream_of<'a>(book: &Book, pads: impl IntoIterator<Item = &'a str>) -> Option<Stream> {
    pads.into_iter().find_map(|pad| match book.node(pad) {
        Some(node) => Stream::of_pad(node),
        None => Stream::of_named(pad, own_user()?),
    })
}

/// The blocking part of a start.
fn make(
    plan: Plan,
    (setup, id): (&str, SetupId),
    nodes: &[Option<Wanted>],
    database: &Database,
    (asking, holds): (Asking<'_>, &Holds),
    dualsense: &(PathBuf, DualSenseData),
    blacklist: &Blacklist,
) -> Result<Made, Unmade> {
    let hide = plan.hide;
    // The pads the profile names outright: a stream's among them says
    // which stream the virtual pads are for though it hasn't connected.
    let named: Vec<String> = plan
        .sources
        .iter()
        .filter_map(|source| match &source.pad {
            PadRef::Exact(id) => Some(id.clone()),
            _ => None,
        })
        .collect();
    let graph = Graph::build(plan.graph).map_err(|error| Unmade::new(error.to_string()))?;
    let mut pads = Vec::new();
    let mut taken = Vec::new();
    // What a start that ends here leaves: its pads are let go here, and
    // shown again by the reactor, each once its writer has left it at
    // rest.
    let undone = |why: Why, taken: &[(bool, Option<Token>)], pads: Vec<Option<Pad>>| {
        let rested = rested_of(pads.iter().flatten());
        drop(pads);
        Unmade {
            why,
            tokens: taken.iter().map(|(_, token)| *token).collect(),
            rested,
        }
    };
    for node in nodes {
        // A setup stopped as it starts goes no further: what it has
        // taken is let go here.
        if asking.1.has_ended() {
            return Err(undone(Why::Stopped, &taken, pads));
        }
        // A pad that went between being chosen and being taken is one
        // the setup starts without; one there that can't be taken as the
        // profile asks is one it doesn't start with at all.
        let taking = node.as_ref().map(|node| {
            caught(
                "taking a pad",
                || take(node, database, (asking, holds), hide),
                || Err(Untaken::Missing("taking it panicked".to_string())),
            )
        });
        let pad = match taking {
            Some(Ok(pad)) => Some(pad),
            Some(Err(Untaken::Refused(reason))) => {
                return Err(undone(Why::Failed(reason), &taken, pads));
            }
            Some(Err(Untaken::Missing(error))) => {
                warn!(error, "a setup starts without a pad");
                None
            }
            None => None,
        };
        let (pad, token) = pad.unzip();
        taken.push((pad.is_some(), token.flatten()));
        pads.push(pad);
    }
    let steam = blacklist.configs();
    // A setup with a pad of a Moonshine stream makes its virtual pads for
    // that stream.
    let stream = nodes
        .iter()
        .flatten()
        .find_map(|wanted| Stream::of_pad(&wanted.node))
        .or_else(|| {
            let user = own_user()?;
            named.iter().find_map(|id| Stream::of_named(id, user))
        });
    let mut sinks = Vec::new();
    for sink in &plan.sinks {
        // Nor does one stopped as it makes its virtual pads, each of which
        // can wait on the kernel: what it made is dropped here.
        if asking.1.has_ended() {
            return Err(undone(Why::Stopped, &taken, pads));
        }
        let made = caught(
            "making a virtual pad",
            || make_sink(setup, sink, dualsense, &steam, stream.as_ref()),
            || Err(std::io::Error::other("making it panicked")),
        );
        match made {
            Ok(made) => sinks.push(made),
            Err(error) => {
                // Nothing of a start that fails is left.
                let reason = format!(
                    "making the virtual pad `{}` ({}): {error}",
                    sink.name,
                    sink.identity.as_str()
                );
                return Err(undone(Why::Failed(reason), &taken, pads));
            }
        }
    }
    if asking.1.has_ended() {
        return Err(undone(Why::Stopped, &taken, pads));
    }
    let presents: Vec<(u16, u16)> = sinks.iter().map(|sink| sink.identity().model()).collect();
    let listed: Vec<Option<String>> = pads
        .iter()
        .zip(&taken)
        .zip(nodes)
        .map(|((pad, (_, token)), node)| {
            let node = node.as_ref().map(|wanted| wanted.node.as_path());
            listing(pad.as_ref()?, node, *token, hide, &presents)
        })
        .collect();
    // Written here, not once the reactor has the setup, so that whoever
    // asked for the start is answered with Steam's files as they will be.
    blacklist.set(
        &listing_key(setup, id),
        listed.iter().flatten().cloned().collect(),
    );
    let nodes = sinks
        .iter()
        .map(|sink| sink.event_node().to_path_buf())
        .collect();
    Ok(Made {
        setup: Box::new(Setup::new(graph, pads, sinks)),
        nodes,
        pads: taken,
        listed,
        presents,
        stream,
    })
}

/// The pad a slot holds hidden, and the hiding service's name for it.
fn hidden_by(slot: &Slot) -> Option<(String, Token)> {
    Some((slot.pad.clone()?, slot.token?))
}

/// Sends `command` to the input thread. A wake that fails is taken for
/// the command sent, as it is: it was queued, and the wake descriptor
/// refuses a write only when its count is at its most, which has the
/// thread woken already.
fn send(input: &InputThread, command: Command) -> Result<(), SendError> {
    match input.send(command) {
        Err(SendError::Wake(error)) => {
            warn!(%error, "the input thread's wake refused a write; the command is queued all the same");
            Ok(())
        }
        sent => sent,
    }
}

fn unknown(name: &str) -> WireError {
    WireError::refusal(
        ErrorCode::UnknownSetup,
        format!("no setup is called {}", name.escape_debug()),
    )
}

impl Reactor {
    /// Notes that `owed` is owed an answer once work comes back.
    pub(crate) fn owe(&mut self, owed: Owed) -> Owing {
        self.owings += 1;
        let owing = Owing(self.owings);
        self.owed.insert(owing, owed);
        owing
    }

    /// Who was owed the answer to `owing`, now that its work is back.
    fn paid(&mut self, owing: Owing) -> Option<Owed> {
        self.owed.remove(&owing)
    }

    /// Answers each caller the reactor holds that the daemon is stopping,
    /// whatever has become of the work it waits on, which is given up.
    pub(crate) async fn answer_as_stopping(&mut self) {
        let mut owed: Vec<Owed> = std::mem::take(&mut self.owed).into_values().collect();
        for entry in self.setups.entries.values_mut() {
            owed.extend(entry.stopping.take().map(Owed::Wait));
            owed.extend(
                entry
                    .taking
                    .take()
                    .map(|taking| Owed::Update(taking.responder)),
            );
        }
        for owed in owed {
            owed.stopping().await;
        }
    }

    /// Drops `thing` where dropping may block: a pad's close can wait on
    /// its driver, and a virtual pad's on the kernel.
    fn drop_off<T: Send + 'static>(&mut self, thing: T) {
        self.show_again(thing, Vec::new());
    }

    /// Sets about showing each of `hidden` again, publishing each as
    /// hidden until it is, before anything is asked: a pad the hiding
    /// service doesn't have hidden for the daemon has nothing to show.
    fn shows(&mut self, hidden: Vec<(String, Token)>) -> Vec<Show> {
        hidden
            .into_iter()
            .filter_map(|(pad, token)| {
                let reading = self.hiding.show(&pad, token)?;
                self.book.showing(&pad);
                Some(Show {
                    pad,
                    reading,
                    rest: None,
                })
            })
            .collect()
    }

    /// Asks each of `shows` of the hiding service, each on a task of its
    /// own, which nothing waits on: one that never ends holds its own pad
    /// alone, until the daemon stops, or more are under way than the most
    /// there may be. Each first waits for its pad's writer, if it is to:
    /// called only once the pad is dropped. A reading hung up meanwhile
    /// asks nothing once that is through.
    fn ask_shows(&mut self, shows: Vec<Show>) {
        for Show { pad, reading, rest } in shows {
            let hiding = Arc::clone(&self.hiding);
            self.work.spawn_blocking(move || {
                let read = || {
                    if let Some(rest) = rest {
                        rest.wait();
                    }
                    hiding.read(reading);
                };
                caught("showing a pad again", read, || ());
                Done::Shown { pad }
            });
        }
    }

    /// Drops `dropped`, then has the hiding service show `shows` again:
    /// in that order, so that nothing of ours still reads a pad as it
    /// comes back.
    fn show_again<T: Send + 'static>(&mut self, dropped: T, shows: Vec<Show>) {
        self.work
            .spawn_blocking(move || Done::Dropped(drop_before(dropped, shows)));
    }

    /// Drops a setup the input thread handed back, then has the hiding
    /// service show the pads it hid: in that order, so that nothing of
    /// ours still reads a pad as it comes back, and each pad is shown once
    /// its writer has left it at rest. Whoever waits for the setup to have
    /// stopped is answered once it is dropped, not once its pads are shown
    /// again, which waits on the writers and the service.
    fn retire(
        &mut self,
        (name, id): (String, SetupId),
        setup: Box<Setup>,
        mut shows: Vec<Show>,
        waiting: Option<Waiting>,
    ) {
        after_rest(
            &mut shows,
            rested_of(setup.pads().iter().flatten().map(|pad| &**pad)),
        );
        let blacklist = Arc::clone(&self.blacklist);
        let restarts = matches!(waiting, Some(Waiting::Update(_)));
        let waiting = waiting.map(|waiting| self.owe(Owed::Wait(waiting)));
        if let (true, Some(owing)) = (restarts, waiting) {
            self.setups.restarting.insert(name.clone(), owing);
        }
        self.work.spawn_blocking(move || {
            let shows = drop_before(setup, shows);
            blacklist.set(&listing_key(&name, id), BTreeSet::new());
            Done::Retired {
                name,
                setup: id,
                waiting,
                shows,
            }
        });
    }

    /// Copies a DualSense that has connected over USB, if none has been
    /// copied yet: a virtual one is then made from the user's own pad's
    /// data and not the shipped. Its raw node is the hiding service's to
    /// open, so without the service nothing is copied.
    pub(crate) fn copy_from(&mut self, found: &Found) {
        let ids = &found.identifiers;
        let usb = 3;
        let is_one = (ids.vendor, ids.product) == ctrlassist_device::Identity::DualSense.model()
            && ids.bus == usb
            && !found.is_own_output();
        let wanted = is_one && self.copied.dualsense().is_none();
        if !wanted {
            return;
        }
        if self.copying {
            // One at a time; this one is tried if that one can't be.
            return self.candidates.push(found.clone());
        }
        self.copying = true;
        let node = found.node.clone();
        let hiding = Arc::clone(&self.hiding);
        let handed = self.book.handed();
        self.work.spawn_blocking(move || {
            let copy = || {
                let raw = open(&node, &handed)
                    .ok()
                    .and_then(|pad| hiding.raw(pad.as_fd()));
                raw.and_then(|raw| {
                    DualSenseData::read(raw.as_fd())
                        .inspect_err(|error| warn!(node = %node.display(), %error, "a connected DualSense couldn't be copied"))
                        .ok()
                })
            };
            Done::Copied(caught("copying a DualSense", copy, || None))
        });
    }

    /// Works out again whether a setup's profile, as kept now, is the
    /// one it runs, and says so if that changed: for when a profile is
    /// put, deleted or read again.
    pub(crate) async fn profile_changed(&mut self, name: &str) {
        let kept = self.profiles.profile(name).map(|profile| profile.toml);
        let Some(entry) = self.setups.entries.get_mut(name) else {
            return;
        };
        let stale = kept.as_deref() != Some(entry.toml.as_str());
        // Why, where nothing has said: the profile is gone, or kept
        // short of its pads, which a running setup can't become.
        let short = self
            .profiles
            .profile(name)
            .is_some_and(|profile| !profile.unset.is_empty());
        let untaken = match (stale, &kept) {
            (false, _) => None,
            (true, None) => Some("its profile is no longer kept".to_string()),
            (true, Some(_)) if short => Some("its profile is kept short of its pads".to_string()),
            (true, Some(_)) => entry.untaken.clone(),
        };
        if entry.stale != stale || entry.untaken != untaken {
            entry.stale = stale;
            entry.untaken = untaken;
            self.publish_setup(name).await;
        }
    }

    /// Says which of the setup `name`'s pads and virtual pads a client can
    /// watch now: each pad the input thread holds for it, by the pad's
    /// id, and each virtual pad, by its name as `identify` takes it. None
    /// before the input thread has the setup or once it has failed; and
    /// no pad while the input thread is taking a graph that numbers them
    /// anew, until it has said so.
    fn mirror_setup(&self, name: &str) {
        let mirrored = self.setups.entries.get(name).and_then(|entry| {
            let views = entry.views.as_ref()?;
            if !matches!(entry.phase, Phase::Running | Phase::Held) {
                return None;
            }
            let renumbering = entry.taking.as_ref().is_some_and(|taking| taking.sent);
            let pads = entry.slots.iter().enumerate().filter_map(|(source, slot)| {
                let pad = slot.pad.as_ref().filter(|_| slot.present && !renumbering)?;
                Some((keys::mirror(&keys::pad_id(pad)), Of::Source(source)))
            });
            let sinks = entry.sinks.iter().enumerate().map(|(sink, made)| {
                let id = rpc::virtual_pad(name, &made.name);
                (keys::mirror(&keys::pad_id(&id)), Of::Sink(sink))
            });
            Some(Mirrored {
                id: entry.id,
                views: Arc::clone(views),
                keys: pads.chain(sinks).collect(),
            })
        });
        self.mirrors.set(name, mirrored);
    }

    async fn publish_setup(&mut self, name: &str) {
        self.mirror_setup(name);
        self.want_audio();
        let outcome = match self.setups.setup(name) {
            Some(setup) => self.publish(keys::setup(name), &setup).await,
            None => {
                self.unpublish(&keys::setup(name)).await;
                Ok(())
            }
        };
        if let Err(error) = outcome {
            warn!(setup = name, %error, "publishing a setup's state failed");
        }
        // Whether a Steam Controller can be rumbled follows whether the
        // setup reads it, which is what changed if anything did.
        let steam: Vec<String> = self
            .setups
            .entries
            .get(name)
            .into_iter()
            .flat_map(|entry| entry.slots.iter().filter_map(|slot| slot.pad.clone()))
            .filter(|pad| self.book.is_steam_controller(pad))
            .collect();
        for pad in steam {
            self.publish_pad_logged(&pad).await;
        }
    }

    /// Asks each audio thread for what the setups want of it now, where
    /// that is another thing than it was last asked: the user's own, and
    /// one for each stream's session's PipeWire a setup wants, started as
    /// it is first wanted and ended once it no longer is.
    pub(crate) fn want_audio(&mut self) {
        let Placed {
            mut own,
            mut streams,
        } = self.setups.audio(&self.book, self.streams.sound());
        {
            let feeds = self.hiding.feeds.lock();
            let feeds = feeds.unwrap_or_else(std::sync::PoisonError::into_inner);
            // A feed is kept past the pad it was taken from: one is fed now
            // where a running setup has the pad, hidden, or a stream's,
            // which is never hidden and whose raw node its host handed over.
            let fed = |wanted: &mut audio::Wanted| {
                wanted.feeds = (feeds.iter())
                    .filter(|(pad, _)| {
                        wanted.pads.get(*pad).is_some_and(|node| {
                            self.book.hidden(pad) || Stream::of_pad(node).is_some()
                        })
                    })
                    .map(|(pad, feed)| (pad.clone(), feed.clone()))
                    .collect();
            };
            fed(&mut own);
            streams.values_mut().for_each(fed);
        }
        if own != self.sounds {
            if let Some(audio) = &self.audio {
                audio.want(own.clone());
            }
            self.sounds = own;
        }
        let ended: Vec<PathBuf> = (self.stream_sounds.keys())
            .filter(|server| !streams.contains_key(*server))
            .cloned()
            .collect();
        for server in ended {
            if let Some((thread, _)) = self.stream_sounds.remove(&server) {
                // Ending it waits for its thread, which lets PipeWire go.
                tokio::task::spawn_blocking(move || drop(thread));
            }
            self.heard_audio.remove(&Some(server));
        }
        for (server, wanted) in streams {
            if let Some((thread, last)) = self.stream_sounds.get_mut(&server) {
                if *last != wanted {
                    thread.want(wanted.clone());
                    *last = wanted;
                }
                continue;
            }
            let Some(seen) = self.audio_seen.clone() else {
                continue;
            };
            match audio::AudioThread::for_stream(server.clone(), seen) {
                Ok(thread) => {
                    thread.want(wanted.clone());
                    self.stream_sounds.insert(server, (thread, wanted));
                }
                Err(error) => {
                    warn!(server = %server.display(), %error, "no audio thread could be started for a stream's session");
                }
            }
        }
    }

    /// An audio thread said how the audio is, the user's own by `from`
    /// none and a stream's session's by its socket: the daemon's state says
    /// it on where any is, and each setup which of its pads have no sound
    /// card in any. What a thread since ended said is past.
    pub(crate) async fn audio_said(&mut self, from: Option<PathBuf>, said: audio::Said) {
        if let Some(server) = &from
            && !self.stream_sounds.contains_key(server)
        {
            return;
        }
        self.heard_audio.insert(from, said);
        let (state, cards) = heard(&self.heard_audio);
        self.publish_audio(state).await;
        if self.setups.cards == cards {
            return;
        }
        self.setups.cards = cards;
        let sounding: Vec<String> = self
            .setups
            .entries
            .iter()
            .filter(|(_, entry)| !entry.audio.is_empty())
            .map(|(name, _)| name.clone())
            .collect();
        for name in sounding {
            self.publish_setup(&name).await;
        }
    }

    /// Gives up a setup's pads, and says so. Those it hid are to be shown
    /// again, [set about](Self::shows) before this, so that none is
    /// published as hidden no longer before it is. Returns the pads it
    /// gave up.
    async fn release(&mut self, name: &str) -> Vec<String> {
        let released = self.book.release(name);
        for pad in &released {
            self.publish_pad_logged(pad).await;
        }
        released
    }

    /// Gives up one of a setup's pads, as [`release`](Self::release)
    /// does.
    async fn let_go(&mut self, pad: &str) {
        self.book.let_go(pad);
        self.publish_pad_logged(pad).await;
    }

    /// The profile `toml` checked, each pad it names exactly as the book
    /// knows it: a serial typed in other capitals than its pad's driver
    /// gives it is that pad.
    fn checked(&self, toml: &str) -> Result<Plan, ProfileError> {
        let mut plan = Profile::check(toml)?;
        for source in &mut plan.sources {
            if let PadRef::Exact(id) = &source.pad {
                source.pad = PadRef::Exact(self.book.known_as(id));
            }
        }
        Ok(plan)
    }

    /// Why `plan` can't be run as it asks, if it asks for its pads to be
    /// left to games and one it names is a Steam Controller, connected or
    /// remembered, or any pad of one of its models: reading such a pad
    /// takes it from games. A pad that turns out to be one once it is
    /// connected is refused as it is taken.
    fn left_to_games(&self, plan: &Plan) -> Option<WireError> {
        if plan.hide != HideMode::None {
            return None;
        }
        let source = plan.sources.iter().find(|source| match &source.pad {
            PadRef::Exact(id) => self.book.is_steam_controller(id),
            PadRef::Model(vendor, product) => {
                ctrlassist_device::is_steam_controller_model(*vendor, *product)
            }
        })?;
        Some(WireError::refusal(
            ErrorCode::SetupFailed,
            cant_be_left(&match &source.pad {
                PadRef::Exact(id) => format!("The {}, {id},", source.name),
                PadRef::Model(vendor, product) => {
                    format!("The {}, model:{vendor:04x}:{product:04x},", source.name)
                }
            }),
        ))
    }

    /// Finds a pad for each source of `plan`, as [`binding::bind`] has
    /// it, and notes them as `name`'s. A source that names a pad exactly
    /// has that pad and no other, there or not, and is refused a pad
    /// that another setup uses or another source names; one that names a
    /// model and finds none has a pad to wait for.
    fn bind(&mut self, name: &str, plan: &Plan) -> Result<Vec<Slot>, WireError> {
        let mut exact: Vec<&str> = Vec::new();
        for source in &plan.sources {
            let PadRef::Exact(id) = &source.pad else {
                continue;
            };
            if let Some(user) = self.book.user(id) {
                return Err(WireError::refusal(
                    ErrorCode::PadInUse,
                    format!("{id} is part of the setup {user}"),
                ));
            }
            if exact.contains(&id.as_str()) {
                return Err(twice(&source.name, id));
            }
            exact.push(id);
        }
        let parts: Vec<Part> = plan
            .sources
            .iter()
            .map(|source| Part {
                wanted: &source.pad,
                kept: None,
            })
            .collect();
        let pads: Vec<Option<String>> = binding::bind(&parts, &self.book.candidates())
            .into_iter()
            .map(|pad| pad.map(str::to_string))
            .collect();
        let slots: Vec<Slot> = plan
            .sources
            .iter()
            .zip(pads)
            .map(|(source, pad)| Slot::new(source.name.clone(), source.pad.clone(), pad))
            .collect();
        for slot in &slots {
            if let Some(pad) = &slot.pad {
                self.book.claim(pad, name);
            }
        }
        Ok(slots)
    }

    async fn start(&mut self, name: String, asker: Asker) {
        if self.setups.entries.contains_key(&name) {
            let refusal = WireError::refusal(
                ErrorCode::SetupExists,
                format!("the setup {name} exists already; stop it first"),
            );
            return asker.err(&refusal).await;
        }
        let Some(profile) = self.profiles.profile(&name) else {
            let refusal = WireError::refusal(
                ErrorCode::UnknownProfile,
                format!("no profile is called {}", name.escape_debug()),
            );
            return asker.err(&refusal).await;
        };
        let plan = match self.checked(&profile.toml) {
            Ok(plan) => plan,
            Err(problem) => {
                let refusal = WireError::refusal(ErrorCode::InvalidProfile, problem.to_string());
                return asker.err(&refusal).await;
            }
        };
        if let Some(refusal) = self.left_to_games(&plan) {
            return asker.err(&refusal).await;
        }
        let slots = match self.bind(&name, &plan) {
            Ok(slots) => slots,
            Err(refusal) => return asker.err(&refusal).await,
        };
        let nodes: Vec<Option<Wanted>> = slots
            .iter()
            .map(|slot| {
                let pad = slot.pad.as_deref()?;
                Some(Wanted {
                    id: pad.to_string(),
                    node: self.book.node(pad)?.to_path_buf(),
                    handed: self.book.handed(),
                })
            })
            .collect();
        let pads: Vec<String> = slots.iter().filter_map(|slot| slot.pad.clone()).collect();
        self.setups.started += 1;
        let errand = Arc::new(Errand::default());
        let id = SetupId(self.setups.started);
        let entry = Entry {
            id,
            phase: Phase::Starting,
            reason: None,
            slots,
            haptics: plan.sinks.iter().map(|sink| sink.haptics_source).collect(),
            sinks: plan
                .sinks
                .iter()
                .map(|sink| payload::SetupSink {
                    battery: None,
                    name: sink.name.clone(),
                    identity: sink.identity.as_str().to_string(),
                    bluetooth: sink.bluetooth,
                    node: None,
                    speakers: Vec::new(),
                    microphones: Vec::new(),
                    haptics: Vec::new(),
                })
                .collect(),
            selected: vec![None; plan.nodes.len()],
            nodes: choosers(&plan),
            audio: audio_nodes(&plan),
            stopping: None,
            taking: None,
            toml: profile.toml,
            stale: false,
            untaken: None,
            hide: plan.hide,
            presents: Vec::new(),
            retiring: false,
            views: None,
            errand: Arc::clone(&errand),
            stream: None,
        };
        if !entry.audio.is_empty() {
            self.setups.sounding += 1;
        }
        self.setups.entries.insert(name.clone(), entry);
        self.publish_setup(&name).await;
        for pad in pads {
            self.publish_pad_logged(&pad).await;
        }
        let asker = self.owe(Owed::Start(asker));
        let database = Arc::clone(&self.database);
        let hiding = Arc::clone(&self.hiding);
        let dualsense = (
            self.copied.path().to_path_buf(),
            self.copied.dualsense_or_shipped(),
        );
        let blacklist = Arc::clone(&self.blacklist);
        let holds = self.holds.clone();
        self.work.spawn_blocking(move || {
            let outcome = caught(
                "starting a setup",
                || {
                    let asking = ((&*hiding, &errand), &holds);
                    make(
                        plan,
                        (&name, id),
                        &nodes,
                        &database,
                        asking,
                        &dualsense,
                        &blacklist,
                    )
                },
                || Err(Unmade::new("starting it panicked")),
            );
            Done::Started {
                outcome,
                name,
                asker,
            }
        });
    }

    async fn started(&mut self, name: String, outcome: Result<Made, Unmade>, asker: Asker) {
        let Some(entry) = self.setups.entries.get_mut(&name) else {
            // Nothing removes a setup that is starting.
            return asker.err(&WireError::internal("the setup is gone")).await;
        };
        // Asked to stop as it started: what it made is let go, not run.
        let stopped = entry.stopping.is_some();
        let sent = outcome.map_err(|unmade| (unmade, None)).and_then(|made| {
            let Made {
                setup,
                nodes,
                pads,
                listed,
                presents,
                stream,
            } = made;
            let tokens = pads.iter().map(|(_, token)| *token).collect();
            if stopped {
                let unmade = Unmade {
                    why: Why::Stopped,
                    tokens,
                    rested: rested_of(setup.pads().iter().flatten().map(|pad| &**pad)),
                };
                return Err((unmade, Some(Box::new(setup) as Box<dyn Send>)));
            }
            let views = setup.views();
            match send(&self.input, Command::Start(entry.id, setup)) {
                Ok(()) => Ok((nodes, pads, listed, presents, views, stream)),
                Err(error) => {
                    let reason = format!("the input thread didn't take it: {error}");
                    let (command, rested) = match error {
                        SendError::Full(command) | SendError::Stopped(command) => {
                            let rested = rested_in(&command);
                            (Some(Box::new(command) as Box<dyn Send>), rested)
                        }
                        _ => (None, Vec::new()),
                    };
                    let unmade = Unmade {
                        why: Why::Failed(reason),
                        tokens,
                        rested,
                    };
                    Err((unmade, command))
                }
            }
        });
        match sent {
            Ok((nodes, pads, listed, presents, views, stream)) => {
                entry.views = Some(views);
                entry.stream = stream;
                let mut hidden = Vec::new();
                let taken = pads.into_iter().zip(listed);
                for (slot, ((present, token), listed)) in entry.slots.iter_mut().zip(taken) {
                    slot.present = present;
                    slot.token = token;
                    slot.listed = listed;
                    if let (Some(pad), Some(_)) = (&slot.pad, token) {
                        hidden.push(pad.clone());
                    }
                }
                entry.presents = presents;
                for (sink, node) in entry.sinks.iter_mut().zip(nodes) {
                    sink.node = Some(node.display().to_string());
                }
                entry.settle();
                let sources = entry.slots.len();
                let start = entry.id;
                info!(
                    setup = name,
                    phase = entry.phase.as_str(),
                    "a setup started"
                );
                for pad in hidden {
                    self.book.set_hidden(&pad, true);
                    self.publish_pad_logged(&pad).await;
                }
                self.fill(&name).await;
                self.publish_setup(&name).await;
                self.read_batteries(&name).await;
                asker.ok(start).await;
                // A pad may have connected while it started, and one it
                // has may have been in the middle of connecting: each is
                // taken now.
                for source in 0..sources {
                    self.bring_back(&name, source);
                }
                // A change kept while it started is owed.
                self.profile_changed(&name).await;
                self.retake(&name).await;
            }
            Err((
                Unmade {
                    why,
                    tokens,
                    rested,
                },
                leftover,
            )) => {
                // A start that fails leaves nothing behind.
                let entry = self.setups.entries.remove(&name);
                let mut shown = Vec::new();
                for (source, slot) in entry
                    .iter()
                    .flat_map(|entry| entry.slots.iter().enumerate())
                {
                    let token = tokens.get(source).copied().flatten();
                    let (Some(pad), Some(token)) = (&slot.pad, token) else {
                        continue;
                    };
                    shown.push((pad.clone(), token));
                }
                // Shown again, each published as hidden until it is, set
                // about before it is let go below. Each once its writer has
                // left it at rest: dropped by the start's work already, or
                // with what is left over here.
                let mut shows = self.shows(shown);
                after_rest(&mut shows, rested);
                self.release(&name).await;
                self.publish_setup(&name).await;
                // A stop asked as it started is answered once what it
                // made is let go, as any stop is.
                let (setup, waiting) =
                    entry.map_or((SetupId(0), None), |entry| (entry.id, entry.stopping));
                let waiting = waiting.map(|waiting| self.owe(Owed::Wait(waiting)));
                let blacklist = Arc::clone(&self.blacklist);
                let stopped = name.clone();
                self.work.spawn_blocking(move || {
                    let shows = drop_before(leftover, shows);
                    let key = listing_key(&stopped, setup);
                    blacklist.set(&key, BTreeSet::new());
                    Done::Retired {
                        name: stopped,
                        setup,
                        waiting,
                        shows,
                    }
                });
                match why {
                    Why::Stopped => {
                        info!(setup = name, "a setup was stopped as it started");
                        asker.stopped(&name).await;
                    }
                    Why::Failed(reason) => {
                        warn!(setup = name, reason, "a setup couldn't start");
                        let refusal = WireError::refusal(ErrorCode::SetupFailed, reason);
                        asker.err(&refusal).await;
                    }
                }
            }
        }
    }

    /// Clears away a failed setup, and anything the book still notes as
    /// its own.
    async fn clear_failed(&mut self, name: &str) {
        self.setups.entries.remove(name);
        self.release(name).await;
        self.publish_setup(name).await;
    }

    /// Gives each of a setup's sources still without a pad one that fits
    /// and is free, as a start does, and notes as the setup's each pad it
    /// names that has come to be known since: for a setup that has just
    /// started, which pads that connected meanwhile were left to.
    async fn fill(&mut self, name: &str) {
        let Some(entry) = self.setups.entries.get_mut(name) else {
            return;
        };
        let mut claimed = Vec::new();
        let named = named_by(&entry.slots);
        for slot in &mut entry.slots {
            if slot.pad.is_none() {
                slot.pad = binding::fitting(&slot.wanted, &self.book.candidates())
                    .into_iter()
                    .find(|id| !named.iter().any(|named| named == id))
                    .map(ToString::to_string);
            }
            if let Some(pad) = &slot.pad
                && self.book.user(pad).is_none()
            {
                self.book.claim(pad, name);
                claimed.push(pad.clone());
            }
        }
        for pad in claimed {
            self.publish_pad_logged(&pad).await;
        }
    }

    async fn stop(&mut self, name: String, responder: Responder<setup::Stop>) {
        let Some(entry) = self.setups.entries.get_mut(&name) else {
            // An update stopped it to start it again, and what it made is
            // being dropped: the stop takes the update's place, so nothing
            // is started once it is.
            let restart = self
                .setups
                .restarting
                .remove(&name)
                .and_then(|owing| self.owed.get_mut(&owing));
            return match restart {
                Some(owed @ Owed::Wait(Waiting::Update(_))) => {
                    let restart = std::mem::replace(owed, Owed::Wait(Waiting::Stop(responder)));
                    if let Owed::Wait(Waiting::Update(updating)) = restart {
                        updating.stopped(&name).await;
                    }
                }
                _ => responder.err(&unknown(&name)).await,
            };
        };
        match entry.phase {
            // An update is stopping it to start it again: the stop takes
            // the update's place, so the setup is stopped and stays so,
            // and the stop is answered once what it made is dropped.
            _ if matches!(entry.stopping, Some(Waiting::Update(_))) => {
                let restart = entry.stopping.replace(Waiting::Stop(responder));
                if let Some(Waiting::Update(updating)) = restart {
                    updating.stopped(&name).await;
                }
            }
            // The input thread handed it back when it failed; the stop is
            // answered once what it made is dropped.
            Phase::Failed if entry.stopping.is_none() && entry.retiring => {
                entry.stopping = Some(Waiting::Stop(responder));
            }
            Phase::Failed if entry.stopping.is_none() => {
                self.clear_failed(&name).await;
                responder.ok(&rpc::Ack {}).await;
            }
            // What it asks of the hiding service ends now, and it is
            // answered once what it took is let go, its pads being shown
            // again by then, whatever the service has yet to say.
            Phase::Starting if entry.stopping.is_none() => {
                self.hiding.end(&entry.errand);
                entry.stopping = Some(Waiting::Stop(responder));
            }
            Phase::Running | Phase::Held if entry.stopping.is_none() => {
                match send(&self.input, Command::Stop(entry.id)) {
                    Ok(()) => {
                        // A pad being taken back, or for a change, is
                        // given up.
                        self.hiding.end(&entry.errand);
                        entry.stopping = Some(Waiting::Stop(responder));
                    }
                    Err(error) => {
                        let refusal = WireError::internal(format!(
                            "the input thread didn't take the request: {error}"
                        ));
                        responder.err(&refusal).await;
                    }
                }
            }
            _ => {
                let refusal = WireError::refusal(
                    ErrorCode::SetupBusy,
                    format!("the setup {name} is stopping; ask again once it has"),
                );
                responder.err(&refusal).await;
            }
        }
    }

    /// Has the setup `name` take up its profile as it is kept now. A
    /// profile of the same pads and virtual pads is taken as the setup
    /// runs: the input thread is handed its graph. Any other means
    /// stopping the setup and starting it again.
    async fn update(&mut self, name: String, responder: Updating) {
        if !self.setups.entries.contains_key(&name) {
            return responder.err(&unknown(&name)).await;
        }
        // What is kept now must be right before what runs is given up.
        let kept = self.profiles.profile(&name).map(|profile| profile.toml);
        let toml = kept.clone().unwrap_or_default();
        let plan = match kept.map(|toml| self.checked(&toml)) {
            None => {
                let refusal = WireError::refusal(
                    ErrorCode::UnknownProfile,
                    format!("the profile {name} is no longer kept; the setup runs it as it was"),
                );
                return self.refuse_update(&name, responder, &refusal).await;
            }
            Some(Err(problem)) => {
                let refusal = WireError::refusal(ErrorCode::InvalidProfile, problem.to_string());
                return self.refuse_update(&name, responder, &refusal).await;
            }
            Some(Ok(plan)) => plan,
        };
        if let Some(refusal) = self.left_to_games(&plan) {
            return self.refuse_update(&name, responder, &refusal).await;
        }
        let Some(entry) = self.setups.entries.get_mut(&name) else {
            return responder.err(&unknown(&name)).await;
        };
        // Its pads are taken one way for as long as it runs: another
        // way is another start.
        let takes = matches!(entry.phase, Phase::Running | Phase::Held)
            && entry.has_the_virtual_pads_of(&plan)
            && entry.hide == plan.hide;
        // The pads it would have, which a restart finds for itself.
        let bound = takes.then(|| rebind(&self.book, &name, &entry.slots, &plan));
        let bound = match bound.transpose() {
            Ok(bound) => bound,
            Err(refusal) => return self.refuse_update(&name, responder, &refusal).await,
        };
        // Nor do its virtual pads serve pads of another user's stream, of
        // a stream where they were made for none, or of none where they
        // were made for one: a start makes them for what its pads are of.
        let bound = bound.filter(|(slots, _)| {
            let pads = slots.iter().filter_map(|slot| slot.pad.as_deref());
            serves(entry.stream.as_ref(), stream_of(&self.book, pads).as_ref())
        });
        let free = entry.stopping.is_none() && entry.taking.is_none();
        match (entry.phase, bound) {
            // Nothing runs: it is cleared away and started afresh, once
            // what it made is dropped.
            (Phase::Failed, _) if free && entry.retiring => {
                entry.stopping = Some(Waiting::Update(responder));
            }
            (Phase::Failed, _) if free => {
                self.clear_failed(&name).await;
                self.start(name, Asker::Update(responder)).await;
            }
            (Phase::Running | Phase::Held, Some((slots, keep))) if free => {
                let nodes = choosers(&plan);
                let audio = audio_nodes(&plan);
                let sinks = plan.sinks.iter().map(|sink| sink.name.clone()).collect();
                let graph = match Graph::build(plan.graph) {
                    Ok(graph) => graph,
                    Err(error) => {
                        let refusal =
                            WireError::internal(format!("the graph didn't build: {error}"));
                        return self.refuse_update(&name, responder, &refusal).await;
                    }
                };
                // The pads it brings are its own from here, so that
                // nothing else takes them meanwhile.
                let mut brings = Vec::new();
                let fresh: Vec<Option<Wanted>> = slots
                    .iter()
                    .zip(&keep)
                    .map(|(slot, keep)| {
                        let pad = slot.pad.as_deref().filter(|_| keep.is_none())?;
                        brings.push(pad.to_string());
                        Some(Wanted {
                            id: pad.to_string(),
                            node: self.book.node(pad)?.to_path_buf(),
                            handed: self.book.handed(),
                        })
                    })
                    .collect();
                for pad in &brings {
                    self.book.claim(pad, &name);
                }
                let (setup, errand) = (entry.id, Arc::clone(&entry.errand));
                entry.taking = Some(Taking {
                    responder,
                    toml,
                    slots,
                    keep,
                    sinks,
                    nodes,
                    audio,
                    sent: false,
                });
                for pad in &brings {
                    self.publish_pad_logged(pad).await;
                }
                let ids = fresh
                    .iter()
                    .map(|wanted| Some(wanted.as_ref()?.id.clone()))
                    .collect();
                if fresh.iter().all(Option::is_none) {
                    let none = fresh.iter().map(|_| None).collect();
                    return self.send_graph((name, setup), graph, ids, none).await;
                }
                let hide = plan.hide;
                let database = Arc::clone(&self.database);
                let hiding = Arc::clone(&self.hiding);
                let holds = self.holds.clone();
                self.work.spawn_blocking(move || {
                    // A pad there that can't be taken as the profile asks
                    // is a change not made, and no more are taken for it.
                    let mut refused = None;
                    let mut pads = Vec::with_capacity(fresh.len());
                    for wanted in &fresh {
                        let taken = wanted.as_ref().filter(|_| refused.is_none()).map(|wanted| {
                            caught(
                                "taking a pad",
                                || take(wanted, &database, ((&hiding, &errand), &holds), hide),
                                || Err(Untaken::Missing("taking it panicked".to_string())),
                            )
                        });
                        pads.push(match taken {
                            Some(Ok(pad)) => Some(pad),
                            Some(Err(Untaken::Refused(why))) => {
                                refused = Some(why);
                                None
                            }
                            Some(Err(Untaken::Missing(error))) => {
                                warn!(error, "a setup changes without a pad");
                                None
                            }
                            None => None,
                        });
                    }
                    Done::Retaken {
                        name,
                        setup,
                        graph: Box::new(graph),
                        ids,
                        pads,
                        refused,
                    }
                });
            }
            (Phase::Running | Phase::Held, None) if free => {
                match send(&self.input, Command::Stop(entry.id)) {
                    Ok(()) => {
                        self.hiding.end(&entry.errand);
                        entry.stopping = Some(Waiting::Update(responder));
                    }
                    Err(error) => {
                        let refusal = WireError::internal(format!(
                            "the input thread didn't take the request: {error}"
                        ));
                        responder.err(&refusal).await;
                    }
                }
            }
            // It is on its way to something else, and says to what: an
            // update asked while an earlier one is taken up isn't told
            // that the setup is stopping.
            _ => {
                let doing = match (&entry.stopping, &entry.taking) {
                    (Some(Waiting::Stop(_)), _) => "is stopping",
                    (Some(Waiting::Update(_)), _) => "is restarting for an earlier change",
                    (None, Some(_)) => "is taking an earlier change",
                    (None, None) => "is starting",
                };
                // Nothing is refused for when it was asked: the change is
                // owed, taken once the setup has done what it is on its
                // way to, and said of the setup meanwhile.
                let why = format!("it {doing}, and takes the change once it has");
                self.behind(&name, Some(why)).await;
                responder.owed().await;
            }
        }
    }

    /// Refuses the setup `name` its profile as it is kept now: the
    /// setup says why it runs another text than is kept.
    async fn refuse_update(&mut self, name: &str, responder: Updating, refusal: &WireError) {
        self.behind(name, Some(refusal.message.clone())).await;
        responder.err(refusal).await;
    }

    /// Notes why the setup `name` runs another text than is kept, and
    /// says so if that is news.
    async fn behind(&mut self, name: &str, why: Option<String>) {
        let Some(entry) = self.setups.entries.get_mut(name) else {
            return;
        };
        if entry.untaken != why {
            entry.untaken = why;
            self.publish_setup(name).await;
        }
    }

    /// Has the setup `name` take up the profile as it is kept now, if it
    /// runs another text and the kept one is whole: for when it has done
    /// what it was on its way to, and when a pad has come, or another
    /// setup has let one go, that it may have been refused for the want
    /// of.
    pub(crate) async fn retake(&mut self, name: &str) {
        let stale = self
            .setups
            .entries
            .get(name)
            .is_some_and(|entry| entry.stale);
        let whole = self
            .profiles
            .profile(name)
            .is_some_and(|profile| profile.unset.is_empty());
        if stale && whole {
            self.update(name.to_string(), Updating::Owed).await;
        }
    }

    /// The same of every setup, as a pad comes or a setup is gone.
    pub(crate) async fn retake_all(&mut self) {
        let names: Vec<String> = self.setups.entries.keys().cloned().collect();
        for name in names {
            self.retake(&name).await;
        }
    }

    /// Brings the running setups among `names` up to their profiles as
    /// a reload found them, and says which it set about. One whose
    /// profile is now wrong, or that is busy, stays as it runs, and the
    /// log says why.
    pub(crate) async fn update_reloaded(&mut self, names: &[String]) -> Vec<String> {
        let mut updating = Vec::new();
        for name in names {
            if !self.setups.entries.contains_key(name) {
                continue;
            }
            updating.push(name.clone());
            self.update(name.clone(), Updating::Reload).await;
        }
        updating
    }

    /// Has the setup running the profile `name`, if one does, take up the
    /// profile just kept, and answers the put with what came of it. A
    /// profile kept short of its pads is not set up, which a running
    /// setup can't become: it goes on as it was, and the put says
    /// nothing of it.
    pub(crate) async fn update_put(&mut self, name: &str, responder: Responder<profile::Put>) {
        let whole = self
            .profiles
            .profile(name)
            .is_some_and(|profile| profile.unset.is_empty());
        if !(whole && self.setups.entries.contains_key(name)) {
            return responder.ok(&rpc::PutReport::default()).await;
        }
        self.update(name.to_string(), Updating::Put(responder))
            .await;
    }

    /// Hands the input thread the graph of a change the setup's start
    /// `setup` is taking, with the pads it brings, now that they are open.
    async fn send_graph(
        &mut self,
        (name, setup): (String, SetupId),
        graph: Graph,
        ids: Vec<Option<String>>,
        pads: Vec<Option<(Pad, Option<Token>)>>,
    ) {
        let ready = self.setups.entries.get_mut(&name).and_then(|entry| {
            let Entry {
                id,
                phase,
                stopping,
                nodes,
                taking,
                hide,
                presents,
                ..
            } = entry;
            let taking = taking.as_mut().filter(|taking| !taking.sent)?;
            let runs = matches!(phase, Phase::Running | Phase::Held) && stopping.is_none();
            (runs && *id == setup).then_some((&*nodes, *hide, &*presents, taking))
        });
        let Some((nodes, hide, presents, taking)) = ready else {
            // It stopped or failed while the pads were being opened, and
            // may run again by now as another start.
            let hidden = pads
                .iter()
                .zip(ids)
                .filter_map(|(pad, id)| Some((id?, pad.as_ref()?.1?)))
                .collect();
            let refusal = WireError::refusal(
                ErrorCode::SetupBusy,
                format!("the setup {name} is stopping; the change wasn't made"),
            );
            let rested = rested_of(pads.iter().flatten().map(|(pad, _)| pad));
            return self
                .abandon((&name, setup), (pads, rested), hidden, &refusal)
                .await;
        };
        let mut places = Vec::with_capacity(pads.len());
        for ((slot, keep), pad) in taking.slots.iter_mut().zip(&taking.keep).zip(pads) {
            places.push(match keep {
                Some(kept) => Place::Keep(SourceId(*kept)),
                None => {
                    let (pad, token) = pad.unzip();
                    slot.present = pad.is_some();
                    slot.token = token.flatten();
                    let node = slot.pad.as_deref().and_then(|id| self.book.node(id));
                    slot.listed = pad
                        .as_ref()
                        .and_then(|pad| listing(pad, node, slot.token, hide, presents));
                    Place::Take(pad.map(Box::new))
                }
            });
        }
        let graph = Box::new(NewGraph::new(graph, carry(nodes, &taking.nodes), places));
        match send(&self.input, Command::NewGraph { setup, graph }) {
            Ok(()) => {
                taking.sent = true;
                self.mirror_setup(&name);
            }
            Err(error) => {
                let refusal = WireError::internal(format!(
                    "the input thread didn't take the request: {error}"
                ));
                let command = match error {
                    SendError::Full(command) | SendError::Stopped(command) => Some(command),
                    _ => None,
                };
                let rested = command.as_ref().map(rested_in).unwrap_or_default();
                self.abandon((&name, setup), (command, rested), Vec::new(), &refusal)
                    .await;
            }
        }
    }

    /// Gives up a change the setup `name`'s start `setup` was taking.
    /// `brought` holds the pads it brought, which are let go and then
    /// shown again, with any named in `hidden`, each once its writer has
    /// left it at rest as `rested` says; whoever asked for the change is
    /// told why it wasn't made. Another start of the name is left be.
    async fn abandon<T: Send + 'static>(
        &mut self,
        (name, setup): (&str, SetupId),
        (brought, rested): (T, Vec<(String, Rested)>),
        mut hidden: Vec<(String, Token)>,
        refusal: &WireError,
    ) {
        let taking = self
            .setups
            .entries
            .get_mut(name)
            .filter(|entry| entry.id == setup)
            .and_then(|entry| entry.taking.take());
        let mut freed = Vec::new();
        if let Some(taking) = &taking {
            for slot in taking.fresh() {
                if let (Some(pad), Some(token)) = (&slot.pad, slot.token) {
                    hidden.push((pad.clone(), token));
                }
            }
            freed = taking.fresh().filter_map(|slot| slot.pad.clone()).collect();
        }
        // Hidden as it was brought, or for no setup since the setup let
        // its pads go as it stopped: shown again, as it is let go.
        let mut shows = self.shows(hidden);
        after_rest(&mut shows, rested);
        for pad in freed {
            self.let_go(&pad).await;
        }
        if let Some(taking) = taking {
            // The setup says why it runs what it had, as it does of a
            // change refused before any pad was opened.
            self.refuse_update(name, taking.responder, refusal).await;
        }
        self.show_again(brought, shows);
    }

    /// The input thread has a setup's new graph: the setup is now what
    /// the change made it. The pads the new graph had no place for come
    /// back in `old`; they are dropped, and the update is answered, and
    /// then they are shown again, which nothing waits on.
    /// Reads again what the kernel says of the battery of each pad the
    /// setup `name` has, as it starts or takes a change: a moment that
    /// happens anyway, for a pad whose driver says nothing when its
    /// battery moves, as the PlayStation driver doesn't before Linux 7.5.
    /// A pad the setup holds by its raw node has no node here, and says
    /// its own. One small file of sysfs for each, kept in memory.
    async fn read_batteries(&mut self, name: &str) {
        let pads: Vec<String> = self
            .setups
            .entries
            .get(name)
            .map(|entry| {
                entry
                    .slots
                    .iter()
                    .filter_map(|slot| slot.pad.clone())
                    .collect()
            })
            .unwrap_or_default();
        for id in pads {
            if self.book.says_its_own_battery(&id) {
                continue;
            }
            let Some(battery) = self
                .book
                .placed_node(&id)
                .map(|(_, syspath)| ctrlassist_device::battery_of(syspath))
            else {
                continue;
            };
            let battery = battery.and_then(crate::hotplug::on_the_wire);
            if self.book.set_battery_of(&id, battery) {
                self.publish_pad_logged(&id).await;
            }
        }
        self.say_battery(name).await;
    }

    /// Has the virtual pads of the setup `name` say the lowest of its
    /// pads' batteries, as they are published now: as it starts or takes
    /// a change, and as the battery of one of its pads moves. A setup
    /// that isn't running has no virtual pad to tell, and the input
    /// thread passes over a setup it doesn't run.
    pub(crate) async fn say_battery(&mut self, name: &str) {
        let Some(entry) = self.setups.entries.get_mut(name) else {
            return;
        };
        let batteries = entry
            .slots
            .iter()
            .filter_map(|slot| slot.pad.as_deref())
            .filter_map(|id| self.book.pad(id)?.battery);
        let lowest = crate::hotplug::lowest(batteries);
        let command = Command::Battery {
            setup: entry.id,
            battery: lowest.and_then(crate::hotplug::off_the_wire),
        };
        // Published as each virtual pad says it: one made through uinput
        // has no battery to say anything of.
        let mut news = false;
        for sink in &mut entry.sinks {
            let says = matches!(sink.identity.as_str(), "dualsense" | "steam-controller");
            let battery = lowest.filter(|_| says);
            news |= sink.battery != battery;
            sink.battery = battery;
        }
        if let Err(error) = send(&self.input, command) {
            tracing::debug!(setup = name, %error, "a setup's battery wasn't said to its virtual pads");
        }
        if news {
            self.publish_setup(name).await;
        }
    }

    async fn took(&mut self, setup: SetupId, old: Box<NewGraph>) {
        let taking = self.setups.name_of(setup).and_then(|name| {
            let entry = self.setups.entries.get_mut(&name)?;
            let taking = entry.taking.take()?;
            Some((name, entry, taking))
        });
        let Some((name, entry, taking)) = taking else {
            return self.drop_off(old);
        };
        let Taking {
            responder,
            toml,
            mut slots,
            keep,
            sinks,
            nodes,
            audio,
            ..
        } = taking;
        let mut hidden = Vec::new();
        let mut changed = Vec::new();
        let named = named_by(&slots);
        for (index, slot) in entry.slots.iter().enumerate() {
            if !keep.contains(&Some(index))
                && let Some(pad) = &slot.pad
            {
                hidden.extend(slot.token.map(|token| (pad.clone(), token)));
                self.book.let_go(pad);
                changed.push(pad.clone());
            }
        }
        for (slot, keep) in slots.iter_mut().zip(&keep) {
            if let Some(has) = keep.and_then(|kept| entry.slots.get(kept)) {
                // What became of a kept pad since the change was asked.
                slot.pad.clone_from(&has.pad);
                slot.present = has.present;
                slot.returning = has.returning;
                slot.token = has.token;
                slot.refused.clone_from(&has.refused);
                slot.listed.clone_from(&has.listed);
                continue;
            }
            // A source still without a pad takes one that came meanwhile.
            if slot.pad.is_none() {
                let came = binding::fitting(&slot.wanted, &self.book.candidates())
                    .into_iter()
                    .find(|id| !named.iter().any(|named| named == id));
                slot.pad = came.map(str::to_string);
                if let Some(pad) = &slot.pad {
                    self.book.claim(pad, &name);
                }
            }
            if let Some(pad) = &slot.pad {
                self.book.set_hidden(pad, slot.token.is_some());
                changed.push(pad.clone());
            }
        }
        let sources = slots.len();
        let start = entry.id;
        entry.slots = slots;
        entry.toml = toml;
        // The text it took is the one kept when the change was asked:
        // its profile may have been put again since, or deleted.
        let kept = self.profiles.profile(&name).map(|profile| profile.toml);
        entry.stale = kept.as_deref() != Some(entry.toml.as_str());
        if !entry.stale {
            entry.untaken = None;
        }
        for (sink, name) in entry.sinks.iter_mut().zip(sinks) {
            sink.name = name;
            // Joined to none until the input thread says of the new graph.
            sink.speakers.clear();
            sink.microphones.clear();
            sink.haptics.clear();
        }
        entry.selected = vec![None; nodes.len()];
        entry.nodes = nodes;
        entry.audio = audio;
        entry.settle();
        if !entry.audio.is_empty() {
            self.setups.sounding += 1;
        }
        info!(
            setup = name,
            phase = entry.phase.as_str(),
            "a setup took its profile as it runs"
        );
        // Shown again as they are let go, so that none is published as
        // hidden no longer before it is, and each once its writer has
        // left it at rest.
        let mut shows = self.shows(hidden);
        after_rest(
            &mut shows,
            rested_of(old.pads().iter().flatten().map(|pad| &**pad)),
        );
        for pad in changed {
            self.publish_pad_logged(&pad).await;
        }
        self.publish_setup(&name).await;
        self.read_batteries(&name).await;
        // Steam is told of the pads the change brought only grabbed, and
        // no longer of those it gave up, before the update is answered.
        let relisting = self.relisting(&name);
        let responder = self.owe(Owed::Update(responder));
        self.work.spawn_blocking(move || {
            let shows = drop_before(old, shows);
            if let Some(blacklist) = relisting {
                blacklist.apply();
            }
            Done::Taken {
                shows,
                responder,
                start,
            }
        });
        // A pad that isn't there may have come while the pads were
        // numbered by the old graph.
        for source in 0..sources {
            self.bring_back(&name, source);
        }
        // A change kept while this one was being taken is owed.
        self.retake(&name).await;
    }

    /// Buzzes a pad that a setup holds at `level`, if one is given, and
    /// blinks its lights if `light` is asked, through the input thread,
    /// which is the only thing that can reach it.
    pub(crate) fn buzz(
        &self,
        setup: &str,
        pad: &str,
        level: Option<Level>,
        light: bool,
        millis: u32,
    ) -> Result<(), WireError> {
        let place = self.setups.entries.get(setup).and_then(|entry| {
            let source = entry
                .slots
                .iter()
                .position(|slot| slot.pad.as_deref() == Some(pad))?;
            // While it takes a change its pads are about to be numbered
            // anew, and a pad it is giving up isn't one to buzz.
            let there = entry.slots[source].present && entry.taking.is_none();
            Some((entry.id, source, there))
        });
        let Some((id, source, true)) = place else {
            return Err(WireError::refusal(
                ErrorCode::PadDisconnected,
                format!("{pad} isn't connected"),
            ));
        };
        let command = Command::Buzz {
            setup: id,
            source: SourceId(source),
            level,
            light,
            millis,
        };
        send(&self.input, command).map_err(|error| {
            WireError::internal(format!("the input thread didn't take the request: {error}"))
        })
    }

    /// Buzzes the pads a running setup's virtual pad sends its rumble to
    /// at `level`, if one is given, and blinks their lights if `light` is
    /// asked, through the input thread: what an `identify` of the virtual
    /// pad does. A setup held for a missing pad buzzes the pads it has.
    pub(crate) fn buzz_sink(
        &self,
        setup: &str,
        sink: usize,
        level: Option<Level>,
        light: bool,
        millis: u32,
    ) -> Result<(), WireError> {
        let running = self.setups.entries.get(setup).filter(|entry| {
            matches!(entry.phase, Phase::Running | Phase::Held) && entry.taking.is_none()
        });
        let Some(entry) = running else {
            return Err(WireError::refusal(
                ErrorCode::PadRefused,
                format!("{setup} isn't running: its virtual pad buzzes nothing now"),
            ));
        };
        let command = Command::BuzzSink {
            setup: entry.id,
            sink: ctrlassist_core::SinkId(sink),
            level,
            light,
            millis,
        };
        send(&self.input, command).map_err(|error| {
            WireError::internal(format!("the input thread didn't take the request: {error}"))
        })
    }

    /// Asks the input thread to have a node select as `request` says.
    fn select(&self, request: &rpc::SelectRequest) -> Result<(), WireError> {
        let entry = self
            .setups
            .entries
            .get(&request.name)
            .ok_or_else(|| unknown(&request.name))?;
        if !matches!(entry.phase, Phase::Running | Phase::Held) {
            return Err(WireError::refusal(
                ErrorCode::SetupBusy,
                format!("the setup {} isn't running", request.name),
            ));
        }
        if entry.taking.is_some() {
            // Its nodes are about to be numbered anew.
            return Err(WireError::refusal(
                ErrorCode::SetupBusy,
                format!(
                    "the setup {} is taking a change; ask again once it has",
                    request.name
                ),
            ));
        }
        let selecting = entry
            .nodes
            .iter()
            .zip(&entry.selected)
            .enumerate()
            .find(|(_, ((name, _), _))| *name == request.node);
        // An audio node that selects is asked the same way, by its name,
        // and chooses between its pads.
        let voice = entry
            .audio
            .iter()
            .enumerate()
            .find(|(_, node)| node.name == request.node && !node.choices.is_empty());
        if let (None | Some((_, (_, None))), Some((audio, node))) = (&selecting, voice) {
            let pads = &node.choices;
            let setup = entry.id;
            let audio = AudioId(audio);
            let command = match &request.choice {
                None => Command::SwitchAudio { setup, audio },
                Some(choice) => {
                    let index = pads
                        .iter()
                        .position(|known| known == choice)
                        .or_else(|| choice.parse().ok().filter(|index| *index < pads.len()))
                        .ok_or_else(|| {
                            WireError::bad_request(format!(
                                "`{}` isn't one of {}'s pads, which are {}",
                                choice.escape_debug(),
                                request.node,
                                pads.join(", ")
                            ))
                        })?;
                    Command::SelectAudio {
                        setup,
                        audio,
                        index,
                    }
                }
            };
            return send(&self.input, command).map_err(|error| {
                WireError::internal(format!("the input thread didn't take the request: {error}"))
            });
        }
        let Some((node, ((_, choices), Some(_)))) = selecting else {
            let those: Vec<&str> = entry
                .nodes
                .iter()
                .zip(&entry.selected)
                .filter(|(_, selected)| selected.is_some())
                .map(|((name, _), _)| name.as_str())
                .chain(
                    entry
                        .audio
                        .iter()
                        .filter(|node| !node.choices.is_empty())
                        .map(|node| node.name.as_str()),
                )
                .collect();
            return Err(WireError::bad_request(if those.is_empty() {
                format!("no node of the setup {} selects", request.name)
            } else {
                format!(
                    "`{}` isn't a node of the setup {} that selects; those are {}",
                    request.node.escape_debug(),
                    request.name,
                    those.join(", ")
                )
            }));
        };
        let setup = entry.id;
        let node = NodeId(node);
        let command = match &request.choice {
            None => Command::Switch { setup, node },
            Some(choice) => {
                let index = choices
                    .iter()
                    .position(|known| known == choice)
                    .or_else(|| choice.parse().ok().filter(|index| *index < choices.len()))
                    .ok_or_else(|| {
                        WireError::bad_request(format!(
                            "`{}` isn't one of {}'s choices, which are {}",
                            choice.escape_debug(),
                            request.node,
                            choices.join(", ")
                        ))
                    })?;
                Command::Select { setup, node, index }
            }
        };
        send(&self.input, command).map_err(|error| {
            WireError::internal(format!("the input thread didn't take the request: {error}"))
        })
    }

    pub(crate) async fn setup_rpc(&mut self, query: Query) {
        match setup::Incoming::receive(query).await {
            Some(((), setup::Incoming::Start(request, responder))) => {
                self.start(request.name, Asker::Client(responder)).await;
            }
            Some(((), setup::Incoming::Stop(request, responder))) => {
                self.stop(request.name, responder).await;
            }
            Some(((), setup::Incoming::Select(request, responder))) => {
                responder
                    .answer(self.select(&request).map(|()| rpc::Ack {}))
                    .await;
            }
            // Refused already, with a typed error.
            None => {}
        }
    }

    /// Whether every pad `plan` names is connected and free, and each of
    /// its virtual pads can be made, so that started now it would run
    /// and not be held or fail.
    fn ready(&self, plan: &Plan) -> bool {
        if plan
            .sinks
            .iter()
            .any(|sink| self.unmakeable.contains(&sink.identity))
        {
            return false;
        }
        // Each pad named exactly has to be there, free, and named once.
        let mut exact: Vec<&str> = Vec::new();
        for id in named_exactly(plan) {
            let free = self.book.node(id).is_some() && self.book.user(id).is_none();
            if !free || exact.contains(&id) || self.closed_now(id) {
                return false;
            }
            exact.push(id);
        }
        // And each source that names a model has to find one, bound as a
        // start binds them, among the pads that are open now.
        let pads: Vec<Candidate> = self
            .book
            .candidates()
            .into_iter()
            .map(|pad| Candidate {
                free: pad.free && !self.closed_now(pad.id),
                ..pad
            })
            .collect();
        let parts: Vec<Part> = plan
            .sources
            .iter()
            .map(|source| Part {
                wanted: &source.pad,
                kept: None,
            })
            .collect();
        binding::bind(&parts, &pads).iter().all(Option::is_some)
    }

    /// Whether the pad `id` is closed to the daemon's user, asked now: a
    /// setup started on it would be held for a pad it can't open. Not
    /// what the book last heard, which a seat changing hands makes stale
    /// with no event to say so.
    fn closed_now(&self, id: &str) -> bool {
        self.book.tells_by_its_node(id)
            && self
                .book
                .node(id)
                .is_some_and(|node| closed_to_us(node, &self.book.handed()))
    }

    /// A seat has changed hands, and with it what the daemon's user may
    /// open and ask of the hiding service: each is asked again.
    pub(crate) async fn seat_changed(&mut self) {
        // uinput and uhid are the seat's too, and so what a virtual pad
        // can be made as: asked first, so a profile isn't started below
        // for virtual pads that can't be made yet, as logind may set
        // their ACLs a moment after the pads'.
        let unmakeable = self.unmakeable.clone();
        if let Err(error) = self.publish_identities().await {
            warn!(%error, "publishing the identities failed");
        }
        self.look_at_closed(true).await;
        self.made_since(&unmakeable).await;
        // The hiding service is the seat's: what it refused this user,
        // as a daemon started before its user was at the seat is, may be
        // granted now.
        self.hiding.seat_changed();
        if self.hiding.mechanism() == payload::Hiding::Service {
            self.hide_wanting();
        } else {
            self.look_for_the_hiding_service();
        }
    }

    /// Starts what the identities that were `unmakeable` and aren't now
    /// let start: a profile that starts by itself waits for its virtual
    /// pads to be makeable as it waits for its pads.
    async fn made_since(&mut self, unmakeable: &[Identity]) {
        let made: Vec<Identity> = unmakeable
            .iter()
            .copied()
            .filter(|identity| !self.unmakeable.contains(identity))
            .collect();
        if !made.is_empty() {
            self.start_what_can_make(&made).await;
        }
    }

    /// Asks again whether pads are closed to the daemon's user: of `every`
    /// connected pad, as when a seat has changed hands, or only of each
    /// that was closed when last asked, as when one may have been handed
    /// over. Each pad of which that is news is published, and one now
    /// open is [taken as connecting](Self::pad_opened).
    pub(crate) async fn look_at_closed(&mut self, every: bool) {
        let asked = if every {
            self.book.nodes()
        } else {
            self.book.closed_nodes()
        };
        for (node, syspath) in asked {
            let closed = closed_to_us(&node, &self.book.handed());
            if let Some(id) = self.book.set_closed(&node, &syspath, closed) {
                if closed {
                    info!(pad = id, "a pad is closed to this user");
                } else {
                    info!(pad = id, "a pad is open to this user");
                }
                self.publish_pad_logged(&id).await;
                if !closed {
                    self.pad_opened(&id).await;
                }
            }
        }
    }

    /// Names each pad the streams asked about as the book does: a host
    /// says a pad's address in the capitals it likes, and the kernel, which
    /// the book has the pad from, in its own.
    fn rename_asked(&mut self) {
        let book = &self.book;
        self.streams.rename(|pad| book.known_as(pad));
    }

    /// Looks, off the reactor, at each pad a stream asked about that the
    /// book doesn't know: by the nodes handed over for it, among the pads
    /// connected now.
    pub(crate) fn look_at_strangers(&mut self) {
        self.rename_asked();
        let book = &self.book;
        let test_pads = self.test_pads;
        for (stream, index, nodes) in self.streams.strangers(|pad| book.node(pad).is_some()) {
            self.work.spawn_blocking(move || {
                let connected = ctrlassist_device::connected().unwrap_or_default();
                Done::Stranger {
                    stream,
                    index,
                    verdict: stranger(&nodes, &connected, test_pads),
                }
            });
        }
    }

    /// Tells each stream which of its pads a setup has,
    /// and names it the virtual pads of the setups that have them. A pad
    /// the book hasn't heard of from udev yet is answered once it has, by
    /// when a profile that starts by itself has taken it.
    pub(crate) fn tell_streams(&mut self) {
        self.rename_asked();
        let (book, entries) = (&self.book, &self.setups.entries);
        let resuming = &self.setups.resuming;
        self.streams.answer(
            // Nothing is said of a pad the daemon can't read yet, its nodes
            // still being handed over: a profile that starts by itself may
            // take it the moment it can. Nor of one a setup let go of to
            // start again, until it has.
            |pad| {
                let restarting = resuming.values().flatten().any(|id| id == pad);
                (!restarting && !book.closed(pad))
                    .then(|| book.node(pad).map(|_| book.user(pad).is_some()))
                    .flatten()
            },
            // A setup being stopped names nothing: its virtual pads are
            // about to go.
            |pads| {
                entries
                    .values()
                    .filter(|entry| entry.stopping.is_none())
                    .filter(|entry| {
                        entry
                            .slots
                            .iter()
                            .any(|slot| slot.pad.as_deref().is_some_and(|pad| pads.contains(&pad)))
                    })
                    .flat_map(|entry| entry.sinks.iter().filter_map(|sink| sink.node.clone()))
                    .collect()
            },
        );
    }

    /// A pad that was closed to the daemon's user is open now: to them it
    /// has just connected. A setup that runs waiting for it takes it, as
    /// one connecting would be taken, and a profile waiting for it may
    /// start. Nobody plugged it in, so a place that refused it before
    /// isn't tried afresh.
    pub(crate) async fn pad_opened(&mut self, id: &str) {
        self.pad_arrived(id, false).await;
        self.start_what_can(Some(id)).await;
        // A setup refused a kept change for the want of it may take it.
        self.retake_all().await;
    }

    /// Starts each kept profile that asks to start by itself and now
    /// can: one with `managed`, nothing wrong with it, no setup of its
    /// name, and every pad it names connected and free. `because` is the
    /// pad whose connecting prompted this, if one did: then only profiles
    /// that pad fits are looked at, so a setup the user stopped isn't
    /// started again by some other pad arriving.
    pub(crate) async fn start_what_can(&mut self, because: Option<&str>) {
        self.start_prompted(|reactor, plan| {
            because.is_none_or(|pad| {
                plan.sources
                    .iter()
                    .any(|source| reactor.book.fits(pad, &source.pad))
            })
        })
        .await;
    }

    /// The same, prompted by virtual pads of the identities `made`
    /// becoming makeable: only profiles with a virtual pad of one are
    /// looked at, which nothing could have started before.
    async fn start_what_can_make(&mut self, made: &[Identity]) {
        self.start_prompted(|_, plan| plan.sinks.iter().any(|sink| made.contains(&sink.identity)))
            .await;
    }

    /// Starts each kept profile that asks to start by itself, can now,
    /// and that `prompted` says was prompted to.
    async fn start_prompted(&mut self, prompted: impl Fn(&Self, &Plan) -> bool) {
        let names: Vec<String> = self.profiles.names().map(str::to_string).collect();
        for name in names {
            if self.setups.entries.contains_key(&name) {
                continue;
            }
            let Some(plan) = self
                .profiles
                .profile(&name)
                .and_then(|profile| self.checked(&profile.toml).ok())
            else {
                continue;
            };
            if plan.managed && prompted(self, &plan) && self.ready(&plan) {
                info!(
                    profile = name,
                    "a profile starts by itself: its pads are connected"
                );
                self.start(name, Asker::Daemon).await;
            }
        }
    }

    /// Starts the kept profile `name` if it asks to start by itself and
    /// can, as when it has just been put.
    pub(crate) async fn start_if_it_can(&mut self, name: &str) {
        let plan = self
            .profiles
            .profile(name)
            .and_then(|profile| self.checked(&profile.toml).ok());
        if let Some(plan) = plan
            && plan.managed
            && !self.setups.entries.contains_key(name)
            && self.ready(&plan)
        {
            info!(
                profile = name,
                "a profile starts by itself: its pads are connected"
            );
            self.start(name.to_string(), Asker::Daemon).await;
        }
    }

    /// Whether the pad a setup's source is waiting for is connected and
    /// of a Moonshine stream that the setup's virtual pads don't
    /// [serve](serves), made for none or for another user's, with its
    /// profile kept and right to start it again by: as when the profile
    /// names the pad by its model alone, and the setup started before the
    /// pad had ever connected. Made for another of the user's streams,
    /// they serve this one: a setup left running from one session to the
    /// next goes on.
    fn made_apart_from(&self, name: &str, source: usize) -> bool {
        let Some(entry) = self.setups.entries.get(name) else {
            return false;
        };
        let waiting = entry
            .slots
            .get(source)
            .filter(|slot| !slot.present && !slot.returning && slot.refused.is_none());
        let stream = waiting
            .and_then(|slot| slot.pad.as_deref())
            .filter(|pad| self.book.user(pad).is_none_or(|user| user == name))
            .and_then(|pad| self.book.node(pad))
            .and_then(Stream::of_pad);
        stream.is_some()
            && !serves(entry.stream.as_ref(), stream.as_ref())
            && self
                .profiles
                .profile(name)
                .is_some_and(|profile| self.checked(&profile.toml).is_ok())
    }

    /// Opens the pad a held setup's source is waiting for, if it is
    /// connected, to hand it back to the input thread. A pad of a stream
    /// the setup's virtual pads don't serve isn't handed back: the setup
    /// is stopped and started again, which makes them for that stream,
    /// closed to the desktop as its pads are.
    fn bring_back(&mut self, name: &str, source: usize) {
        let apart = self.made_apart_from(name, source);
        let Some(entry) = self.setups.entries.get_mut(name) else {
            return;
        };
        // While it takes a change its pads are about to be numbered anew;
        // each that is missing is brought back once it has.
        let waits = entry.stopping.is_some() || entry.taking.is_some();
        if !matches!(entry.phase, Phase::Running | Phase::Held) || waits {
            return;
        }
        if apart && send(&self.input, Command::Stop(entry.id)).is_ok() {
            info!(
                setup = name,
                "a setup's pad is a stream's, and its virtual pads were made for none or for another user's: it starts again"
            );
            self.hiding.end(&entry.errand);
            entry.stopping = Some(Waiting::Update(Updating::Stream));
            return;
        }
        let (setup, hide, errand) = (entry.id, entry.hide, Arc::clone(&entry.errand));
        let Some(slot) = entry.slots.get_mut(source) else {
            return;
        };
        if slot.present || slot.refused.is_some() {
            return;
        }
        if slot.returning {
            // It may have come back since it was sent for, and the
            // opening under way fail for that.
            slot.again = true;
            return;
        }
        // A pad another setup has taken meanwhile is that setup's. One
        // closed to this user, as a stream's pad is until its host hands
        // it over, wouldn't open: it is brought back once it is open.
        let wanted = slot.pad.as_deref().and_then(|pad| {
            if self.book.user(pad).is_some_and(|user| user != name) {
                return None;
            }
            let node = self.book.node(pad)?;
            let handed = self.book.handed();
            if closed_to_us(node, &handed) {
                return None;
            }
            Some(Wanted {
                id: pad.to_string(),
                node: node.to_path_buf(),
                handed,
            })
        });
        let Some(wanted) = wanted else {
            return;
        };
        slot.returning = true;
        let token = slot.token;
        let database = Arc::clone(&self.database);
        let hiding = Arc::clone(&self.hiding);
        let holds = self.holds.clone();
        let name = name.to_string();
        self.work.spawn_blocking(move || {
            // A node from before the pad left doesn't open, or is some
            // other pad's by now; the pad's arrival will bring it back.
            let retaken = caught(
                "taking a pad back",
                || {
                    let asking = ((&*hiding, &errand), &holds);
                    retake(&wanted, token, &database, asking, hide)
                },
                || Err(Untaken::Missing("taking it back panicked".to_string())),
            );
            let refused = match &retaken {
                Err(Untaken::Refused(why)) => Some(why.clone()),
                _ => None,
            };
            if let Err(untaken) = &retaken {
                warn!(
                    setup = name,
                    pad = wanted.id,
                    reason = untaken.why(),
                    "a pad couldn't be taken back"
                );
            }
            let (pad, token) = retaken.ok().unzip();
            Done::Returned {
                pad: pad.map(Box::new),
                token: token.flatten(),
                name,
                setup,
                id: wanted.id,
                refused,
            }
        });
    }

    async fn returned(
        &mut self,
        (name, setup): (String, SetupId),
        id: String,
        pad: Option<Box<Pad>>,
        token: Option<Token>,
        refused: Option<String>,
    ) {
        // By the pad, not by where it was when it was sent for: a setup
        // that took a change since has its pads numbered anew. Only to
        // the setup that sent for it, and only while that runs: one that
        // failed meanwhile has had its pads shown again.
        let node = self.book.node(&id);
        let place = self.setups.entries.get_mut(&name).and_then(|entry| {
            let runs = matches!(entry.phase, Phase::Running | Phase::Held);
            if entry.id != setup || !runs {
                return None;
            }
            let source = entry
                .slots
                .iter()
                .position(|slot| slot.pad.as_deref() == Some(id.as_str()))?;
            let taking = entry.taking.is_some();
            // What Steam is to be told of it, as it was taken now.
            let listed = pad
                .as_deref()
                .and_then(|pad| listing(pad, node, token, entry.hide, &entry.presents));
            Some((taking, source, listed, entry.slots.get_mut(source)?))
        });
        let Some((taking, source, listed, slot)) = place else {
            // The setup went, failed, or gave the pad up, while the pad
            // was being opened: the pad is let go, and shown again if it
            // was hidden afresh for this. Under the name it had, it was
            // shown again as the setup let it go, and is so no more.
            let hidden: Vec<(String, Token)> =
                token.map(|token| (id.clone(), token)).into_iter().collect();
            let mut shows = self.shows(hidden);
            after_rest(&mut shows, rested_of(pad.as_deref()));
            return self.show_again(pad, shows);
        };
        slot.returning = false;
        // Its setup says why it was refused, until it is taken.
        let said = refused.is_some() || slot.refused.is_some();
        let was_refused = refused.is_some();
        slot.refused = refused;
        let again = std::mem::take(&mut slot.again);
        let Some(pad) = pad else {
            if said {
                self.publish_setup(&name).await;
            }
            // It may be back by now, where it wasn't when sent for; one
            // there that was refused waits to be plugged in afresh.
            if again && !was_refused {
                self.bring_back(&name, source);
            }
            return;
        };
        // Hidden as it was, hidden afresh, or now only grabbed, as when
        // the service was gone as it returned: said as it is.
        let changed = slot.token.is_some() != token.is_some();
        slot.token = token;
        slot.listed = listed;
        if changed {
            self.book.set_hidden(&id, token.is_some());
            self.publish_pad_logged(&id).await;
        }
        // And to Steam: a pad the setup started without, or had hidden,
        // that is only grabbed now is one for Steam to leave alone, and
        // one hidden now is that no more.
        self.relist(&name);
        if taking {
            if said {
                self.publish_setup(&name).await;
            }
            // The input thread is about to number the setup's pads anew:
            // this one is let go, and brought back once it has.
            return self.drop_off(pad);
        }
        let command = Command::PadBack {
            setup,
            source: SourceId(source),
            pad,
        };
        match send(&self.input, command) {
            Ok(()) => {
                if let Some(entry) = self.setups.entries.get_mut(&name) {
                    if let Some(slot) = entry.slots.get_mut(source) {
                        slot.present = true;
                    }
                    entry.settle();
                }
                info!(setup = name, source, "a pad returned to its setup");
                self.publish_setup(&name).await;
            }
            Err(error) => {
                warn!(setup = name, %error, "a returned pad couldn't be handed to the input thread");
                if let SendError::Full(command) | SendError::Stopped(command) = error {
                    self.drop_off(command);
                }
            }
        }
    }

    /// Notes what the setup `name` wants of Steam's blacklist now: the
    /// models of the pads it holds only grabbed where its profile asks
    /// for them hidden. Returns the blacklist if that is another set than
    /// was wanted for it, for blocking work to bring Steam's files to;
    /// none where nothing changed, so that a pad that only went and came
    /// back has no file read or written. A setup that doesn't run has its
    /// entries taken out as it is let go, and wants nothing here.
    fn relisting(&self, name: &str) -> Option<Arc<Blacklist>> {
        let entry = self.setups.entries.get(name)?;
        if !matches!(entry.phase, Phase::Running | Phase::Held) {
            return None;
        }
        let models = entry
            .slots
            .iter()
            .filter_map(|slot| slot.listed.clone())
            .collect();
        self.blacklist
            .want(&listing_key(name, entry.id), models)
            .then(|| Arc::clone(&self.blacklist))
    }

    /// Brings Steam's blacklist to the pads the setup `name` holds only
    /// grabbed, where they have changed since its start or since this was
    /// last asked: a pad that came grabbed is added, and one that is
    /// hidden now, or was given up, is taken out. What is wanted is noted
    /// here, in the order things happen, and the files are written by
    /// work that goes by what is wanted as it runs: so this, late, can't
    /// put back what the setup's end took out. Steam reads the list only
    /// as it starts, so this is for the Steam started next.
    fn relist(&mut self, name: &str) {
        let Some(blacklist) = self.relisting(name) else {
            return;
        };
        self.work.spawn_blocking(move || {
            blacklist.apply();
            Done::Listed
        });
    }

    /// Has each pad a running setup holds grabbed for want of the hiding
    /// service hidden, now that the service is there: only for a setup
    /// whose profile asks for its pads hidden, and not for a pad being
    /// taken back already, which is hidden as it is taken if it can be.
    /// Asked whenever work comes back, which is what finds the service,
    /// so a pad grabbed as it returned while the service was being found
    /// again is hidden too. While the pad is hidden it is noted as being
    /// taken back, so that its setup, losing it to the hide's re-bind,
    /// waits for the hide before taking it back.
    fn hide_wanting(&mut self) {
        let mut wanting = Vec::new();
        for (name, entry) in &mut self.setups.entries {
            let runs = matches!(entry.phase, Phase::Running | Phase::Held)
                && entry.stopping.is_none()
                && entry.taking.is_none()
                && entry.hide == HideMode::Full;
            if !runs {
                continue;
            }
            for slot in &mut entry.slots {
                let Some(pad) = slot.pad.as_deref() else {
                    continue;
                };
                if !slot.present || slot.returning || slot.token.is_some() {
                    continue;
                }
                let Some(node) = self.book.node(pad) else {
                    continue;
                };
                // Hiding it opens its node afresh, which a seat that
                // changed hands to another user closes to the daemon's
                // user: it stays to be asked, as a seat gives it back.
                if closed_to_us(node, &self.book.handed()) {
                    continue;
                }
                if !self.hiding.take_wanting(pad) {
                    continue;
                }
                slot.returning = true;
                let wanted = Wanted {
                    id: pad.to_string(),
                    node: node.to_path_buf(),
                    handed: self.book.handed(),
                };
                wanting.push((name.clone(), entry.id, Arc::clone(&entry.errand), wanted));
            }
        }
        for (name, setup, errand, wanted) in wanting {
            info!(
                setup = name,
                pad = wanted.id,
                "the hiding service is there: a pad grabbed for want of it is hidden"
            );
            let (database, hiding) = (Arc::clone(&self.database), Arc::clone(&self.hiding));
            self.work.spawn_blocking(move || {
                let token = caught(
                    "hiding a pad grabbed",
                    || rehide(&wanted, &database, (&hiding, &errand)),
                    || None,
                );
                Done::Rehidden {
                    name,
                    setup,
                    id: wanted.id,
                    token,
                }
            });
        }
    }

    /// A pad grabbed for want of the hiding service is hidden, or not.
    /// Hidden, its setup has it under the name the service gave it, and
    /// takes it back through the service once the setup has lost it to
    /// the re-bind, as it takes back any hidden pad that returns. A setup
    /// that went or failed meanwhile, or gave the pad up, has it shown
    /// again.
    async fn rehidden(
        &mut self,
        (name, setup): (String, SetupId),
        id: String,
        token: Option<Token>,
    ) {
        let place = self.setups.entries.get_mut(&name).and_then(|entry| {
            let runs = matches!(entry.phase, Phase::Running | Phase::Held);
            if entry.id != setup || !runs {
                return None;
            }
            let source = entry
                .slots
                .iter()
                .position(|slot| slot.pad.as_deref() == Some(id.as_str()))?;
            Some((source, entry.slots.get_mut(source)?))
        });
        let Some((source, slot)) = place else {
            let hidden = token.map(|token| (id, token)).into_iter().collect();
            let shows = self.shows(hidden);
            return self.ask_shows(shows);
        };
        slot.returning = false;
        let again = std::mem::take(&mut slot.again);
        let present = slot.present;
        if let Some(token) = token {
            slot.token = Some(token);
            slot.listed = None;
            self.book.set_hidden(&id, true);
            self.publish_pad_logged(&id).await;
            // Hidden, it is Steam's to leave alone no longer: there is
            // nothing of it for Steam to read.
            self.relist(&name);
        }
        // Lost to the re-bind already, or sent for meanwhile.
        if !present || again {
            self.bring_back(&name, source);
        }
    }

    /// The pad `id`'s raw node came, or udev handled it again: what may be
    /// done with it may have changed, as a rule that gives it to the seat
    /// installed makes it the user's to open. Each setup that refused the
    /// pad as it came back sends for it again. A state, not a wait: udev
    /// says so of the node when the rule is applied to it.
    pub(crate) async fn try_refused_again(&mut self, id: &str) {
        let mut again = Vec::new();
        for (name, entry) in &mut self.setups.entries {
            for (source, slot) in entry.slots.iter_mut().enumerate() {
                if slot.pad.as_deref() == Some(id) && slot.refused.take().is_some() {
                    again.push((name.clone(), source));
                }
            }
        }
        for (name, source) in again {
            self.publish_setup(&name).await;
            self.bring_back(&name, source);
        }
    }

    /// A pad connected: a setup waiting for it takes it. One `plugged_in`,
    /// not back from something the daemon did, is tried afresh where it
    /// was refused before.
    pub(crate) async fn pad_arrived(&mut self, id: &str, plugged_in: bool) {
        // One pad, one place: its own, in a setup that hasn't failed and
        // that no other setup's use of it comes before; or else the first
        // place it fits that has no pad yet, in a setup that runs. A
        // setup that is starting looks for that itself once it has.
        let user = self.book.user(id);
        let own = self.setups.entries.iter().find_map(|(name, entry)| {
            let mine = user.is_none_or(|user| user == name);
            let source = entry
                .slots
                .iter()
                .position(|slot| slot.pad.as_deref() == Some(id))?;
            (mine && entry.phase != Phase::Failed).then(|| (name.clone(), source))
        });
        let place = own.or_else(|| {
            let free = user.is_none();
            self.setups.entries.iter().find_map(|(name, entry)| {
                let runs = matches!(entry.phase, Phase::Running | Phase::Held);
                let source = entry
                    .slots
                    .iter()
                    .position(|slot| slot.pad.is_none() && self.book.fits(id, &slot.wanted))?;
                // A pad closed to the daemon's user fits no place that
                // doesn't name it: it is another user's to use.
                (free && runs && !self.book.closed(id)).then(|| (name.clone(), source))
            })
        });
        let Some((name, source)) = place else {
            return;
        };
        let mut placed = false;
        if let Some(slot) = self
            .setups
            .entries
            .get_mut(&name)
            .and_then(|entry| entry.slots.get_mut(source))
        {
            if plugged_in && slot.refused.take().is_some() {
                placed = true;
            }
            if slot.pad.is_none() {
                slot.pad = Some(id.to_string());
                placed = true;
            }
        }
        // Noted as the setup's, if it wasn't: an exact pad never seen
        // before had nothing to note until now.
        if self.book.user(id).is_none() {
            self.book.claim(id, &name);
            self.publish_pad_logged(id).await;
        }
        if placed {
            self.publish_setup(&name).await;
        }
        self.bring_back(&name, source);
    }

    /// Work done off the reactor has come back.
    pub(crate) async fn done(&mut self, done: Done) {
        self.done_inner(done).await;
        // Whatever was done may have found the hiding service, and the
        // pads grabbed for want of it are hidden once it has.
        self.publish_hiding().await;
        self.hide_wanting();
        // Nor is a pad's sound had any way but by its being hidden, where
        // it is on Bluetooth, which a setup that runs isn't changed by.
        self.want_audio();
    }

    async fn done_inner(&mut self, done: Done) {
        match done {
            Done::Stranger {
                stream,
                index,
                verdict,
            } => self.streams.looked(stream, index, verdict),
            Done::Started {
                name,
                outcome,
                asker,
            } => {
                let asker = match self.paid(asker) {
                    Some(Owed::Start(asker)) => asker,
                    // Nothing else is owed under a start's note.
                    _ => Asker::Daemon,
                };
                self.started(name, outcome, asker).await;
            }
            Done::Returned {
                name,
                setup,
                id,
                pad,
                token,
                refused,
            } => self.returned((name, setup), id, pad, token, refused).await,
            Done::Rehidden {
                name,
                setup,
                id,
                token,
            } => self.rehidden((name, setup), id, token).await,
            Done::Retaken {
                name,
                setup,
                graph,
                ids,
                pads,
                refused: None,
            } => self.send_graph((name, setup), *graph, ids, pads).await,
            Done::Retaken {
                name,
                setup,
                ids,
                pads,
                refused: Some(why),
                ..
            } => {
                // What it brought is let go, and shown again if hidden.
                let hidden = pads
                    .iter()
                    .zip(ids)
                    .filter_map(|(pad, id)| Some((id?, pad.as_ref()?.1?)))
                    .collect();
                warn!(setup = name, reason = why, "a setup couldn't take a change");
                let refusal = WireError::refusal(
                    ErrorCode::SetupFailed,
                    format!("the change wasn't made: {why}"),
                );
                let rested = rested_of(pads.iter().flatten().map(|(pad, _)| pad));
                self.abandon((&name, setup), (pads, rested), hidden, &refusal)
                    .await;
            }
            Done::Shown { pad } => {
                // Published as hidden until now.
                self.book.shown(&pad);
                self.publish_pad_logged(&pad).await;
            }
            Done::Taken {
                responder,
                start,
                shows,
            } => {
                self.ask_shows(shows);
                if let Some(Owed::Update(responder)) = self.paid(responder) {
                    responder.ok(&taken(start)).await;
                }
            }
            Done::Retired {
                name,
                setup,
                waiting,
                shows,
            } => {
                self.ask_shows(shows);
                if waiting.is_some() && self.setups.restarting.get(&name) == waiting.as_ref() {
                    self.setups.restarting.remove(&name);
                }
                let waiting = waiting
                    .and_then(|waiting| self.paid(waiting))
                    .and_then(|owed| match owed {
                        Owed::Wait(waiting) => Some(waiting),
                        _ => None,
                    });
                self.retired(name.clone(), setup, waiting).await;
                // Started again by now, its pads taken, or not.
                self.setups.resuming.remove(&name);
            }
            Done::Dropped(shows) => self.ask_shows(shows),
            // Nothing waits on it.
            Done::Listed => {}
            Done::Copied(data) => {
                self.copying = false;
                match data {
                    Some(data) => {
                        self.candidates.clear();
                        // Kept on disk off the async runtime's workers.
                        let mut copied = self.copied.clone();
                        let kept = tokio::task::spawn_blocking(move || {
                            copied.keep(data);
                            copied
                        });
                        match kept.await {
                            Ok(copied) => self.copied = copied,
                            Err(error) => error!(%error, "keeping a copied DualSense panicked"),
                        }
                        if let Err(error) = self.publish_identities().await {
                            warn!(%error, "publishing the identities failed");
                        }
                    }
                    // Another that connected meanwhile, if one did.
                    None => {
                        if let Some(next) = self.candidates.pop() {
                            self.copy_from(&next);
                        }
                    }
                }
            }
            // What was found is published below.
            Done::Looked => self.looked(),
        }
    }

    /// Adds to `hidden` the pads a change a setup gave up had hidden for
    /// it: they are let go with the setup's own, and shown again the same
    /// way.
    fn hidden_for(taking: &Taking, hidden: &mut Vec<(String, Token)>) {
        hidden.extend(taking.fresh().filter_map(hidden_by));
    }

    /// A setup the input thread handed back is gone, and its pads are
    /// being shown again: whoever waited for that is seen to, whether
    /// they asked before it was handed back or, for one that failed,
    /// after. Showing the pads again waits on the hiding service, so it
    /// isn't waited for: a start that wants one of them waits for it
    /// within its own work.
    async fn retired(&mut self, name: String, setup: SetupId, waiting: Option<Waiting>) {
        let failed = self
            .setups
            .entries
            .get_mut(&name)
            .filter(|entry| entry.id == setup && entry.phase == Phase::Failed);
        let mut asked = None;
        if let Some(entry) = failed {
            entry.retiring = false;
            asked = entry.stopping.take();
            if asked.is_some() {
                self.clear_failed(&name).await;
            }
        }
        match waiting.or(asked) {
            Some(Waiting::Stop(responder)) => responder.ok(&rpc::Ack {}).await,
            // The old setup is gone, its pads being shown again: the new
            // one starts from the profile as it is kept now, and a hide of
            // a pad still being shown again waits for that.
            Some(Waiting::Update(responder)) => {
                self.start(name, Asker::Update(responder)).await;
            }
            None => {}
        }
        // A setup refused a kept change for a pad this one had may take
        // it, the pad being let go.
        self.retake_all().await;
    }

    /// The input thread has said something.
    pub(crate) async fn reported(&mut self, report: Report) {
        match report {
            Report::Stopped(id, setup) => {
                let Some(name) = self.setups.name_of(id) else {
                    return self.drop_off(setup);
                };
                let mut entry = self.setups.entries.remove(&name);
                if let Some(entry) = &entry {
                    self.hiding.end(&entry.errand);
                }
                let mut hidden: Vec<(String, Token)> = entry
                    .iter()
                    .flat_map(|entry| entry.slots.iter().filter_map(hidden_by))
                    .collect();
                if let Some(taking) = entry.as_mut().and_then(|entry| entry.taking.take()) {
                    // Stopped before the pads a change brings were open,
                    // or with the report of the graph lost.
                    Self::hidden_for(&taking, &mut hidden);
                    let refusal = WireError::refusal(
                        ErrorCode::SetupBusy,
                        format!("the setup {name} stopped; the change wasn't made"),
                    );
                    taking.responder.err(&refusal).await;
                }
                let shows = self.shows(hidden);
                let released = self.release(&name).await;
                let restarts = entry
                    .as_ref()
                    .is_some_and(|entry| matches!(entry.stopping, Some(Waiting::Update(_))));
                if restarts {
                    self.setups.resuming.insert(name.clone(), released);
                }
                // The stop is answered once the virtual pads are gone,
                // whatever the hiding service has yet to say.
                self.retire(
                    (name.clone(), id),
                    setup,
                    shows,
                    entry.and_then(|entry| entry.stopping),
                );
                self.publish_setup(&name).await;
                info!(setup = name, "a setup stopped");
            }
            Report::Failed(id, setup) => {
                let Some(name) = self.setups.name_of(id) else {
                    return self.drop_off(setup);
                };
                if let Some(entry) = self.setups.entries.get(&name) {
                    // A pad being taken back, or for a change, is given up.
                    self.hiding.end(&entry.errand);
                }
                let mut hidden: Vec<(String, Token)> = self
                    .setups
                    .entries
                    .get_mut(&name)
                    .map(|entry| {
                        let hidden = entry.slots.iter().filter_map(hidden_by).collect();
                        for slot in &mut entry.slots {
                            slot.token = None;
                            slot.listed = None;
                        }
                        hidden
                    })
                    .unwrap_or_default();
                let stopping = self.setups.entries.get_mut(&name).and_then(|entry| {
                    entry.phase = Phase::Failed;
                    entry.reason = Some(
                        "the input thread gave it up: a virtual pad refused a write, or handling it failed"
                            .to_string(),
                    );
                    for slot in &mut entry.slots {
                        slot.present = false;
                    }
                    for sink in &mut entry.sinks {
                        sink.node = None;
                    }
                    entry.stopping.take()
                });
                let taking = self
                    .setups
                    .entries
                    .get_mut(&name)
                    .and_then(|entry| entry.taking.take());
                if let Some(taking) = taking {
                    // The pads a change brought are shown again with the
                    // rest; the graph that holds them follows, refused.
                    Self::hidden_for(&taking, &mut hidden);
                    let refusal = WireError::refusal(
                        ErrorCode::SetupFailed,
                        "the setup failed as it took the change",
                    );
                    taking.responder.err(&refusal).await;
                }
                let shows = self.shows(hidden);
                let released = self.release(&name).await;
                if matches!(stopping, Some(Waiting::Update(_))) {
                    self.setups.resuming.insert(name.clone(), released);
                }
                warn!(setup = name, "a setup failed");
                if stopping.is_some() {
                    // It was asked to stop, and it has.
                    self.setups.entries.remove(&name);
                } else if let Some(entry) = self.setups.entries.get_mut(&name) {
                    // Stopped or started afresh once what it made is
                    // dropped.
                    entry.retiring = true;
                }
                self.publish_setup(&name).await;
                self.retire((name, id), setup, shows, stopping);
            }
            Report::PadGone { setup, source, pad } => {
                // A pad read through its raw node has truly gone: that is
                // all there is of it, and udev says nothing of it while it
                // is held. Its raw node is closed as it is dropped, which
                // is what lets its driver make its node again, should it
                // be there still.
                // Said on the hotplug watch's queue, behind the hold's mark
                // and whatever udev has said of the pad so far, which this
                // report, on a queue of its own, can overtake.
                if pad.identifiers().is_steam_controller() {
                    self.holds.lost(&pad.identifiers().id().to_string());
                }
                self.drop_off(pad);
                let Some(name) = self.setups.name_of(setup) else {
                    return;
                };
                if let Some(entry) = self.setups.entries.get_mut(&name)
                    && let Some(slot) = entry.slots.get_mut(source.0)
                {
                    slot.present = false;
                    entry.settle();
                    info!(
                        setup = name,
                        source = source.0,
                        "a setup lost a pad and is held"
                    );
                }
                self.publish_setup(&name).await;
                // It may be back already: its arrival can come before
                // the input thread notices it gone.
                self.bring_back(&name, source.0);
            }
            Report::Selected { setup, node, index } => {
                let Some(name) = self.setups.name_of(setup) else {
                    return;
                };
                if let Some(entry) = self.setups.entries.get_mut(&name)
                    && let Some(selected) = entry.selected.get_mut(node.0)
                {
                    *selected = Some(index);
                }
                self.publish_setup(&name).await;
            }
            Report::Joined { setup, sink, route } => {
                let Some(name) = self.setups.name_of(setup) else {
                    return;
                };
                if let Some(entry) = self.setups.entries.get_mut(&name) {
                    let named = |pads: SourceSet| -> Vec<String> {
                        pads.iter()
                            .filter_map(|pad| entry.slots.get(pad.0))
                            .map(|slot| slot.name.clone())
                            .collect()
                    };
                    let speakers = named(route.speakers);
                    let microphones = named(route.microphones);
                    let haptics = named(route.haptics);
                    if let Some(sink) = entry.sinks.get_mut(sink.0) {
                        sink.speakers = speakers;
                        sink.microphones = microphones;
                        sink.haptics = haptics;
                    }
                }
                self.publish_setup(&name).await;
            }
            Report::GraphTaken { setup, old } => self.took(setup, old).await,
            // Asked for only when this is being logged.
            Report::Tapped { setup, tap } => {
                let name = self.setups.name_of(setup).unwrap_or_default();
                match tap {
                    ctrlassist_device::Tap::Output { sink, report } => {
                        let hex = report.iter().fold(String::new(), |mut text, byte| {
                            use std::fmt::Write as _;
                            let _ = write!(text, "{byte:02x}");
                            text
                        });
                        tracing::debug!(setup = name, sink = sink.0, report = hex, "feedback");
                    }
                    tap => tracing::debug!(setup = name, ?tap, "feedback"),
                }
            }
            Report::Battery { setup, pad, said } => {
                let id = self
                    .setups
                    .name_of(setup)
                    .and_then(|name| self.setups.entries.get(&name))
                    .and_then(|entry| entry.slots.get(pad.0))
                    .and_then(|slot| slot.pad.clone());
                let Some(id) = id else {
                    return;
                };
                let battery = match said {
                    // Its driver is bound still and has read the report
                    // that said so: one small file of sysfs, kept in
                    // memory, which asks nothing of the pad.
                    ctrlassist_device::BatterySaid::Changed => self
                        .book
                        .placed_node(&id)
                        .and_then(|(_, syspath)| ctrlassist_device::battery_of(syspath)),
                    ctrlassist_device::BatterySaid::Level(level) => level,
                    // A way of saying it this version doesn't know.
                    _ => return,
                };
                let battery = battery.and_then(crate::hotplug::on_the_wire);
                if self.book.set_battery_of(&id, battery) {
                    self.publish_pad_logged(&id).await;
                    if let Some(name) = self.setups.name_of(setup) {
                        self.say_battery(&name).await;
                    }
                }
            }
            Report::GraphRefused { setup, graph } => {
                // Only a setup the input thread no longer runs refuses
                // one, and its own report says what became of it.
                let name = self.setups.name_of(setup).unwrap_or_default();
                warn!(setup = name, "the input thread refused a new graph");
                let refusal = WireError::internal("the input thread refused the new graph");
                let rested = rested_of(graph.pads().iter().flatten().map(|pad| &**pad));
                self.abandon((&name, setup), (graph, rested), Vec::new(), &refusal)
                    .await;
            }
            Report::PadRefused { setup, source, pad } => {
                self.drop_off(pad);
                let Some(name) = self.setups.name_of(setup) else {
                    return;
                };
                if let Some(entry) = self.setups.entries.get_mut(&name)
                    && let Some(slot) = entry.slots.get_mut(source.0)
                {
                    // The input thread still holds a pad there, or the
                    // setup has gone; either way this one wasn't taken.
                    warn!(
                        setup = name,
                        source = source.0,
                        "the input thread refused a returning pad"
                    );
                    slot.present = entry.phase != Phase::Failed;
                    if entry.phase != Phase::Failed {
                        entry.settle();
                    }
                }
                self.publish_setup(&name).await;
            }
            // A report this version doesn't know says nothing it can act
            // on.
            _ => {}
        }
    }
}

#[cfg(test)]
mod tests {
    //! What a setup does when the input thread or a client does something
    //! no test can provoke from outside: the reactor is handed the report
    //! or the request directly, and asked through a real session.

    use std::time::Duration;

    use ctrlassist_device::Anchor;
    use ctrlassist_protocol::bootstrap;
    use ctrlassist_protocol::caller::{Caller, RpcError};
    use ctrlassist_test::{FakeHider, Script};
    use tempfile::TempDir;
    use zenoh::Session;
    use zenoh::handlers::FifoChannelHandler;
    use zenoh::query::Queryable;

    use ctrlassist_core::{AudioRoute, SinkId};

    use super::*;
    use crate::book::Book;
    use crate::hotplug::Seen;
    use crate::profiles::Profiles;
    use crate::store::Store;

    const PROFILE: &str =
        "mode = \"priority\"\nprimary = \"0a:1b:2c:3d:4e:14\"\nassist = \"model:054c:09cc\"\n";

    struct Rig {
        _dir: TempDir,
        reactor: Reactor,
        requests: Queryable<FifoChannelHandler<Query>>,
        /// Where a put is asked, for [`ask_update`].
        puts: Queryable<FifoChannelHandler<Query>>,
        client: Session,
        // Held so the input thread's reports have somewhere to go.
        _reports: std::sync::mpsc::Receiver<Report>,
    }

    async fn rig() -> Rig {
        let dir = tempfile::Builder::new()
            .prefix("ca")
            .tempdir_in("/tmp")
            .unwrap();
        let socket = dir.path().join("zenoh.sock");
        let session = zenoh::open(bootstrap::router_config(&socket).unwrap())
            .await
            .unwrap();
        let requests = session
            .declare_queryable(setup::Incoming::wild())
            .await
            .unwrap();
        let puts = session
            .declare_queryable(profile::Incoming::wild())
            .await
            .unwrap();
        let (input, reports) = InputThread::spawn().unwrap();
        let (store, known) = Store::open(&dir.path().join("state"));
        let mut profiles = Profiles::open(&dir.path().join("profiles"));
        profiles.put("couch", PROFILE).unwrap();
        let reactor = Reactor::new(
            session,
            Book::new(known),
            store,
            profiles,
            Arc::new(input),
            Database::parse(""),
            Hiding::grab(),
            crate::copied::Copied::open(&dir.path().join("state")),
            Holds::new(tokio::sync::mpsc::unbounded_channel().0),
        );
        let mut reactor = reactor;
        reactor.test_pads = true;
        let client = zenoh::open(bootstrap::client_config(&socket).unwrap())
            .await
            .unwrap();
        Rig {
            _dir: dir,
            reactor,
            requests,
            puts,
            client,
            _reports: reports,
        }
    }

    /// A setup nothing runs, as the input thread would hand one back.
    fn handed_back() -> Box<Setup> {
        let plan = Profile::check(PROFILE).unwrap();
        let graph = Graph::build(plan.graph).unwrap();
        Box::new(Setup::new(graph, vec![None, None], Vec::new()))
    }

    /// Follows `couch` as a setup the input thread was given as `id`.
    fn follow(reactor: &mut Reactor, id: u32, phase: Phase) {
        follow_as(reactor, id, phase, PROFILE);
    }

    /// The same, of a profile of this text.
    fn follow_as(reactor: &mut Reactor, id: u32, phase: Phase, text: &str) {
        let plan = Profile::check(text).unwrap();
        let slots = reactor.bind("couch", &plan).unwrap();
        let entry = Entry {
            id: SetupId(id),
            phase,
            reason: None,
            slots,
            haptics: plan.sinks.iter().map(|sink| sink.haptics_source).collect(),
            sinks: vec![payload::SetupSink {
                battery: None,
                name: "virtual".to_string(),
                identity: plan.sinks[0].identity.as_str().to_string(),
                bluetooth: plan.sinks[0].bluetooth,
                node: Some("/dev/input/event99".to_string()),
                speakers: Vec::new(),
                microphones: Vec::new(),
                haptics: Vec::new(),
            }],
            selected: vec![None; plan.nodes.len()],
            nodes: choosers(&plan),
            audio: audio_nodes(&plan),
            stopping: None,
            taking: None,
            toml: String::new(),
            stale: false,
            untaken: None,
            hide: plan.hide,
            presents: Vec::new(),
            retiring: false,
            views: None,
            errand: Arc::default(),
            stream: None,
        };
        reactor.setups.entries.insert("couch".to_string(), entry);
    }

    /// Lets the work the reactor started off itself come back to it, as
    /// its loop would.
    async fn finish(reactor: &mut Reactor) {
        while let Some(done) = reactor.work.join_next().await {
            reactor.done(done.unwrap()).await;
        }
    }

    type Asked<R> = tokio::task::JoinHandle<Result<R, RpcError>>;

    /// Asks `request` of the reactor as a client would, and hands the
    /// reactor the request. The answer comes when the reactor replies.
    async fn ask(rig: &mut Rig, stop: bool) -> Asked<rpc::Ack> {
        let caller = Caller::new(rig.client.clone());
        let request = rpc::SetupRequest {
            name: "couch".to_string(),
        };
        let asked = tokio::spawn(async move {
            if stop {
                caller.call::<setup::Stop>(&(), &request).await
            } else {
                caller.call::<setup::Start>(&(), &request).await
            }
        });
        let query = tokio::time::timeout(Duration::from_secs(20), rig.requests.recv_async())
            .await
            .unwrap()
            .unwrap();
        rig.reactor.setup_rpc(query).await;
        asked
    }

    fn refusal(outcome: Result<rpc::Ack, RpcError>) -> WireError {
        match outcome {
            Err(RpcError::Service(refusal)) => refusal,
            other => unreachable!("expected a refusal, got {other:?}"),
        }
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn a_setup_the_input_thread_gives_up_is_failed_until_stopped() {
        let mut rig = rig().await;
        follow(&mut rig.reactor, 7, Phase::Running);
        assert_eq!(
            rig.reactor.setups.name_of(SetupId(7)).as_deref(),
            Some("couch")
        );

        // A report for a setup the reactor doesn't follow changes nothing.
        rig.reactor
            .reported(Report::Failed(SetupId(8), handed_back()))
            .await;
        rig.reactor
            .reported(Report::Stopped(SetupId(8), handed_back()))
            .await;
        assert_eq!(
            rig.reactor.setups.setup("couch").unwrap().phase,
            Phase::Running
        );

        rig.reactor
            .reported(Report::Failed(SetupId(7), handed_back()))
            .await;
        let failed = rig.reactor.setups.setup("couch").unwrap();
        assert_eq!(failed.phase, Phase::Failed);
        assert!(failed.reason.unwrap().contains("gave it up"));
        assert_eq!(failed.sinks[0].node, None, "its virtual pads are gone");
        assert!(failed.sources.iter().all(|source| !source.present));
        assert_eq!(rig.reactor.book.user("address:0a:1b:2c:3d:4e:14"), None);
        finish(&mut rig.reactor).await;

        // It can't be started over until it is stopped, which only
        // clears it away.
        let again = ask(&mut rig, false).await;
        assert_eq!(refusal(again.await.unwrap()).code, ErrorCode::SetupExists);
        let stopped = ask(&mut rig, true).await;
        stopped.await.unwrap().unwrap();
        assert!(rig.reactor.setups.setup("couch").is_none());
        let gone = ask(&mut rig, true).await;
        assert_eq!(refusal(gone.await.unwrap()).code, ErrorCode::UnknownSetup);
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn a_stop_is_answered_when_the_input_thread_hands_the_setup_back() {
        let mut rig = rig().await;
        follow(&mut rig.reactor, 7, Phase::Held);
        // The input thread runs no such setup, so it reports nothing, and
        // the stop waits.
        let stopping = ask(&mut rig, true).await;
        assert!(rig.reactor.setups.entries["couch"].stopping.is_some());
        // A second request has to wait for the first.
        let second = ask(&mut rig, true).await;
        assert_eq!(refusal(second.await.unwrap()).code, ErrorCode::SetupBusy);
        // A change kept meanwhile is owed, and the setup says why.
        let update = ask_update(&mut rig).await.await.unwrap();
        assert_eq!(update, Err(None));
        assert_eq!(
            behind(&rig).as_deref(),
            Some("it is stopping, and takes the change once it has")
        );
        // A pad that turns up meanwhile isn't brought into it.
        rig.reactor.bring_back("couch", 0);
        assert!(!rig.reactor.setups.entries["couch"].slots[0].returning);

        rig.reactor
            .reported(Report::Stopped(SetupId(7), handed_back()))
            .await;
        finish(&mut rig.reactor).await;
        stopping.await.unwrap().unwrap();
        assert!(rig.reactor.setups.setup("couch").is_none());

        // One that fails while stopping has stopped all the same.
        follow(&mut rig.reactor, 9, Phase::Running);
        let stopping = ask(&mut rig, true).await;
        rig.reactor
            .reported(Report::Failed(SetupId(9), handed_back()))
            .await;
        finish(&mut rig.reactor).await;
        stopping.await.unwrap().unwrap();
        assert!(rig.reactor.setups.setup("couch").is_none());
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn a_setup_that_is_starting_selects_nothing_and_takes_no_pad_yet() {
        let mut rig = rig().await;
        follow(&mut rig.reactor, 7, Phase::Starting);
        // No node of it selects yet.
        let caller = Caller::new(rig.client.clone());
        let asked = tokio::spawn(async move {
            let request = rpc::SelectRequest {
                name: "couch".to_string(),
                node: "mux".to_string(),
                choice: None,
            };
            caller.call::<setup::Select>(&(), &request).await
        });
        let query = rig.requests.recv_async().await.unwrap();
        rig.reactor.setup_rpc(query).await;
        let refused = refusal(asked.await.unwrap());
        assert_eq!(refused.code, ErrorCode::SetupBusy);
        assert!(refused.message.contains("isn't running"));
        // A selection reported for a setup that has gone is nothing.
        rig.reactor
            .reported(Report::Selected {
                setup: SetupId(99),
                node: NodeId(0),
                index: 1,
            })
            .await;
        // Nor is a pad brought into it before it runs.
        rig.reactor.bring_back("couch", 0);
        rig.reactor.bring_back("couch", 5);
        rig.reactor.bring_back("nothing", 0);
        assert!(!rig.reactor.setups.entries["couch"].slots[0].returning);
    }

    /// A Steam Controller a setup holds says its own battery, the kernel
    /// having none of it meanwhile: what the input thread reports of a
    /// setup's pad is published as that pad's.
    #[tokio::test(flavor = "multi_thread")]
    async fn a_held_pad_s_own_battery_is_published_as_its() {
        let mut rig = rig().await;
        rig.reactor
            .saw(Seen::Arrived(connecting(PRIMARY, "/dev/input/event5")))
            .await;
        follow(&mut rig.reactor, 7, Phase::Running);
        // The setup's first pad is the one connected.
        let id = PRIMARY.to_string();
        rig.reactor.setups.entries.get_mut("couch").unwrap().slots[0].pad = Some(id.clone());
        let said = |percent| {
            ctrlassist_device::BatterySaid::Level(Some(ctrlassist_device::Battery {
                percent,
                state: ctrlassist_device::BatteryState::Charging,
            }))
        };
        let report = |setup, pad, said| Report::Battery {
            setup: SetupId(setup),
            pad: SourceId(pad),
            said,
        };
        rig.reactor.reported(report(7, 0, said(40))).await;
        let charging = Some(payload::Battery {
            percent: 40,
            state: payload::BatteryState::Charging,
        });
        assert_eq!(rig.reactor.book.pad(&id).unwrap().battery, charging);
        // Of a setup that has gone, or a pad it hasn't: nothing.
        rig.reactor.reported(report(99, 0, said(5))).await;
        rig.reactor.reported(report(7, 9, said(5))).await;
        assert_eq!(rig.reactor.book.pad(&id).unwrap().battery, charging);
        // A state the report doesn't name is no battery to show.
        rig.reactor
            .reported(report(7, 0, ctrlassist_device::BatterySaid::Level(None)))
            .await;
        assert_eq!(rig.reactor.book.pad(&id).unwrap().battery, None);
    }
    /// A battery udev says changed, of a pad a running setup has, is
    /// published as the pad's and as what the setup's virtual pad says.
    /// As a setup starts, a pad it reads by its raw node isn't read from
    /// the kernel, which has no battery of it; any other is. A setup that
    /// isn't there has no virtual pad to tell.
    #[tokio::test(flavor = "multi_thread")]
    async fn a_battery_udev_says_changed_is_what_the_setup_s_virtual_pad_says() {
        let mut rig = rig().await;
        let node = "/dev/input/event5";
        rig.reactor
            .saw(Seen::Arrived(connecting(PRIMARY, node)))
            .await;
        follow(&mut rig.reactor, 7, Phase::Running);
        let entry = rig.reactor.setups.entries.get_mut("couch").unwrap();
        entry.slots[0].pad = Some(PRIMARY.to_string());
        entry.sinks[0].identity = "dualsense".to_string();
        rig.reactor.book.claim(PRIMARY, "couch");

        let low = Some(payload::Battery {
            percent: 15,
            state: payload::BatteryState::Discharging,
        });
        rig.reactor
            .saw(Seen::Battery {
                under: place(PRIMARY, node),
                battery: low,
            })
            .await;
        assert_eq!(rig.reactor.book.pad(PRIMARY).unwrap().battery, low);
        let said = |reactor: &Reactor| reactor.setups.setup("couch").unwrap().sinks[0].battery;
        assert_eq!(said(&rig.reactor), low);

        // Held by its raw node, the pad says its own: nothing is read.
        rig.reactor.book.holding(&place(PRIMARY, node));
        rig.reactor.read_batteries("couch").await;
        assert_eq!(rig.reactor.book.pad(PRIMARY).unwrap().battery, low);
        // Let go, it is read from the kernel, which has none of a pad
        // that is made up: published, and said by the virtual pad.
        rig.reactor.book.not_holding(&place(PRIMARY, node));
        rig.reactor.read_batteries("couch").await;
        assert_eq!(rig.reactor.book.pad(PRIMARY).unwrap().battery, None);
        assert_eq!(said(&rig.reactor), None);

        rig.reactor.say_battery("nothing").await;
        rig.reactor.read_batteries("nothing").await;
    }

    /// Two players, a toggle between them, and audio: the game's sound to
    /// both, and the microphone of whichever is selected.
    const VOICED: &str = "[source.one]\npad = \"0a:1b:2c:3d:4e:14\"\n[source.two]\npad = \"model:054c:09cc\"\n\
        [node.share]\nmux = \"toggle\"\ninputs = [\"one\", \"two\"]\n[sink.game]\ninput = \"share\"\n\
        [audio.sound]\nspeaker = \"game\"\npads = [\"one\", \"two\"]\n\
        [audio.voice]\nmicrophone = \"game\"\npads = [\"one\", \"two\"]\nmode = \"selected\"\n";

    /// Where the input thread says a virtual pad's audio is joined is
    /// published by the pads' names, and an audio node that selects is
    /// asked to as a node is, by its name.
    #[tokio::test(flavor = "multi_thread")]
    async fn a_virtual_pad_s_audio_is_published_and_its_node_asked_by_name() {
        let mut rig = rig().await;
        follow_as(&mut rig.reactor, 7, Phase::Running, VOICED);
        let quiet = rig.reactor.setups.setup("couch").unwrap();
        assert!(quiet.sinks[0].speakers.is_empty(), "none until it is said");
        assert!(quiet.sinks[0].microphones.is_empty());

        rig.reactor
            .reported(Report::Joined {
                setup: SetupId(7),
                sink: SinkId(0),
                route: AudioRoute {
                    speakers: SourceSet::of(&[SourceId(0), SourceId(1)]),
                    microphones: SourceId(1).into(),
                    haptics: SourceId(0).into(),
                },
            })
            .await;
        let joined = rig.reactor.setups.setup("couch").unwrap();
        assert_eq!(joined.sinks[0].speakers, ["one", "two"]);
        assert_eq!(joined.sinks[0].microphones, ["two"]);
        assert_eq!(joined.sinks[0].haptics, ["one"]);
        // Of a setup that has gone, or a virtual pad it hasn't: nothing.
        for (setup, sink) in [(99, 0), (7, 5)] {
            rig.reactor
                .reported(Report::Joined {
                    setup: SetupId(setup),
                    sink: SinkId(sink),
                    route: AudioRoute::default(),
                })
                .await;
        }
        assert_eq!(rig.reactor.setups.setup("couch").unwrap(), joined);

        let ask = |node: &str, choice: Option<&str>| rpc::SelectRequest {
            name: "couch".to_string(),
            node: node.to_string(),
            choice: choice.map(str::to_string),
        };
        // Its next pad, one by name, one by its place.
        rig.reactor.select(&ask("voice", None)).unwrap();
        rig.reactor.select(&ask("voice", Some("two"))).unwrap();
        rig.reactor.select(&ask("voice", Some("0"))).unwrap();
        let unknown = rig
            .reactor
            .select(&ask("voice", Some("three")))
            .unwrap_err();
        assert!(
            unknown
                .message
                .contains("isn't one of voice's pads, which are one, two"),
            "{unknown:?}"
        );
        let beyond = rig.reactor.select(&ask("voice", Some("2"))).unwrap_err();
        assert!(beyond.message.contains("voice's pads"), "{beyond:?}");
        // One that joins all its pads selects nothing; the ones that do
        // are named, the toggle once it has said what it selects.
        let all = rig.reactor.select(&ask("sound", None)).unwrap_err();
        assert!(all.message.contains("those are voice"), "{all:?}");
        rig.reactor
            .reported(Report::Selected {
                setup: SetupId(7),
                node: NodeId(0),
                index: 0,
            })
            .await;
        let all = rig.reactor.select(&ask("sound", None)).unwrap_err();
        assert!(all.message.contains("those are share, voice"), "{all:?}");
        rig.reactor.select(&ask("share", None)).unwrap();
    }

    /// The audio thread is asked for each virtual pad with audio of a
    /// setup that has its virtual pads, joined to the pads there, and to
    /// look for the card of each pad there that the profile gives audio.
    #[tokio::test(flavor = "multi_thread")]
    async fn the_audio_wanted_is_that_of_the_setups_that_run() {
        let mut rig = rig().await;
        // Nodes no machine has: one that is there may be closed to us.
        for (id, node) in [(PRIMARY, "no-event7"), (ASSIST, "no-event8")] {
            let node = format!("/dev/input/{node}");
            rig.reactor.saw(Seen::Arrived(connecting(id, &node))).await;
        }
        let wanted = |rig: &Rig| rig.reactor.setups.audio(&rig.reactor.book, None).own;
        assert_eq!(wanted(&rig), audio::Wanted::default());

        // One without audio, and one that hasn't its virtual pads yet.
        follow(&mut rig.reactor, 6, Phase::Running);
        assert_eq!(wanted(&rig), audio::Wanted::default());
        rig.reactor.book.release("couch");
        follow_as(&mut rig.reactor, 7, Phase::Starting, VOICED);
        assert_eq!(wanted(&rig), audio::Wanted::default());

        let entry = rig.reactor.setups.entries.get_mut("couch").unwrap();
        entry.phase = Phase::Held;
        entry.slots[1].present = true;
        rig.reactor
            .reported(Report::Joined {
                setup: SetupId(7),
                sink: SinkId(0),
                route: AudioRoute {
                    speakers: SourceId(1).into(),
                    haptics: SourceId(1).into(),
                    ..AudioRoute::default()
                },
            })
            .await;
        // The setup's only virtual pad, which goes by the setup's name.
        // The pad that isn't there isn't looked for.
        let held = audio::Wanted {
            voices: vec![audio::Voice {
                speakers: vec![ASSIST.to_string()],
                haptics: vec![ASSIST.to_string()],
                ..audio::Voice::new("couch", "virtual", true)
            }],
            pads: BTreeMap::from([(ASSIST.to_string(), PathBuf::from("/dev/input/no-event8"))]),
            feeds: BTreeMap::new(),
            attempt: 0,
            fed_from: None,
        };
        assert_eq!(wanted(&rig), held);
        assert_eq!(held.voices[0].title, "CtrlAssist couch");

        rig.reactor.want_audio();
        assert_eq!(rig.reactor.sounds, held);
        // Hidden as the setup runs, where it has been only grabbed: it has
        // a way in for its sound then, and nothing else is changed.
        let feed = audio::Feed::deaf();
        let given = (ASSIST.to_string(), feed.clone());
        rig.reactor.hiding.feeds.lock().unwrap().extend([given]);
        rig.reactor.done(Done::Dropped(Vec::new())).await;
        assert!(rig.reactor.sounds.feeds.is_empty(), "only grabbed");
        rig.reactor.book.set_hidden(ASSIST, true);
        rig.reactor.done(Done::Dropped(Vec::new())).await;
        assert_eq!(rig.reactor.sounds.feeds[ASSIST], feed);
        rig.reactor.book.set_hidden(ASSIST, false);

        // Its node is told of after its driver was re-bound, on another
        // number, with nothing else of the setup changed by that.
        let node = "/dev/input/no-event9";
        rig.reactor
            .saw(Seen::Left(
                connecting(ASSIST, "/dev/input/no-event8").syspath,
            ))
            .await;
        assert!(rig.reactor.sounds.pads.is_empty());
        rig.reactor
            .saw(Seen::Arrived(connecting(ASSIST, node)))
            .await;
        assert_eq!(rig.reactor.sounds.pads[ASSIST], Path::new(node));

        rig.reactor.setups.entries.get_mut("couch").unwrap().phase = Phase::Failed;
        assert_eq!(wanted(&rig), audio::Wanted::default());
    }

    /// A setup made for a stream has its audio in the PipeWire of the
    /// session streamed now, as its host named it; in the user's own where
    /// the host named none; and nowhere while no session is streamed. The
    /// reactor has a thread of its own for each stream's PipeWire wanted,
    /// and ends it once none is.
    #[tokio::test(flavor = "multi_thread")]
    async fn a_stream_s_setup_has_its_audio_in_its_session_s_pipewire() {
        use crate::streams::Said;

        let mut rig = rig().await;
        for (id, node) in [(PRIMARY, "no-event7"), (ASSIST, "no-event8")] {
            let node = format!("/dev/input/{node}");
            rig.reactor.saw(Seen::Arrived(connecting(id, &node))).await;
        }
        follow_as(&mut rig.reactor, 7, Phase::Held, VOICED);
        let entry = rig.reactor.setups.entries.get_mut("couch").unwrap();
        entry.slots[1].present = true;
        rig.reactor
            .reported(Report::Joined {
                setup: SetupId(7),
                sink: SinkId(0),
                route: AudioRoute {
                    haptics: SourceId(1).into(),
                    ..AudioRoute::default()
                },
            })
            .await;
        let voiced = |wanted: &audio::Wanted| wanted.voices.len() == 1;
        let placed = |rig: &Rig, sound| rig.reactor.setups.audio(&rig.reactor.book, sound);
        assert!(voiced(&placed(&rig, None).own), "a setup of the desk's");

        let entry = rig.reactor.setups.entries.get_mut("couch").unwrap();
        entry.stream = Stream::of_phys("moonshine/1000/a1b2c3d4/0").map(|(stream, _)| stream);
        let dir = tempfile::tempdir().unwrap();
        let server = dir.path().join("pipewire-0");
        let none = placed(&rig, None);
        assert!(
            !voiced(&none.own) && none.streams.is_empty(),
            "between sessions"
        );
        assert!(
            voiced(&placed(&rig, Some(None)).own),
            "a host that named none"
        );
        let streamed = placed(&rig, Some(Some(&server)));
        assert!(!voiced(&streamed.own), "nothing at the desk");
        assert!(voiced(&streamed.streams[&server]));
        assert_eq!(
            streamed.streams[&server].fed_from.as_deref(),
            Some("moonshine"),
            "fed the session's sound"
        );
        assert_eq!(streamed.own.fed_from, None);

        // The reactor, as a session begins and ends.
        let (seen, _heard) = tokio::sync::mpsc::unbounded_channel();
        rig.reactor.audio_seen = Some(seen);
        let (say, _sent) = tokio::sync::mpsc::unbounded_channel();
        let tag = "moonshine/1000/a1b2c3d4/".to_string();
        let handed = Handed::default();
        (rig.reactor.streams).said(Said::Connected(1, tag, Some(server.clone()), say), &handed);
        rig.reactor.want_audio();
        assert!(voiced(&rig.reactor.stream_sounds[&server].1));
        assert!(rig.reactor.sounds.voices.is_empty());
        rig.reactor.streams.said(Said::Closed(1), &handed);
        rig.reactor.want_audio();
        assert!(rig.reactor.stream_sounds.is_empty(), "its thread ended");
        // What it said once it had ended is past.
        rig.reactor
            .saw(Seen::Audio(Some(server), audio::Said::Idle))
            .await;
        assert!(rig.reactor.heard_audio.is_empty());
    }

    /// What the audio threads say together: on where any is, else off
    /// where any is, the user's own reason first, and else idle; a pad
    /// has a card where any found it one.
    #[test]
    fn the_audio_threads_are_heard_together() {
        let on = |cards: &[(&str, bool)]| audio::Said::On {
            cards: cards
                .iter()
                .map(|(pad, has)| (pad.to_string(), *has))
                .collect(),
        };
        let off = |why: &str| audio::Said::Off(why.to_string());
        let stream = Some(PathBuf::from("/run/user/1000/moonshine/pipewire-0"));
        let of = |said: &[(Option<PathBuf>, audio::Said)]| heard(&said.iter().cloned().collect());

        assert_eq!(of(&[]), (payload::Audio::Idle, BTreeMap::new()));
        let (state, cards) = of(&[
            (None, on(&[(PRIMARY, false)])),
            (stream.clone(), on(&[(PRIMARY, true)])),
        ]);
        assert_eq!(state, payload::Audio::On);
        assert_eq!(cards, BTreeMap::from([(PRIMARY.to_string(), true)]));
        let (state, _) = of(&[(None, off("own")), (stream.clone(), on(&[]))]);
        assert_eq!(state, payload::Audio::On);
        let (state, _) = of(&[(None, off("own")), (stream.clone(), off("stream's"))]);
        assert_eq!(
            state,
            payload::Audio::Off {
                reason: "own".to_string()
            }
        );
        let (state, _) = of(&[(None, audio::Said::Idle), (stream, off("stream's"))]);
        assert_eq!(
            state,
            payload::Audio::Off {
                reason: "stream's".to_string()
            }
        );
    }

    /// What the audio thread says is published: on the daemon's state
    /// whether there is any, and on a setup which of the pads its profile
    /// gives audio have no sound card, which isn't said while it isn't
    /// known.
    #[tokio::test(flavor = "multi_thread")]
    async fn a_pad_with_no_sound_card_is_said_to_have_none() {
        let mut rig = rig().await;
        follow_as(&mut rig.reactor, 7, Phase::Running, VOICED);
        rig.reactor.state = Some(payload::Daemon {
            version: String::new(),
            realtime: true,
            hiding: payload::Hiding::Grab,
            config: String::new(),
            hider_version: None,
            hider_socket: String::new(),
            audio: payload::Audio::Idle,
        });
        let entry = rig.reactor.setups.entries.get_mut("couch").unwrap();
        // `two` has no pad.
        entry.slots[0].pad = Some(PRIMARY.to_string());
        entry.slots[0].present = true;
        entry.slots[1].pad = None;
        let lacking = |rig: &Rig| -> Vec<bool> {
            let setup = rig.reactor.setups.setup("couch").unwrap();
            setup.sources.iter().map(|source| source.no_card).collect()
        };
        let state = |rig: &Rig| rig.reactor.state.clone().unwrap().audio;

        assert_eq!(lacking(&rig), [false, false], "not known yet");
        let on = |cards: &[(&str, bool)]| audio::Said::On {
            cards: cards
                .iter()
                .map(|(pad, has)| (pad.to_string(), *has))
                .collect(),
        };
        // Said of another setup's pad alone: this one isn't looked at yet.
        rig.reactor
            .saw(Seen::Audio(None, on(&[(ASSIST, true)])))
            .await;
        assert_eq!(lacking(&rig), [false, false]);
        rig.reactor
            .saw(Seen::Audio(None, on(&[(PRIMARY, false)])))
            .await;
        assert_eq!(lacking(&rig), [true, false]);
        assert_eq!(state(&rig), payload::Audio::On);
        // Its card is found.
        rig.reactor
            .saw(Seen::Audio(None, on(&[(PRIMARY, true)])))
            .await;
        assert_eq!(lacking(&rig), [false, false]);

        rig.reactor
            .saw(Seen::Audio(None, on(&[(PRIMARY, false)])))
            .await;
        let why = "PipeWire went away".to_string();
        rig.reactor
            .saw(Seen::Audio(None, audio::Said::Off(why.clone())))
            .await;
        assert_eq!(lacking(&rig), [false, false], "known no more");
        assert_eq!(state(&rig), payload::Audio::Off { reason: why });
    }

    /// A stop asked while a setup starts ends what the start asks of the
    /// hiding service, which may never answer, and is answered once the
    /// start's work has come back and what it made is dropped; the start
    /// is refused, and nothing it made runs.
    #[tokio::test(flavor = "multi_thread")]
    async fn a_setup_stopped_as_it_starts_ends_its_start() {
        let mut rig = rig().await;
        follow(&mut rig.reactor, 7, Phase::Starting);
        let errand = Arc::clone(&rig.reactor.setups.entries["couch"].errand);
        let caller = Caller::new(rig.client.clone());
        let starting = tokio::spawn(async move {
            let request = rpc::SetupRequest {
                name: "couch".to_string(),
            };
            caller.call::<setup::Start>(&(), &request).await
        });
        let query = rig.requests.recv_async().await.unwrap();
        let Some(((), setup::Incoming::Start(_, responder))) =
            setup::Incoming::receive(query).await
        else {
            unreachable!("the request is a start")
        };

        let stopping = ask(&mut rig, true).await;
        assert!(errand.has_ended(), "what it asks of the service ends");
        assert!(rig.reactor.setups.entries["couch"].stopping.is_some());
        let second = ask(&mut rig, true).await;
        assert_eq!(refusal(second.await.unwrap()).code, ErrorCode::SetupBusy);
        assert!(!stopping.is_finished(), "answered once the start is back");

        // The start's work comes back, having made all it was to, as a
        // start the stop came too late to end has.
        let asker = rig.reactor.owe(Owed::Start(Asker::Client(responder)));
        rig.reactor
            .done(Done::Started {
                name: "couch".to_string(),
                outcome: made_without_pads(),
                asker,
            })
            .await;
        let refused = refusal(starting.await.unwrap());
        assert_eq!(refused.code, ErrorCode::SetupFailed);
        assert_eq!(refused.message, STOPPED);
        assert!(rig.reactor.setups.setup("couch").is_none());
        assert_eq!(rig.reactor.book.user(PRIMARY), None);
        finish(&mut rig.reactor).await;
        stopping.await.unwrap().unwrap();
    }

    /// As the daemon stops, every rpc the reactor holds or has queued is
    /// answered that it is stopping, and nothing is waited on: not the
    /// work of a start held up by a hiding service that never answers.
    #[tokio::test(flavor = "multi_thread")]
    async fn a_daemon_that_stops_answers_what_it_holds_that_it_is_stopping() {
        use rustix::net::{AddressFamily, SocketAddrUnix, SocketType, bind, listen, socket};

        let mut rig = rig().await;
        // A service that takes connections and never answers.
        let path = rig._dir.path().join("hider.sock");
        let listener = socket(AddressFamily::UNIX, SocketType::SEQPACKET, None).unwrap();
        bind(&listener, &SocketAddrUnix::new(&path).unwrap()).unwrap();
        listen(&listener, 16).unwrap();
        rig.reactor.hiding = Arc::new(Hiding::new(&path));
        rig.reactor.look_for_the_hiding_service();
        follow(&mut rig.reactor, 7, Phase::Starting);

        // A start whose work waits on the service.
        let caller = Caller::new(rig.client.clone());
        let starting = tokio::spawn(async move {
            let request = rpc::SetupRequest {
                name: "couch".to_string(),
            };
            caller.call::<setup::Start>(&(), &request).await
        });
        let query = rig.requests.recv_async().await.unwrap();
        let Some(((), setup::Incoming::Start(_, responder))) =
            setup::Incoming::receive(query).await
        else {
            unreachable!("the request is a start")
        };
        let asker = rig.reactor.owe(Owed::Start(Asker::Client(responder)));
        let (hiding, errand) = (
            Arc::clone(&rig.reactor.hiding),
            Arc::clone(&rig.reactor.setups.entries["couch"].errand),
        );
        rig.reactor.work.spawn_blocking(move || {
            // Given up, and so never read: what it says is nothing.
            let pad = File::open("/dev/null").unwrap();
            drop(hiding.hide(&errand, PRIMARY, pad.as_fd()));
            Done::Started {
                name: "couch".to_string(),
                outcome: Err(Unmade::stopped()),
                asker,
            }
        });

        // And a stop the reactor has yet to read.
        let caller = Caller::new(rig.client.clone());
        let stopping = tokio::spawn(async move {
            let request = rpc::SetupRequest {
                name: "couch".to_string(),
            };
            caller.call::<setup::Stop>(&(), &request).await
        });
        while rig.requests.is_empty() {
            tokio::time::sleep(Duration::from_millis(10)).await;
        }

        let requests = &rig.requests;
        rig.reactor.wind_down(&[requests]).await;
        for asked in [starting, stopping] {
            let refused = refusal(asked.await.unwrap());
            assert_eq!(refused.code, ErrorCode::DaemonShuttingDown);
        }
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn a_start_whose_making_fails_is_refused_with_why_and_leaves_nothing() {
        let mut rig = rig().await;
        follow(&mut rig.reactor, 7, Phase::Starting);
        assert_eq!(
            rig.reactor.book.user("address:0a:1b:2c:3d:4e:14"),
            None,
            "a pad never seen has nothing to note"
        );
        let caller = Caller::new(rig.client.clone());
        let asked = tokio::spawn(async move {
            let request = rpc::SetupRequest {
                name: "couch".to_string(),
            };
            caller.call::<setup::Start>(&(), &request).await
        });
        let query = rig.requests.recv_async().await.unwrap();
        let Some(((), setup::Incoming::Start(_, responder))) =
            setup::Incoming::receive(query).await
        else {
            unreachable!("the request is a start")
        };
        let asker = rig.reactor.owe(Owed::Start(Asker::Client(responder)));
        rig.reactor
            .done(Done::Started {
                name: "couch".to_string(),
                outcome: Err(Unmade::new(
                    "making the virtual pad `virtual` (generic): no uinput",
                )),
                asker,
            })
            .await;
        let refused = refusal(asked.await.unwrap());
        assert_eq!(refused.code, ErrorCode::SetupFailed);
        assert!(refused.message.contains("no uinput"));
        assert!(rig.reactor.setups.setup("couch").is_none());
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn a_pad_that_could_not_be_opened_again_is_waited_for_still() {
        let mut rig = rig().await;
        follow(&mut rig.reactor, 7, Phase::Held);
        // The sources go by name: the assist, then the primary.
        rig.reactor.setups.entries.get_mut("couch").unwrap().slots[1].returning = true;
        rig.reactor
            .done(Done::Returned {
                name: "couch".to_string(),
                setup: SetupId(7),
                id: "address:0a:1b:2c:3d:4e:14".to_string(),
                pad: None,
                token: None,
                refused: None,
            })
            .await;
        let slot = &rig.reactor.setups.entries["couch"].slots[1];
        assert!(!slot.returning && !slot.present);
        // For a setup that went meanwhile, there is nothing to do.
        rig.reactor
            .done(Done::Returned {
                name: "gone".to_string(),
                setup: SetupId(7),
                id: "address:0a:1b:2c:3d:4e:14".to_string(),
                pad: None,
                token: None,
                refused: None,
            })
            .await;
        rig.reactor.done(Done::Dropped(Vec::new())).await;
        assert_eq!(
            rig.reactor.setups.setup("couch").unwrap().phase,
            Phase::Held
        );
    }

    /// A pad as the input thread hands one back, where pads can be made.
    fn a_pad(test: &str, name: &str) -> Option<(ctrlassist_test::FakePad, Box<Pad>)> {
        if !ctrlassist_test::can_make_pads(test) {
            return None;
        }
        let fake = ctrlassist_test::FakePad::new(name, 0x1209, 0x8301).unwrap();
        // Once udev has given the seat its node, which on a busy machine
        // it hasn't yet as the node appears.
        assert!(ctrlassist_test::may_open_once_udev_is_done(
            fake.event_node(),
            true
        ));
        let pad = open(fake.event_node(), &Handed::default())
            .and_then(|fd| read(fd, fake.event_node(), &Database::parse("")))
            .unwrap();
        Some((fake, Box::new(pad)))
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn a_pad_the_input_thread_hands_back_is_let_go_whatever_became_of_its_setup() {
        const TEST: &str =
            "a_pad_the_input_thread_hands_back_is_let_go_whatever_became_of_its_setup";
        let mut rig = rig().await;
        follow(&mut rig.reactor, 7, Phase::Running);
        for slot in &mut rig.reactor.setups.entries.get_mut("couch").unwrap().slots {
            slot.present = true;
        }
        let Some((_fake, pad)) = a_pad(TEST, "Daemon Gone Pad") else {
            return;
        };
        // Gone from a setup the reactor follows: the setup is held.
        rig.reactor
            .reported(Report::PadGone {
                setup: SetupId(7),
                source: SourceId(0),
                pad,
            })
            .await;
        let held = rig.reactor.setups.setup("couch").unwrap();
        assert_eq!(held.phase, Phase::Held);
        assert!(!held.sources[0].present && held.sources[1].present);

        // Refused on its way back: the input thread has a pad there
        // still, so the place counts as filled.
        let (_fake, pad) = a_pad(TEST, "Daemon Refused Pad").unwrap();
        rig.reactor
            .reported(Report::PadRefused {
                setup: SetupId(7),
                source: SourceId(0),
                pad,
            })
            .await;
        assert_eq!(
            rig.reactor.setups.setup("couch").unwrap().phase,
            Phase::Running
        );

        // From a setup that has gone, either is only a pad to let go.
        for refused in [false, true] {
            let (_fake, pad) = a_pad(TEST, "Daemon Late Pad").unwrap();
            let (setup, source) = (SetupId(99), SourceId(0));
            rig.reactor
                .reported(if refused {
                    Report::PadRefused { setup, source, pad }
                } else {
                    Report::PadGone { setup, source, pad }
                })
                .await;
        }
        finish(&mut rig.reactor).await;
        assert_eq!(
            rig.reactor.setups.setup("couch").unwrap().phase,
            Phase::Running
        );
    }

    /// What a put says came of it for the setup running its profile:
    /// what taking the change cost, why it wasn't taken, or nothing for
    /// a change that is owed.
    type Updated = tokio::task::JoinHandle<Result<rpc::UpdateReport, Option<WireError>>>;

    /// Has `couch`'s setup take up its profile as it is kept now, as a
    /// client's put of it does once the profile is kept.
    async fn ask_update(rig: &mut Rig) -> Updated {
        let caller = Caller::new(rig.client.clone());
        let asked = tokio::spawn(async move {
            let request = rpc::PutProfileRequest {
                name: "couch".to_string(),
                toml: String::new(),
            };
            let kept = caller.call::<profile::Put>(&(), &request).await.unwrap();
            match (kept.taken, kept.untaken) {
                (Some(taken), _) => Ok(taken),
                (None, untaken) => {
                    assert_eq!(kept.owed, untaken.is_none(), "{untaken:?}");
                    Err(untaken)
                }
            }
        });
        let query = rig.puts.recv_async().await.unwrap();
        let Some(((), profile::Incoming::Put(_, responder))) =
            profile::Incoming::receive(query).await
        else {
            unreachable!("a put was asked")
        };
        rig.reactor.update_put("couch", responder).await;
        asked
    }

    /// What `couch`'s setup has noted of a change it didn't take, which
    /// it says for as long as it runs another text than is kept.
    fn behind(rig: &Rig) -> Option<String> {
        rig.reactor.setups.entries["couch"].untaken.clone()
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn an_update_waits_its_turn_and_a_buzz_needs_the_pad_there() {
        let mut rig = rig().await;
        follow(&mut rig.reactor, 7, Phase::Starting);
        // A change kept as it starts is owed, and the setup says so.
        let busy = ask_update(&mut rig).await.await.unwrap();
        assert_eq!(busy, Err(None));
        assert_eq!(
            behind(&rig).as_deref(),
            Some("it is starting, and takes the change once it has")
        );

        // Running, a change to another identity waits for the input
        // thread to hand the setup back, and a second one for the first.
        rig.reactor.setups.entries.get_mut("couch").unwrap().phase = Phase::Running;
        rig.reactor
            .profiles
            .put("couch", &format!("{PROFILE}identity = \"xbox\"\n"))
            .unwrap();
        let updating = ask_update(&mut rig).await;
        assert!(matches!(
            rig.reactor.setups.entries["couch"].stopping,
            Some(Waiting::Update(_))
        ));
        // The second is owed, and the setup says what it is doing,
        // which isn't stopping.
        let second = ask_update(&mut rig).await.await.unwrap();
        assert_eq!(second, Err(None));
        assert_eq!(
            behind(&rig).as_deref(),
            Some("it is restarting for an earlier change, and takes the change once it has")
        );
        drop(updating);

        // A buzz reaches a pad its setup holds, and no other.
        let pad = "address:0a:1b:2c:3d:4e:14";
        let level = Level { strong: 1, weak: 1 };
        let absent = rig
            .reactor
            .buzz("couch", pad, Some(level), false, 100)
            .unwrap_err();
        assert_eq!(absent.code, ErrorCode::PadDisconnected);
        for slot in &mut rig.reactor.setups.entries.get_mut("couch").unwrap().slots {
            slot.present = true;
        }
        rig.reactor
            .buzz("couch", pad, Some(level), false, 100)
            .unwrap();
        assert!(
            rig.reactor
                .buzz("couch", "address:other", Some(level), false, 100)
                .is_err()
        );
        assert!(
            rig.reactor
                .buzz("nothing", pad, Some(level), false, 100)
                .is_err()
        );
    }

    /// A stop asked while an update restarts a setup takes the update's
    /// place: the update is refused as a start stopped as it started is,
    /// the stop is answered once what the setup made is dropped, and
    /// nothing is started again, whether the input thread still has the
    /// setup, has handed it back to be dropped, or gave it up before the
    /// update was asked.
    #[tokio::test(flavor = "multi_thread")]
    async fn a_setup_stopped_as_it_restarts_stays_stopped() {
        let stopped = |outcome: Result<rpc::UpdateReport, Option<WireError>>| {
            let Err(Some(refusal)) = outcome else {
                unreachable!("expected a refusal, got {outcome:?}")
            };
            assert_eq!(refusal.code, ErrorCode::SetupFailed);
            assert_eq!(refusal.message, STOPPED);
        };
        let mut rig = rig().await;
        rig.reactor
            .profiles
            .put("couch", &format!("{PROFILE}identity = \"xbox\"\n"))
            .unwrap();

        // While the input thread still has it.
        follow(&mut rig.reactor, 7, Phase::Running);
        let updating = ask_update(&mut rig).await;
        assert!(matches!(
            rig.reactor.setups.entries["couch"].stopping,
            Some(Waiting::Update(_))
        ));
        let stopping = ask(&mut rig, true).await;
        stopped(updating.await.unwrap());
        assert!(matches!(
            rig.reactor.setups.entries["couch"].stopping,
            Some(Waiting::Stop(_))
        ));
        assert!(!stopping.is_finished(), "answered once it is dropped");
        // It is a stop like any other from here.
        let second = ask(&mut rig, true).await;
        assert_eq!(refusal(second.await.unwrap()).code, ErrorCode::SetupBusy);
        rig.reactor
            .reported(Report::Stopped(SetupId(7), handed_back()))
            .await;
        finish(&mut rig.reactor).await;
        stopping.await.unwrap().unwrap();
        assert!(rig.reactor.setups.setup("couch").is_none());
        assert_eq!(rig.reactor.book.user(PRIMARY), None);

        // Once it is handed back, as what it made is dropped.
        follow(&mut rig.reactor, 8, Phase::Running);
        let updating = ask_update(&mut rig).await;
        rig.reactor
            .reported(Report::Stopped(SetupId(8), handed_back()))
            .await;
        assert!(rig.reactor.setups.setup("couch").is_none());
        let stopping = ask(&mut rig, true).await;
        stopped(updating.await.unwrap());
        // Nothing is left of it for a second stop.
        let second = ask(&mut rig, true).await;
        assert_eq!(refusal(second.await.unwrap()).code, ErrorCode::UnknownSetup);
        finish(&mut rig.reactor).await;
        stopping.await.unwrap().unwrap();
        assert!(rig.reactor.setups.setup("couch").is_none());
        assert!(rig.reactor.setups.restarting.is_empty());

        // Failed before the update, which waits for what it made to be
        // dropped.
        follow(&mut rig.reactor, 9, Phase::Failed);
        rig.reactor
            .setups
            .entries
            .get_mut("couch")
            .unwrap()
            .retiring = true;
        let updating = ask_update(&mut rig).await;
        let stopping = ask(&mut rig, true).await;
        stopped(updating.await.unwrap());
        rig.reactor
            .done(Done::Retired {
                name: "couch".to_string(),
                setup: SetupId(9),
                waiting: None,
                shows: Vec::new(),
            })
            .await;
        stopping.await.unwrap().unwrap();
        assert!(rig.reactor.setups.setup("couch").is_none());
        assert!(rig.reactor.work.is_empty(), "nothing is started again");

        // A start asked afterwards is a start like any other.
        if !ctrlassist_test::can_make_pads("a_setup_stopped_as_it_restarts_stays_stopped") {
            return;
        }
        let starting = ask(&mut rig, false).await;
        finish(&mut rig.reactor).await;
        starting.await.unwrap().unwrap();
        let started = rig.reactor.setups.setup("couch").unwrap();
        assert_eq!(started.phase, Phase::Held);
    }

    /// What a node selects between is said in the profile's own words: a
    /// source or a mux by its name, a demux's output by name and number.
    #[test]
    fn a_node_s_choices_are_named_as_the_profile_names_them() {
        let full = include_str!("../../ctrlassist-protocol/tests/it/fixtures/full.toml");
        let named = choosers(&Profile::check(full).unwrap());
        let choices = |node: &str| -> Vec<&str> {
            let (_, choices) = named.iter().find(|(name, _)| name == node).unwrap();
            choices.iter().map(String::as_str).collect()
        };
        assert_eq!(choices("first"), ["one", "share.0"]);
        assert_eq!(choices("second"), ["two", "share.1"]);
        assert_eq!(choices("share"), ["0", "1"]);
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn an_update_of_a_failed_setup_starts_it_afresh() {
        if !ctrlassist_test::can_make_pads("an_update_of_a_failed_setup_starts_it_afresh") {
            return;
        }
        let mut rig = rig().await;
        follow(&mut rig.reactor, 7, Phase::Failed);
        let updating = ask_update(&mut rig).await;
        // Its pads aren't connected, so it starts held, on a setup of its
        // own making this time.
        finish(&mut rig.reactor).await;
        let updated = updating.await.unwrap().unwrap();
        assert!(updated.disruptive);
        let started = rig.reactor.setups.setup("couch").unwrap();
        assert_eq!(started.phase, Phase::Held);
        assert_ne!(started.start, 7, "started afresh, it is another start");
        assert_eq!(updated.start, started.start, "the answer names it");
        assert!(
            started.sinks[0]
                .node
                .as_deref()
                .is_some_and(|node| node != "/dev/input/event99")
        );
    }

    /// A profile of the same pads and virtual pad as [`PROFILE`], as a
    /// toggle.
    const TOGGLE: &str =
        "mode = \"toggle\"\nprimary = \"0a:1b:2c:3d:4e:14\"\nassist = \"model:054c:09cc\"\n";

    /// A graph as the input thread hands one back.
    fn graph_of(profile: &str) -> Box<NewGraph> {
        let graph = Graph::build(Profile::check(profile).unwrap().graph).unwrap();
        Box::new(NewGraph::new(graph, Vec::new(), Vec::new()))
    }

    /// How a setup's pads are kept from games is how they were taken,
    /// so a profile that asks for another way costs a start afresh,
    /// though its pads and its virtual pad are the same.
    #[tokio::test(flavor = "multi_thread")]
    async fn another_way_of_hiding_is_another_start() {
        let mut rig = rig().await;
        follow(&mut rig.reactor, 7, Phase::Held);
        assert_eq!(rig.reactor.setups.entries["couch"].hide, HideMode::Full);
        let said_again = format!("{PROFILE}hide = \"full\"\n");
        rig.reactor.profiles.put("couch", &said_again).unwrap();
        let updating = ask_update(&mut rig).await;
        assert!(
            rig.reactor.setups.entries["couch"].taking.is_some(),
            "the same way, said outright, is taken as it runs"
        );
        rig.reactor
            .reported(Report::GraphTaken {
                setup: SetupId(7),
                old: graph_of(PROFILE),
            })
            .await;
        finish(&mut rig.reactor).await;
        assert!(!updating.await.unwrap().unwrap().disruptive);
        let grabbed = format!("{PROFILE}hide = \"grab\"\n");
        rig.reactor.profiles.put("couch", &grabbed).unwrap();
        let updating = ask_update(&mut rig).await;
        assert!(
            matches!(
                rig.reactor.setups.entries["couch"].stopping,
                Some(Waiting::Update(_))
            ),
            "its pads would be taken another way"
        );
        drop(updating);
    }

    /// Where the pads behind a virtual pad take their haptics from is what
    /// the virtual pad was made with, so a profile that changes it costs a
    /// start afresh, and one that says it again is taken as it runs.
    #[tokio::test(flavor = "multi_thread")]
    async fn another_haptics_source_is_another_start() {
        let mut rig = rig().await;
        follow(&mut rig.reactor, 7, Phase::Held);
        let said_again = format!("{PROFILE}haptics-source = \"auto\"\n");
        rig.reactor.profiles.put("couch", &said_again).unwrap();
        let updating = ask_update(&mut rig).await;
        assert!(
            rig.reactor.setups.entries["couch"].taking.is_some(),
            "the same place, said outright, is taken as it runs"
        );
        rig.reactor
            .reported(Report::GraphTaken {
                setup: SetupId(7),
                old: graph_of(PROFILE),
            })
            .await;
        finish(&mut rig.reactor).await;
        assert!(!updating.await.unwrap().unwrap().disruptive);
        let sound = format!("{PROFILE}haptics-source = \"sound\"\n");
        rig.reactor.profiles.put("couch", &sound).unwrap();
        let updating = ask_update(&mut rig).await;
        assert!(
            matches!(
                rig.reactor.setups.entries["couch"].stopping,
                Some(Waiting::Update(_))
            ),
            "its pads would take their haptics from elsewhere"
        );
        drop(updating);
    }

    /// A virtual DualSense on Bluetooth is another thing to a game than one
    /// on a cable, so a profile that moves it costs a start afresh.
    #[tokio::test(flavor = "multi_thread")]
    async fn a_virtual_dualsense_moved_to_bluetooth_is_another_start() {
        let mut rig = rig().await;
        let dualsense = format!("{PROFILE}identity = \"dualsense\"\n");
        follow_as(&mut rig.reactor, 7, Phase::Held, &dualsense);
        rig.reactor.profiles.put("couch", &dualsense).unwrap();
        let updating = ask_update(&mut rig).await;
        assert!(
            rig.reactor.setups.entries["couch"].taking.is_some(),
            "the same virtual pad is taken as it runs"
        );
        rig.reactor
            .reported(Report::GraphTaken {
                setup: SetupId(7),
                old: graph_of(&dualsense),
            })
            .await;
        finish(&mut rig.reactor).await;
        assert!(!updating.await.unwrap().unwrap().disruptive);
        let moved = format!("{dualsense}bluetooth = true\n");
        rig.reactor.profiles.put("couch", &moved).unwrap();
        let updating = ask_update(&mut rig).await;
        assert!(
            matches!(
                rig.reactor.setups.entries["couch"].stopping,
                Some(Waiting::Update(_))
            ),
            "its virtual pad would be on Bluetooth"
        );
        drop(updating);
    }

    /// A setup's virtual pads are made for the Moonshine stream its pads
    /// are of, so a profile that brings it a pad of a stream they weren't
    /// made for, or leaves it none of the stream's they were, costs a start
    /// afresh. One of the stream's they were made for, by its user, is
    /// taken as the setup runs.
    #[tokio::test(flavor = "multi_thread")]
    async fn a_pad_of_a_stream_the_virtual_pads_were_not_made_for_is_another_start() {
        // A client's pad of this user's streams, named before it has ever
        // connected.
        let user = own_user().unwrap();
        let client = format!("00:11:{:02x}:{:02x}:00:00", (user >> 8) & 0xff, user & 0xff);
        let streamed = PROFILE.replace("0a:1b:2c:3d:4e:14", &client);
        let mut rig = rig().await;
        follow(&mut rig.reactor, 7, Phase::Held);
        rig.reactor.profiles.put("couch", &streamed).unwrap();
        let updating = ask_update(&mut rig).await;
        assert!(
            matches!(
                rig.reactor.setups.entries["couch"].stopping,
                Some(Waiting::Update(_))
            ),
            "its virtual pad is the desktop's"
        );
        drop(updating);

        // Made for another of the user's sessions.
        follow_as(&mut rig.reactor, 8, Phase::Held, &streamed);
        let session = format!("moonshine/{user}/a1b2c3d4/0");
        let entry = rig.reactor.setups.entries.get_mut("couch").unwrap();
        entry.stream = Stream::of_phys(&session).map(|(stream, _)| stream);
        let updating = ask_update(&mut rig).await;
        assert!(
            rig.reactor.setups.entries["couch"].taking.is_some(),
            "its virtual pad is the stream's user's"
        );
        rig.reactor
            .reported(Report::GraphTaken {
                setup: SetupId(8),
                old: graph_of(&streamed),
            })
            .await;
        finish(&mut rig.reactor).await;
        assert!(!updating.await.unwrap().unwrap().disruptive);
        rig.reactor.profiles.put("couch", PROFILE).unwrap();
        let updating = ask_update(&mut rig).await;
        assert!(
            matches!(
                rig.reactor.setups.entries["couch"].stopping,
                Some(Waiting::Update(_))
            ),
            "its virtual pad would be the desktop's"
        );
        drop(updating);
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn a_profile_of_the_same_virtual_pads_is_taken_as_the_setup_runs() {
        let mut rig = rig().await;
        follow(&mut rig.reactor, 7, Phase::Held);
        // Another mode, and another pad as the primary.
        let other = TOGGLE.replace("0a:1b:2c:3d:4e:14", "0a:1b:2c:3d:4e:15");
        rig.reactor.profiles.put("couch", &other).unwrap();
        assert!(rig.reactor.setups.entries["couch"].taking.is_none());

        let updating = ask_update(&mut rig).await;
        let entry = &rig.reactor.setups.entries["couch"];
        let taking = entry.taking.as_ref().unwrap();
        assert!(taking.sent && entry.stopping.is_none());
        // The sources go by name: the assist, then the primary.
        assert_eq!(taking.keep, [Some(0), None], "the assist's place is kept");
        // Until the input thread has the graph, the setup is as it was,
        // and nothing that goes by a pad's or a node's number is asked.
        let before = rig.reactor.setups.setup("couch").unwrap();
        assert_eq!(
            before.sources[1].pad.as_deref(),
            Some("address:0a:1b:2c:3d:4e:14")
        );
        let second = ask_update(&mut rig).await.await.unwrap();
        assert_eq!(second, Err(None), "owed, and taken after this one");
        let request = rpc::SelectRequest {
            name: "couch".to_string(),
            node: "mux".to_string(),
            choice: None,
        };
        let busy = rig.reactor.select(&request).unwrap_err();
        assert!(busy.message.contains("taking a change"), "{busy:?}");
        let level = Level { strong: 1, weak: 1 };
        let pad = "address:0a:1b:2c:3d:4e:14";
        rig.reactor.setups.entries.get_mut("couch").unwrap().slots[1].present = true;
        assert!(
            rig.reactor
                .buzz("couch", pad, Some(level), false, 100)
                .is_err()
        );
        rig.reactor.bring_back("couch", 0);
        assert!(!rig.reactor.setups.entries["couch"].slots[0].returning);
        // A pad sent for before the change, open only now, is let go.
        rig.reactor.setups.entries.get_mut("couch").unwrap().slots[1].present = false;
        rig.reactor
            .done(Done::Returned {
                name: "couch".to_string(),
                setup: SetupId(7),
                id: pad.to_string(),
                pad: None,
                token: None,
                refused: None,
            })
            .await;

        rig.reactor
            .reported(Report::GraphTaken {
                setup: SetupId(7),
                old: graph_of(PROFILE),
            })
            .await;
        finish(&mut rig.reactor).await;
        let updated = updating.await.unwrap().unwrap();
        assert!(!updated.disruptive);
        assert_eq!(updated.start, 7, "the start that took it");
        rig.reactor
            .reported(Report::Selected {
                setup: SetupId(7),
                node: NodeId(0),
                index: 0,
            })
            .await;
        let taken = rig.reactor.setups.setup("couch").unwrap();
        assert_eq!(taken.phase, Phase::Held, "it never stopped");
        assert_eq!(
            taken.start, 7,
            "a change taken as it runs is the same start"
        );
        assert_eq!(
            taken.sources[1].pad.as_deref(),
            Some("address:0a:1b:2c:3d:4e:15")
        );
        assert_eq!(taken.nodes[0].choices, ["primary", "assist"]);
        assert_eq!(taken.nodes[0].selected, 0);
        assert_eq!(
            taken.sinks[0].node.as_deref(),
            Some("/dev/input/event99"),
            "its virtual pad is the one it had"
        );
        // A pad it gave up that turns up open is let go.
        rig.reactor
            .done(Done::Returned {
                name: "couch".to_string(),
                setup: SetupId(7),
                id: pad.to_string(),
                pad: None,
                token: None,
                refused: None,
            })
            .await;
        // A report of a graph nobody waits for is only a graph to drop.
        rig.reactor
            .reported(Report::GraphTaken {
                setup: SetupId(7),
                old: graph_of(PROFILE),
            })
            .await;
        finish(&mut rig.reactor).await;
    }

    /// A change is of the profile's text as it was kept when the change
    /// was asked. A profile put again, or deleted, before the input
    /// thread has the graph is another than the setup comes to run, and
    /// the setup says so.
    #[tokio::test(flavor = "multi_thread")]
    async fn a_profile_put_again_while_a_change_is_taken_is_not_the_one_the_setup_runs() {
        /// The input thread has `couch`'s new graph, and the update is
        /// answered.
        async fn graph_taken(rig: &mut Rig, updating: Updated) {
            rig.reactor
                .reported(Report::GraphTaken {
                    setup: SetupId(7),
                    old: graph_of(PROFILE),
                })
                .await;
            finish(&mut rig.reactor).await;
            updating.await.unwrap().unwrap();
        }
        let stale = |rig: &Rig| rig.reactor.setups.entries["couch"].stale;
        let mut rig = rig().await;
        follow(&mut rig.reactor, 7, Phase::Held);
        rig.reactor.profiles.put("couch", TOGGLE).unwrap();
        rig.reactor.profile_changed("couch").await;
        assert!(stale(&rig));

        // Put again once the change is asked.
        let updating = ask_update(&mut rig).await;
        let later = format!("{TOGGLE}managed = true\n");
        rig.reactor.profiles.put("couch", &later).unwrap();
        rig.reactor.profile_changed("couch").await;
        graph_taken(&mut rig, updating).await;
        assert_eq!(rig.reactor.setups.entries["couch"].toml, TOGGLE);
        assert!(stale(&rig), "the kept profile is another than it took");

        // The one put meanwhile is owed, and the daemon set about it as
        // the first was taken, with nobody asking: a put now finds the
        // setup taking it, and is owed no more than that. With nothing
        // put meanwhile, it then runs what is kept, and says nothing of
        // being behind.
        let busy = ask_update(&mut rig).await.await.unwrap();
        assert_eq!(busy, Err(None));
        rig.reactor
            .reported(Report::GraphTaken {
                setup: SetupId(7),
                old: graph_of(TOGGLE),
            })
            .await;
        finish(&mut rig.reactor).await;
        assert_eq!(rig.reactor.setups.entries["couch"].toml, later);
        assert!(!stale(&rig), "it runs the kept profile again");
        assert_eq!(rig.reactor.setups.setup("couch").unwrap().behind, None);

        // Deleted once the change is asked.
        rig.reactor.profiles.put("couch", TOGGLE).unwrap();
        rig.reactor.profile_changed("couch").await;
        let updating = ask_update(&mut rig).await;
        rig.reactor.profiles.delete("couch").unwrap();
        rig.reactor.profile_changed("couch").await;
        graph_taken(&mut rig, updating).await;
        assert!(stale(&rig), "the profile it took is no longer kept");
        assert_eq!(
            rig.reactor.setups.setup("couch").unwrap().behind.as_deref(),
            Some("its profile is no longer kept")
        );
    }

    /// A put of a profile whose setup is on its way to something else is
    /// kept and answered at once, as owed: the client isn't kept waiting
    /// for a start, nor refused for when it asked.
    #[tokio::test(flavor = "multi_thread")]
    async fn a_put_for_a_busy_setup_is_kept_and_answered_as_owed() {
        let mut rig = rig().await;
        follow(&mut rig.reactor, 7, Phase::Starting);
        let caller = Caller::new(rig.client.clone());
        let asked = tokio::spawn(async move {
            let request = rpc::PutProfileRequest {
                name: "couch".to_string(),
                toml: TOGGLE.to_string(),
            };
            caller.call::<profile::Put>(&(), &request).await
        });
        let query = rig.puts.recv_async().await.unwrap();
        rig.reactor.profile_rpc(query).await;
        let kept = asked.await.unwrap().unwrap();
        assert_eq!(
            kept,
            rpc::PutReport {
                taken: None,
                untaken: None,
                owed: true,
            }
        );
        assert_eq!(rig.reactor.profiles.profile("couch").unwrap().toml, TOGGLE);
        assert_eq!(
            rig.reactor.setups.setup("couch").unwrap().behind.as_deref(),
            Some("it is starting, and takes the change once it has")
        );
    }

    /// A setup that is gone has let its pads go, so every other is asked
    /// to take up what it owes, as when a pad comes.
    #[tokio::test(flavor = "multi_thread")]
    async fn a_setup_gone_has_the_others_asked_for_what_they_owe() {
        let behind = |rig: &Rig| rig.reactor.setups.setup("couch").unwrap().behind;
        let mut rig = rig().await;
        follow(&mut rig.reactor, 7, Phase::Starting);
        rig.reactor.profiles.put("couch", TOGGLE).unwrap();
        rig.reactor.profile_changed("couch").await;
        assert_eq!(
            behind(&rig).as_deref(),
            Some("it hasn't taken the change yet")
        );
        // Another setup, stopped, has been handed back.
        rig.reactor
            .retired("solo".to_string(), SetupId(9), None)
            .await;
        assert_eq!(
            behind(&rig).as_deref(),
            Some("it is starting, and takes the change once it has")
        );
    }

    /// The daemon's own asking has nobody to answer: whatever comes of
    /// it is a line in the log, and none of it panics.
    #[tokio::test]
    async fn the_daemon_s_own_asking_for_an_update_is_answered_in_the_log() {
        let refusal = WireError::refusal(ErrorCode::PadInUse, "the pad is in use");
        for asker in [|| Updating::Reload, || Updating::Owed] {
            asker().ok(&taken(SetupId(7))).await;
            asker().err(&refusal).await;
            asker().stopped("couch").await;
            asker().owed().await;
        }
    }

    /// A change kept while its setup is on its way to something else is
    /// owed, not refused: the setup says what it is doing first, and why
    /// it runs another text than is kept for as long as it does.
    #[tokio::test(flavor = "multi_thread")]
    async fn a_change_kept_while_its_setup_is_busy_is_owed_and_the_setup_says_so() {
        let behind = |rig: &Rig| rig.reactor.setups.setup("couch").unwrap().behind;
        let mut rig = rig().await;
        follow(&mut rig.reactor, 7, Phase::Starting);
        assert_eq!(behind(&rig), None);
        rig.reactor.profiles.put("couch", TOGGLE).unwrap();
        rig.reactor.profile_changed("couch").await;
        // Nothing has said why yet.
        assert_eq!(
            behind(&rig).as_deref(),
            Some("it hasn't taken the change yet")
        );
        // The daemon's own asking isn't refused as a client's is.
        rig.reactor.retake("couch").await;
        assert_eq!(
            behind(&rig).as_deref(),
            Some("it is starting, and takes the change once it has")
        );
        assert!(rig.reactor.setups.entries["couch"].taking.is_none());
        // Every setup is asked as a pad comes, and this one still owes.
        rig.reactor.retake_all().await;
        assert!(behind(&rig).is_some());

        // Kept short of its pads, a running setup can't become it, and
        // isn't asked to.
        rig.reactor
            .profiles
            .put(
                "couch",
                "mode = \"toggle\"\nprimary = \"model:1209:0001\"\n",
            )
            .unwrap();
        rig.reactor.profile_changed("couch").await;
        assert_eq!(
            behind(&rig).as_deref(),
            Some("its profile is kept short of its pads")
        );
        rig.reactor.retake("couch").await;
        assert_eq!(
            behind(&rig).as_deref(),
            Some("its profile is kept short of its pads")
        );

        // Kept again as what it runs, it is behind nothing.
        rig.reactor.profiles.put("couch", TOGGLE).unwrap();
        rig.reactor.setups.entries.get_mut("couch").unwrap().toml = TOGGLE.to_string();
        rig.reactor.profile_changed("couch").await;
        assert_eq!(behind(&rig), None);
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn an_update_under_way_is_answered_whatever_becomes_of_the_setup() {
        let refused = |outcome: Result<rpc::UpdateReport, Option<WireError>>, code| {
            assert!(matches!(
                outcome,
                Err(Some(refusal)) if refusal.code == code
            ));
        };
        let mut rig = rig().await;
        rig.reactor.profiles.put("couch", TOGGLE).unwrap();

        // Refused by the input thread, which runs no such setup.
        follow(&mut rig.reactor, 7, Phase::Running);
        let updating = ask_update(&mut rig).await;
        rig.reactor
            .reported(Report::GraphRefused {
                setup: SetupId(7),
                graph: graph_of(TOGGLE),
            })
            .await;
        refused(updating.await.unwrap(), ErrorCode::Internal);

        // Failed as it took it.
        let updating = ask_update(&mut rig).await;
        rig.reactor
            .reported(Report::Failed(SetupId(7), handed_back()))
            .await;
        refused(updating.await.unwrap(), ErrorCode::SetupFailed);
        finish(&mut rig.reactor).await;
        rig.reactor.setups.entries.remove("couch");

        // Stopped with the report of the graph lost.
        follow(&mut rig.reactor, 8, Phase::Running);
        let updating = ask_update(&mut rig).await;
        rig.reactor
            .reported(Report::Stopped(SetupId(8), handed_back()))
            .await;
        refused(updating.await.unwrap(), ErrorCode::SetupBusy);
        finish(&mut rig.reactor).await;

        // Asked to stop while the pads a change brings were being opened:
        // the graph isn't sent, and the pads are let go.
        follow(&mut rig.reactor, 9, Phase::Running);
        let updating = ask_update(&mut rig).await;
        let entry = rig.reactor.setups.entries.get_mut("couch").unwrap();
        entry.taking.as_mut().unwrap().sent = false;
        let stopping = ask(&mut rig, true).await;
        let graph = Graph::build(Profile::check(TOGGLE).unwrap().graph).unwrap();
        rig.reactor
            .done(Done::Retaken {
                name: "couch".to_string(),
                setup: SetupId(9),
                graph: Box::new(graph),
                ids: vec![None, None],
                pads: vec![None, None],
                refused: None,
            })
            .await;
        refused(updating.await.unwrap(), ErrorCode::SetupBusy);
        rig.reactor
            .reported(Report::Stopped(SetupId(9), handed_back()))
            .await;
        finish(&mut rig.reactor).await;
        stopping.await.unwrap().unwrap();

        // For a setup that has gone, either report is only a graph to drop.
        rig.reactor
            .reported(Report::GraphRefused {
                setup: SetupId(99),
                graph: graph_of(TOGGLE),
            })
            .await;
        rig.reactor
            .reported(Report::GraphTaken {
                setup: SetupId(99),
                old: graph_of(TOGGLE),
            })
            .await;
        finish(&mut rig.reactor).await;
        assert!(rig.reactor.setups.setup("couch").is_none());
    }

    /// A pad stays with the setup wherever the new profile has a use for
    /// it: under its source's name, under another name, or as a pad
    /// another source could mean.
    #[test]
    fn a_change_keeps_each_pad_the_new_profile_has_a_use_for() {
        let slot = |name: &str, wanted: &str, pad: Option<&str>| Slot {
            present: pad.is_some(),
            ..Slot::new(
                name.to_string(),
                PadRef::parse(wanted).unwrap(),
                pad.map(str::to_string),
            )
        };
        let a = "address:0a:1b:2c:3d:4e:14";
        let b = "address:0a:1b:2c:3d:4e:15";
        let has = [slot("primary", a, Some(a)), slot("assist", b, Some(b))];
        let book = Book::new(Vec::new());
        let plan = |primary: &str, assist: &str| {
            let toml =
                format!("mode = \"priority\"\nprimary = \"{primary}\"\nassist = \"{assist}\"\n");
            Profile::check(&toml).unwrap()
        };
        let bound = |plan: &Plan| {
            let (slots, keep) = rebind(&book, "couch", &has, plan).unwrap();
            let pads: Vec<Option<String>> = slots.into_iter().map(|slot| slot.pad).collect();
            (pads, keep)
        };
        // The preset's sources are the assist, then the primary, by name.
        let same = bound(&plan(a, b));
        assert_eq!(same.1, [Some(1), Some(0)]);
        // The two change parts: each pad is kept, under the other name.
        let swapped = bound(&plan(b, a));
        assert_eq!(swapped.1, [Some(0), Some(1)]);
        assert_eq!(swapped.0, [Some(a.to_string()), Some(b.to_string())]);
        // Another pad as the assist: the primary's is kept, the assist's
        // given up, and the new one named though it was never seen.
        let c = "address:0a:1b:2c:3d:4e:16";
        let other = bound(&plan(a, c));
        assert_eq!(other.1, [None, Some(0)]);
        assert_eq!(other.0, [Some(c.to_string()), Some(a.to_string())]);
        // One pad as both is no profile at all.
        let both = format!("mode = \"priority\"\nprimary = \"{c}\"\nassist = \"{c}\"\n");
        let refused = Profile::check(&both).unwrap_err();
        assert_eq!(refused.at, "source.primary.pad");
    }

    /// A node carries on from the one of its name, and what it selected
    /// is found among its choices by what the profile calls it.
    #[test]
    fn a_node_carries_on_from_the_one_of_its_name() {
        let names = |names: &[&str]| names.iter().map(ToString::to_string).collect::<Vec<_>>();
        let old = vec![
            ("mux".to_string(), names(&["primary", "assist"])),
            ("gone".to_string(), names(&["0", "1"])),
        ];
        let new = vec![
            ("added".to_string(), names(&["0", "1"])),
            ("mux".to_string(), names(&["assist", "third", "primary"])),
        ];
        assert_eq!(
            carry(&old, &new),
            [None, Some((NodeId(0), vec![Some(2), Some(0)]))]
        );
    }

    /// [`PROFILE`]'s primary.
    const PRIMARY: &str = "address:0a:1b:2c:3d:4e:14";
    /// A pad of the model [`PROFILE`]'s assist wants.
    const ASSIST: &str = "address:0a:1b:2c:3d:4e:20";

    /// One of those two connecting on `node`, which nothing can open
    /// (none of these tests makes a pad), on [its anchor](anchor_of).
    fn connecting(id: &str, node: &str) -> Found {
        let address = id.strip_prefix("address:").unwrap();
        Found {
            node: PathBuf::from(node),
            syspath: place(id, node),
            identifiers: ctrlassist_device::Identifiers {
                name: "Wireless Controller".to_string(),
                bus: 3,
                vendor: 0x054c,
                product: if id == ASSIST { 0x09cc } else { 0x0ce6 },
                version: 1,
                address: Some(address.to_string()),
                serial: None,
                port: None,
            },
            anchor: Some(anchor_of(id)),
        }
    }

    /// The place in sysfs of the pad `id`'s node at `node`, as it
    /// [connects](connecting) on it.
    fn place(id: &str, node: &str) -> PathBuf {
        anchor_of(id).path.join(node.trim_start_matches('/'))
    }

    /// A start's making, done with no pads opened and no virtual pads.
    fn made_without_pads() -> Result<Made, Unmade> {
        Ok(Made {
            setup: handed_back(),
            nodes: Vec::new(),
            pads: vec![(false, None); 2],
            listed: vec![None; 2],
            presents: Vec::new(),
            stream: None,
        })
    }

    /// Another pad of [`PRIMARY`]'s model.
    const OTHER: &str = "address:0a:1b:2c:3d:4e:21";

    /// A toggle whose primary and assist are named as given.
    fn toggle(primary: &str, assist: &str) -> Plan {
        let toml = format!("mode = \"toggle\"\nprimary = \"{primary}\"\nassist = \"{assist}\"\n");
        Profile::check(&toml).unwrap()
    }

    /// The pad each source of `slots` has, in the plan's order: the
    /// assist's, then the primary's.
    fn pads_of(slots: &[Slot]) -> Vec<Option<&str>> {
        slots.iter().map(|slot| slot.pad.as_deref()).collect()
    }

    /// A pad that comes closed to this user is said closed from the first,
    /// and open once udev reports its node changed and it is. Nothing is
    /// closed to root, who is shown nothing.
    #[tokio::test(flavor = "multi_thread")]
    async fn a_pad_that_comes_closed_is_said_so_and_open_as_its_node_changes() {
        use std::os::unix::fs::PermissionsExt as _;

        let dir = tempfile::tempdir().unwrap();
        let node = dir.path().join("no-event9");
        std::fs::write(&node, b"").unwrap();
        let mode = |mode| std::fs::set_permissions(&node, std::fs::Permissions::from_mode(mode));
        mode(0).unwrap();
        if !closed_to_us(&node, &Handed::default()) {
            return;
        }
        let node = node.to_str().unwrap();
        let mut rig = rig().await;
        rig.reactor
            .saw(Seen::Arrived(connecting(PRIMARY, node)))
            .await;
        assert!(rig.reactor.book.pad(PRIMARY).unwrap().closed);

        mode(0o600).unwrap();
        rig.reactor
            .saw(Seen::Arrived(connecting(PRIMARY, node)))
            .await;
        assert!(!rig.reactor.book.pad(PRIMARY).unwrap().closed);

        mode(0).unwrap();
        rig.reactor
            .saw(Seen::Arrived(connecting(PRIMARY, node)))
            .await;
        assert!(rig.reactor.book.pad(PRIMARY).unwrap().closed);
    }

    /// A profile isn't one that would run for a pad whose node this user
    /// may not open, named exactly or by its model, and is once the node
    /// is open to it. Nothing is closed to root, who is shown nothing.
    #[tokio::test(flavor = "multi_thread")]
    async fn a_pad_closed_to_this_user_is_none_to_start_for_until_it_is_open() {
        use std::os::unix::fs::PermissionsExt as _;

        let dir = tempfile::tempdir().unwrap();
        let node = dir.path().join("no-event9");
        std::fs::write(&node, b"").unwrap();
        let mode = |mode| std::fs::set_permissions(&node, std::fs::Permissions::from_mode(mode));
        mode(0).unwrap();
        // A node that isn't there is not one closed to anybody.
        let none = Handed::default();
        assert!(!closed_to_us(Path::new("/nowhere/event1"), &none));
        if !closed_to_us(&node, &none) {
            return;
        }
        let primary = PRIMARY.strip_prefix("address:").unwrap();
        let model = "model:054c:0ce6";
        let mut rig = rig().await;
        rig.reactor
            .book
            .arrived(&connecting(PRIMARY, node.to_str().unwrap()));
        rig.reactor
            .book
            .arrived(&connecting(OTHER, "/nowhere/event2"));
        assert!(!rig.reactor.ready(&toggle(primary, model)));
        assert!(!rig.reactor.ready(&toggle(model, model)));

        mode(0o600).unwrap();
        assert!(rig.reactor.ready(&toggle(primary, model)));
        assert!(rig.reactor.ready(&toggle(model, model)));

        // A seat changing hands closes and opens a pad with no word of
        // the pad's: each is asked of again, and what is published of it
        // follows.
        assert!(!rig.reactor.book.pad(PRIMARY).unwrap().closed);
        mode(0).unwrap();
        rig.reactor.saw(Seen::SeatChanged).await;
        assert!(rig.reactor.book.pad(PRIMARY).unwrap().closed);
        assert!(!rig.reactor.book.pad(OTHER).unwrap().closed);
        mode(0o600).unwrap();
        rig.reactor.saw(Seen::SeatChanged).await;
        assert!(!rig.reactor.book.pad(PRIMARY).unwrap().closed);
    }

    /// A node closed to this user that was handed over open is opened
    /// from what was handed, each opening a descriptor of its own, and is
    /// no pad closed to the user; let go of, it is closed again. Nothing
    /// is closed to root, who is shown nothing.
    #[test]
    fn a_node_handed_over_open_is_opened_though_its_path_is_closed() {
        use std::os::unix::fs::PermissionsExt as _;

        let dir = tempfile::tempdir().unwrap();
        let node = dir.path().join("no-event9");
        std::fs::write(&node, b"").unwrap();
        let kept = OwnedFd::from(File::open(&node).unwrap());
        std::fs::set_permissions(&node, std::fs::Permissions::from_mode(0o000)).unwrap();
        let handed = Handed::default();
        if !closed_to_us(&node, &handed) {
            return;
        }
        assert!(open(&node, &handed).is_err());

        handed.hand(1, node.clone(), kept);
        assert!(!closed_to_us(&node, &handed));
        let (first, second) = (open(&node, &handed).unwrap(), open(&node, &handed).unwrap());
        let on = |fd: &OwnedFd| {
            let stat = rustix::fs::fstat(fd).unwrap();
            (stat.st_dev, stat.st_ino)
        };
        assert_eq!(on(&first), on(&second));
        assert_ne!(
            std::os::fd::AsRawFd::as_raw_fd(&first),
            std::os::fd::AsRawFd::as_raw_fd(&second)
        );

        handed.let_go(2, std::slice::from_ref(&node));
        assert!(!closed_to_us(&node, &handed), "another stream's to let go");
        handed.let_go(1, std::slice::from_ref(&node));
        assert!(closed_to_us(&node, &handed) && open(&node, &handed).is_err());
    }

    /// A running setup waiting for a pad by its model doesn't take one
    /// that connects closed to this user, and takes it once it is open:
    /// as udev reports its node changed, as a rule that gives it to the
    /// user late has it, or as a seat changes hands. Nothing is closed to
    /// root, who is shown nothing.
    #[tokio::test(flavor = "multi_thread")]
    async fn a_running_setup_takes_a_pad_it_waits_for_once_that_is_open() {
        use std::os::unix::fs::PermissionsExt as _;

        let dir = tempfile::tempdir().unwrap();
        let node = dir.path().join("no-event9");
        std::fs::write(&node, b"").unwrap();
        let mode = |mode| std::fs::set_permissions(&node, std::fs::Permissions::from_mode(mode));
        mode(0).unwrap();
        if !closed_to_us(&node, &Handed::default()) {
            return;
        }
        let node = node.to_str().unwrap();
        let waiting = |rig: &Rig| rig.reactor.setups.entries["couch"].slots[0].pad.clone();
        for seat in [false, true] {
            mode(0).unwrap();
            let mut rig = rig().await;
            follow(&mut rig.reactor, 7, Phase::Running);
            rig.reactor
                .saw(Seen::Arrived(connecting(ASSIST, node)))
                .await;
            assert_eq!(waiting(&rig), None, "closed, seat {seat}");

            mode(0o600).unwrap();
            rig.reactor
                .saw(if seat {
                    Seen::SeatChanged
                } else {
                    Seen::Arrived(connecting(ASSIST, node))
                })
                .await;
            assert_eq!(waiting(&rig).as_deref(), Some(ASSIST), "open, seat {seat}");
            finish(&mut rig.reactor).await;
        }
    }

    /// A pad a held setup names that comes back closed to this user, as a
    /// stream's pad does until its host hands it over, isn't opened then,
    /// which would fail: it is brought back once it is open.
    #[tokio::test(flavor = "multi_thread")]
    async fn a_named_pad_closed_to_this_user_is_brought_back_once_it_is_open() {
        use std::os::unix::fs::PermissionsExt as _;

        let dir = tempfile::tempdir().unwrap();
        // Named as no input device is: whose stream a node is, is read from
        // sysfs by its name.
        let node = dir.path().join("no-event9");
        std::fs::write(&node, b"").unwrap();
        let mode = |mode| std::fs::set_permissions(&node, std::fs::Permissions::from_mode(mode));
        mode(0).unwrap();
        if !closed_to_us(&node, &Handed::default()) {
            return;
        }
        let mut rig = rig().await;
        rig.reactor
            .book
            .arrived(&connecting(PRIMARY, node.to_str().unwrap()));
        follow(&mut rig.reactor, 7, Phase::Held);
        let returning =
            |rig: &Rig, source: usize| rig.reactor.setups.entries["couch"].slots[source].returning;
        let source = (rig.reactor.setups.entries["couch"].slots.iter())
            .position(|slot| slot.pad.as_deref() == Some(PRIMARY))
            .unwrap();

        rig.reactor.bring_back("couch", source);
        assert!(!returning(&rig, source), "closed, it isn't opened");

        mode(0o600).unwrap();
        rig.reactor.bring_back("couch", source);
        assert!(returning(&rig, source), "open, it is");
        finish(&mut rig.reactor).await;
    }

    /// Each pad a part names exactly is that part's: a part named by
    /// model takes the first of the model to have connected among the
    /// pads left, though it comes first by name. Two parts of one model
    /// take a pad each, in the order of their names; one short is
    /// waited for.
    #[tokio::test(flavor = "multi_thread")]
    async fn a_pad_named_exactly_is_that_part_s_whatever_the_order() {
        let primary = PRIMARY.strip_prefix("address:").unwrap();
        let model = "model:054c:0ce6";
        let mut rig = rig().await;
        // The pad the primary names connected first.
        rig.reactor
            .book
            .arrived(&connecting(PRIMARY, "/nowhere/event1"));
        let exact = toggle(primary, model);
        // With only that pad, the assist is one short: waited for, and
        // the profile isn't one that would run if started now.
        assert!(!rig.reactor.ready(&exact));
        let slots = rig.reactor.bind("couch", &exact).unwrap();
        assert_eq!(pads_of(&slots), [None, Some(PRIMARY)]);
        rig.reactor.book.release("couch");

        rig.reactor
            .book
            .arrived(&connecting(OTHER, "/nowhere/event2"));
        assert!(rig.reactor.ready(&exact));
        let slots = rig.reactor.bind("couch", &exact).unwrap();
        assert_eq!(pads_of(&slots), [Some(OTHER), Some(PRIMARY)]);
        rig.reactor.book.release("couch");

        // Two parts of the model: the assist, first by name, takes the
        // first to have connected.
        let both = toggle(model, model);
        assert!(rig.reactor.ready(&both));
        let slots = rig.reactor.bind("couch", &both).unwrap();
        assert_eq!(pads_of(&slots), [Some(PRIMARY), Some(OTHER)]);
        rig.reactor.book.release("couch");
        rig.reactor.book.left(&place(OTHER, "/nowhere/event2"));
        assert!(!rig.reactor.ready(&both));
        let slots = rig.reactor.bind("couch", &both).unwrap();
        assert_eq!(pads_of(&slots), [Some(PRIMARY), None]);
    }

    /// A running setup that takes a profile naming exactly a pad it has
    /// under a part named by model gives that pad to the part that names
    /// it, and finds the model's part another.
    #[test]
    fn a_change_gives_a_pad_named_exactly_to_the_part_that_names_it() {
        let primary = PRIMARY.strip_prefix("address:").unwrap();
        let other = OTHER.strip_prefix("address:").unwrap();
        let model = "model:054c:0ce6";
        let slot = |name: &str, wanted: &str, pad: &str| Slot {
            present: true,
            ..Slot::new(
                name.to_string(),
                PadRef::parse(wanted).unwrap(),
                Some(pad.to_string()),
            )
        };
        // The assist, by model, has the pad the primary is to name.
        let has = [
            slot("assist", model, PRIMARY),
            slot("primary", other, OTHER),
        ];
        let mut book = Book::new(Vec::new());
        for (pad, node) in [(PRIMARY, "/nowhere/event1"), (OTHER, "/nowhere/event2")] {
            book.arrived(&connecting(pad, node));
            book.claim(pad, "couch");
        }
        let (slots, keep) = rebind(&book, "couch", &has, &toggle(primary, model)).unwrap();
        assert_eq!(pads_of(&slots), [Some(OTHER), Some(PRIMARY)]);
        assert_eq!(keep, [Some(1), Some(0)], "both pads stay open");
    }

    /// A pad that connects while its setup starts has nowhere to go
    /// until the setup runs; then it is taken, whether the setup named
    /// it or it fits a place still without a pad.
    #[tokio::test(flavor = "multi_thread")]
    async fn a_pad_that_connects_while_its_setup_starts_is_taken_once_it_has() {
        let mut rig = rig().await;
        follow(&mut rig.reactor, 7, Phase::Starting);
        for (id, node) in [(PRIMARY, "/nowhere/event1"), (ASSIST, "/nowhere/event2")] {
            rig.reactor.book.arrived(&connecting(id, node));
            rig.reactor.pad_arrived(id, true).await;
        }
        // The sources go by name: the assist, then the primary.
        let entry = &rig.reactor.setups.entries["couch"];
        assert!(entry.slots.iter().all(|slot| !slot.returning));
        assert_eq!(entry.slots[0].pad, None, "the assist's waits for the start");
        assert_eq!(rig.reactor.book.user(PRIMARY), Some("couch"), "named");
        assert_eq!(rig.reactor.book.user(ASSIST), None);

        let asker = rig.reactor.owe(Owed::Start(Asker::Daemon));
        rig.reactor
            .done(Done::Started {
                name: "couch".to_string(),
                outcome: made_without_pads(),
                asker,
            })
            .await;
        let entry = &rig.reactor.setups.entries["couch"];
        assert_eq!(entry.phase, Phase::Held);
        assert_eq!(entry.slots[0].pad.as_deref(), Some(ASSIST));
        assert_eq!(rig.reactor.book.user(ASSIST), Some("couch"));
        assert!(
            entry.slots.iter().all(|slot| slot.returning),
            "each is being opened"
        );
        // Nothing is there to open: each is waited for still.
        finish(&mut rig.reactor).await;
        let entry = &rig.reactor.setups.entries["couch"];
        assert!(
            entry
                .slots
                .iter()
                .all(|slot| !slot.returning && !slot.present)
        );
    }

    /// A pad a stream handed over is told by its event node among the
    /// pads connected: known by the name the daemon has it by, or none
    /// the book will have, where the daemon sets it aside or takes it for
    /// no pad.
    #[test]
    fn a_pad_a_stream_handed_over_is_told_by_its_node_among_the_pads_connected() {
        use crate::streams::Verdict;

        let pad = connecting(PRIMARY, "/dev/input/event5");
        let marked = |marker: &str| {
            let mut found = connecting(OTHER, "/dev/input/event6");
            found.identifiers.port = Some(format!("{marker}1/0"));
            found
        };
        let handed = |node: &str| vec![PathBuf::from("/dev/hidraw1"), PathBuf::from(node)];
        let connected = [pad, marked(ctrlassist_device::OWN_MARKER)];
        assert_eq!(
            stranger(&handed("/dev/input/event5"), &connected, false),
            Some(Verdict::Known(PRIMARY.to_string()))
        );
        // The daemon's own; and a node that is no pad's the daemon has, which
        // it can say nothing of.
        assert_eq!(
            stranger(&handed("/dev/input/event6"), &connected, false),
            Some(Verdict::Aside)
        );
        assert_eq!(
            stranger(&handed("/dev/input/event7"), &connected, false),
            None
        );
        // A test's pad, unless the daemon takes those.
        let connected = [marked(ctrlassist_device::TEST_MARKER)];
        assert_eq!(
            stranger(&handed("/dev/input/event6"), &connected, false),
            Some(Verdict::Aside)
        );
        assert!(matches!(
            stranger(&handed("/dev/input/event6"), &connected, true),
            Some(Verdict::Known(_))
        ));
    }

    /// A stream is told of each pad it asks about once the book knows the
    /// pad: that a setup has it, with the setup's virtual pad named first,
    /// or that none does; once, and again when that changes. A pad the
    /// book hasn't heard of is not answered for.
    #[tokio::test(flavor = "multi_thread")]
    async fn a_stream_is_told_which_of_its_pads_a_setup_has_and_named_its_virtual_pad() {
        use ctrlassist_protocol::stream::{FromHost, ToHost};

        use crate::streams::Said;

        let mut rig = rig().await;
        let handed = rig.reactor.book.handed();
        let (say, mut sent) = tokio::sync::mpsc::unbounded_channel();
        let mut told =
            move || -> Vec<ToHost> { std::iter::from_fn(|| sent.try_recv().ok()).collect() };
        let tag = "moonshine/1000/moonshine/".to_string();
        rig.reactor
            .streams
            .said(Said::Connected(1, tag, None, say), &handed);
        for (index, pad) in [(0, PRIMARY), (1, ASSIST), (2, OTHER)] {
            let asks = FromHost::Pad {
                index,
                address: pad.strip_prefix("address:").unwrap().to_string(),
            };
            let waited = rig
                .reactor
                .streams
                .said(Said::Message(1, asks, None), &handed);
            assert_eq!(waited.as_deref(), Some(pad));
        }
        // The book has heard of none of them yet.
        rig.reactor.tell_streams();
        assert_eq!(told(), []);

        // A setup starting has the primary, named, and not yet the assist.
        follow(&mut rig.reactor, 7, Phase::Starting);
        for (id, node) in [(PRIMARY, "/nowhere/event1"), (ASSIST, "/nowhere/event2")] {
            rig.reactor.book.arrived(&connecting(id, node));
            rig.reactor.pad_arrived(id, true).await;
        }
        rig.reactor.tell_streams();
        rig.reactor.tell_streams();
        assert_eq!(
            told(),
            [
                ToHost::Output {
                    path: PathBuf::from("/dev/input/event99")
                },
                ToHost::Claim { index: 0 },
                ToHost::Keep { index: 1 },
            ]
        );

        // The setup gone, its pad is the stream's again.
        rig.reactor.setups.entries.remove("couch");
        rig.reactor.book.release("couch");
        rig.reactor.tell_streams();
        assert_eq!(told(), [ToHost::Keep { index: 0 }]);

        // A pad the daemon can't read yet, its nodes still being handed
        // over, is not answered for until it can.
        rig.reactor
            .book
            .arrived(&connecting(OTHER, "/nowhere/event3"));
        let (node, at) = (
            Path::new("/nowhere/event3"),
            place(OTHER, "/nowhere/event3"),
        );
        rig.reactor.book.set_closed(node, &at, true);
        rig.reactor.tell_streams();
        assert_eq!(told(), []);
        rig.reactor.book.set_closed(node, &at, false);
        rig.reactor.tell_streams();
        assert_eq!(told(), [ToHost::Keep { index: 2 }]);
        rig.reactor.book.left(&at);

        // A pad the book never hears of, found to be none it will have,
        // is the stream's too.
        let asks = FromHost::Pad {
            index: 3,
            address: "0a:1b:2c:3d:4e:99".to_string(),
        };
        rig.reactor
            .streams
            .said(Said::Message(1, asks, None), &handed);
        rig.reactor.tell_streams();
        assert_eq!(told(), []);
        rig.reactor
            .done(Done::Stranger {
                stream: 1,
                index: 3,
                verdict: Some(crate::streams::Verdict::Aside),
            })
            .await;
        rig.reactor.tell_streams();
        assert_eq!(told(), [ToHost::Keep { index: 3 }]);
    }

    /// A pad a stream asks about by an address the kernel writes in other
    /// capitals, as it does a Switch Pro Controller's, is answered for all
    /// the same, by the name the book has it by.
    #[tokio::test(flavor = "multi_thread")]
    async fn a_stream_s_pad_the_kernel_names_in_other_capitals_is_answered_for() {
        use ctrlassist_protocol::stream::{FromHost, ToHost};

        use crate::streams::Said;

        let mut rig = rig().await;
        let handed = rig.reactor.book.handed();
        let (say, mut sent) = tokio::sync::mpsc::unbounded_channel();
        let tag = "moonshine/1000/a1b2c3d4/".to_string();
        rig.reactor
            .streams
            .said(Said::Connected(1, tag, None, say), &handed);
        let mut pad = connecting(OTHER, "/nowhere/event-capitals");
        pad.identifiers.address = Some("0A:1B:2C:3D:4E:21".to_string());
        rig.reactor.book.arrived(&pad);
        let asks = FromHost::Pad {
            index: 0,
            address: "0a:1b:2c:3d:4e:21".to_string(),
        };
        let waited = rig
            .reactor
            .streams
            .said(Said::Message(1, asks, None), &handed);
        assert_eq!(
            rig.reactor.book.known_as(&waited.unwrap()),
            "address:0A:1B:2C:3D:4E:21"
        );
        rig.reactor.tell_streams();
        let told: Vec<ToHost> = std::iter::from_fn(|| sent.try_recv().ok()).collect();
        assert_eq!(told, [ToHost::Keep { index: 0 }]);
    }

    /// A setup stopped to start again keeps its stream's pads until it
    /// has: the stream is told neither that no setup has them nor of the
    /// virtual pads about to go. A restart given up for a stop lets them go.
    #[tokio::test(flavor = "multi_thread")]
    async fn a_restart_keeps_a_stream_s_pads_until_it_has_started_again() {
        use ctrlassist_protocol::stream::{FromHost, ToHost};

        use crate::streams::Said;

        let mut rig = rig().await;
        let handed = rig.reactor.book.handed();
        let (say, mut sent) = tokio::sync::mpsc::unbounded_channel();
        let mut told =
            move || -> Vec<ToHost> { std::iter::from_fn(|| sent.try_recv().ok()).collect() };
        let tag = "moonshine/1000/a1b2c3d4/".to_string();
        rig.reactor
            .streams
            .said(Said::Connected(1, tag, None, say), &handed);
        rig.reactor
            .book
            .arrived(&connecting(PRIMARY, "/nowhere/event1"));
        let asks = FromHost::Pad {
            index: 0,
            address: PRIMARY.strip_prefix("address:").unwrap().to_string(),
        };
        rig.reactor
            .streams
            .said(Said::Message(1, asks, None), &handed);
        follow(&mut rig.reactor, 7, Phase::Running);
        rig.reactor.tell_streams();
        let named = ToHost::Output {
            path: PathBuf::from("/dev/input/event99"),
        };
        assert_eq!(told(), [named, ToHost::Claim { index: 0 }]);

        // Another identity is another start. A stream that asks about the
        // pad meanwhile is told the setup has it, and not named the virtual
        // pad about to go.
        let xbox = format!("{PROFILE}identity = \"xbox\"\n");
        rig.reactor.profiles.put("couch", &xbox).unwrap();
        let updating = ask_update(&mut rig).await;
        let (say, mut sent) = tokio::sync::mpsc::unbounded_channel();
        let tag = "moonshine/1000/e5f6a7b8/".to_string();
        rig.reactor
            .streams
            .said(Said::Connected(2, tag, None, say), &handed);
        let asks = FromHost::Pad {
            index: 0,
            address: PRIMARY.strip_prefix("address:").unwrap().to_string(),
        };
        rig.reactor
            .streams
            .said(Said::Message(2, asks, None), &handed);
        rig.reactor.tell_streams();
        let other: Vec<ToHost> = std::iter::from_fn(|| sent.try_recv().ok()).collect();
        assert_eq!(other, [ToHost::Claim { index: 0 }]);
        rig.reactor
            .reported(Report::Stopped(SetupId(7), handed_back()))
            .await;
        rig.reactor.tell_streams();
        assert_eq!(rig.reactor.book.user(PRIMARY), None);
        assert_eq!(told(), [], "the pad is the setup's until it starts again");
        assert!(sent.try_recv().is_err());

        let stopping = ask(&mut rig, true).await;
        finish(&mut rig.reactor).await;
        stopping.await.unwrap().unwrap();
        assert!(updating.await.unwrap().is_err());
        rig.reactor.tell_streams();
        assert_eq!(told(), [ToHost::Keep { index: 0 }]);
        assert!(rig.reactor.setups.resuming.is_empty());
    }

    /// A setup's virtual pads serve a stream's pads by the stream's user:
    /// made for another of the user's sessions, or for one named before
    /// its pad had connected, they are that user's as much, and the setup
    /// goes on. Made for no stream, or for another user's, they serve no
    /// pad of a stream's; made for a stream, no pad of none.
    #[test]
    fn virtual_pads_serve_a_stream_s_pads_by_its_user() {
        let of = |phys: &str| Stream::of_phys(phys).map(|(stream, _)| stream);
        let session = of("moonshine/1000/a1b2c3d4/0");
        let next = of("moonshine/1000/e5f6a7b8/0");
        let named = Stream::of_named("address:00:11:03:e8:00:00", 1000);
        let another = of("moonshine/1001/e5f6a7b8/0");
        assert!(serves(session.as_ref(), next.as_ref()));
        assert!(serves(named.as_ref(), next.as_ref()));
        assert!(serves(None, None));
        assert!(!serves(None, next.as_ref()));
        assert!(!serves(another.as_ref(), next.as_ref()));
        assert!(!serves(session.as_ref(), None));
    }

    /// A pad asked for while it is being opened may have come back
    /// meanwhile: an opening that fails is tried again, once.
    #[tokio::test(flavor = "multi_thread")]
    async fn a_pad_that_returns_while_it_is_opened_is_opened_again_if_that_fails() {
        let mut rig = rig().await;
        follow(&mut rig.reactor, 7, Phase::Held);
        let primary = connecting(PRIMARY, "/nowhere/event1");
        rig.reactor.book.arrived(&primary);
        rig.reactor.bring_back("couch", 1);
        rig.reactor.pad_arrived(PRIMARY, true).await;
        assert!(rig.reactor.setups.entries["couch"].slots[1].again);

        let first = rig.reactor.work.join_next().await.unwrap().unwrap();
        rig.reactor.done(first).await;
        let slot = &rig.reactor.setups.entries["couch"].slots[1];
        assert!(slot.returning && !slot.again, "sent for again");
        finish(&mut rig.reactor).await;
        let slot = &rig.reactor.setups.entries["couch"].slots[1];
        assert!(!slot.returning, "and not again after that");
    }

    /// A failed setup runs nothing: a pad that connects isn't taken into
    /// it, and nothing in the book is its own once it is stopped.
    #[tokio::test(flavor = "multi_thread")]
    async fn a_failed_setup_takes_no_pad_that_connects() {
        let mut rig = rig().await;
        follow(&mut rig.reactor, 7, Phase::Running);
        rig.reactor
            .reported(Report::Failed(SetupId(7), handed_back()))
            .await;
        for (id, node) in [(ASSIST, "/nowhere/event2"), (PRIMARY, "/nowhere/event1")] {
            rig.reactor.book.arrived(&connecting(id, node));
            rig.reactor.pad_arrived(id, true).await;
            assert_eq!(rig.reactor.book.user(id), None, "{id}");
        }
        let entry = &rig.reactor.setups.entries["couch"];
        assert_eq!(entry.slots[0].pad, None);
        assert!(entry.slots.iter().all(|slot| !slot.returning));
        finish(&mut rig.reactor).await;
        ask(&mut rig, true).await.await.unwrap().unwrap();
        assert!(rig.reactor.setups.setup("couch").is_none());
    }

    /// A stop of a setup that failed is answered once what it made is
    /// dropped and its pads are being shown again, as a stop of one that
    /// runs is, so that a start straight after finds them free: a hide of
    /// one still being shown again waits for that within the start.
    #[tokio::test(flavor = "multi_thread")]
    async fn a_failed_setup_is_stopped_once_what_it_made_is_dropped() {
        let mut rig = rig().await;
        follow(&mut rig.reactor, 7, Phase::Running);
        rig.reactor
            .reported(Report::Failed(SetupId(7), handed_back()))
            .await;
        let stopping = ask(&mut rig, true).await;
        let entry = &rig.reactor.setups.entries["couch"];
        assert!(entry.retiring && entry.stopping.is_some());
        let second = ask(&mut rig, true).await;
        assert_eq!(refusal(second.await.unwrap()).code, ErrorCode::SetupBusy);
        assert!(!stopping.is_finished());

        finish(&mut rig.reactor).await;
        stopping.await.unwrap().unwrap();
        assert!(rig.reactor.setups.setup("couch").is_none());
    }

    /// A pad sent for by a setup that has since gone is nothing to the
    /// setup of that name started afresh, which sends for its own.
    #[tokio::test(flavor = "multi_thread")]
    async fn a_pad_sent_for_by_a_setup_that_has_gone_is_not_its_successor_s() {
        let mut rig = rig().await;
        follow(&mut rig.reactor, 8, Phase::Held);
        rig.reactor.setups.entries.get_mut("couch").unwrap().slots[1].returning = true;
        rig.reactor
            .done(Done::Returned {
                name: "couch".to_string(),
                setup: SetupId(7),
                id: PRIMARY.to_string(),
                pad: None,
                token: None,
                refused: None,
            })
            .await;
        assert!(rig.reactor.setups.entries["couch"].slots[1].returning);
        finish(&mut rig.reactor).await;
    }

    /// The device `pad`'s nodes hang from in these tests, as one made
    /// through uhid hangs from its HID device.
    fn anchor_of(pad: &str) -> Anchor {
        Anchor {
            path: PathBuf::from(format!("/sys/devices/virtual/misc/uhid/{pad}")),
            enumeration: None,
        }
    }

    /// Has `rig` hide pads through a stand-in hiding service that answers
    /// as `script` says, once it has looked for it.
    async fn with_hider(rig: &mut Rig, script: Script) -> FakeHider {
        let path = rig._dir.path().join("hider.sock");
        let hider = FakeHider::scripted(&path, script).unwrap();
        rig.reactor.hiding = Arc::new(Hiding::new(&path));
        let hiding = Arc::clone(&rig.reactor.hiding);
        tokio::task::spawn_blocking(move || hiding.look())
            .await
            .unwrap();
        hider
    }

    /// Has the stand-in hide `pad`, as a start's work does, and returns
    /// the daemon's name for it.
    async fn hidden_by_the_hider(rig: &Rig, pad: &'static str) -> Token {
        let hiding = Arc::clone(&rig.reactor.hiding);
        tokio::task::spawn_blocking(move || {
            let fd = File::open("/dev/null").unwrap();
            hiding
                .hide(&Arc::new(Errand::default()), pad, fd.as_fd())
                .unwrap()
                .hold
                .keep()
        })
        .await
        .unwrap()
    }

    /// `couch`, a profile that starts by itself, with both its pads
    /// connected.
    fn managed_with_both_pads(rig: &mut Rig) -> [&'static str; 2] {
        let managed = format!("{PROFILE}managed = true\n");
        rig.reactor.profiles.put("couch", &managed).unwrap();
        let nodes = ["/nowhere/event2", "/nowhere/event1"];
        for (pad, node) in [ASSIST, PRIMARY].into_iter().zip(nodes) {
            rig.reactor.book.arrived(&connecting(pad, node));
        }
        nodes
    }

    /// The primary pad, at `node`, goes and comes back `times` times on
    /// its anchor, as re-binds of its driver the hiding service asked
    /// make it: none of that is published as it leaving, and none of it
    /// starts the profile that was stopped.
    async fn goes_and_comes_back(rig: &mut Rig, node: &str, times: usize) {
        for time in 0..times {
            let anchor = anchor_of(PRIMARY).path;
            let present = Vec::new();
            rig.reactor.saw(Seen::Rebinding { anchor, present }).await;
            rig.reactor.saw(Seen::Left(place(PRIMARY, node))).await;
            assert!(
                rig.reactor.book.pad(PRIMARY).unwrap().connected,
                "going {time}"
            );
            rig.reactor
                .saw(Seen::Arrived(connecting(PRIMARY, node)))
                .await;
            assert!(
                rig.reactor.setups.setup("couch").is_none(),
                "not started again by coming back {time}"
            );
        }
    }

    /// The primary pad, at `node`, is unplugged: its node goes, with no
    /// re-bind asked, which is when it is published as gone, and then its
    /// anchor.
    async fn unplugged(rig: &mut Rig, node: &str) {
        rig.reactor.saw(Seen::Left(place(PRIMARY, node))).await;
        assert!(!rig.reactor.book.pad(PRIMARY).unwrap().connected, "gone");
        rig.reactor
            .saw(Seen::Unplugged(anchor_of(PRIMARY).path))
            .await;
        assert!(!rig.reactor.book.pad(PRIMARY).unwrap().connected, "gone");
    }

    /// A start that fails after the hiding service hid a pad shows the
    /// pad again. The pad goes and comes back for each, and neither is a
    /// pad plugged in, which would start the profile that starts by
    /// itself again, and fail again. Unplugged, it is told.
    #[tokio::test(flavor = "multi_thread")]
    async fn a_start_that_fails_after_hiding_a_pad_is_not_started_again_by_it() {
        let mut rig = rig().await;
        let hider = with_hider(&mut rig, Script::default()).await;
        let [_, node] = managed_with_both_pads(&mut rig);
        follow(&mut rig.reactor, 7, Phase::Starting);
        let token = hidden_by_the_hider(&rig, PRIMARY).await;
        let asker = rig.reactor.owe(Owed::Start(Asker::Daemon));
        rig.reactor
            .done(Done::Started {
                name: "couch".to_string(),
                outcome: Err(Unmade {
                    why: Why::Failed(
                        "making the virtual pad `virtual` (dualsense): no uhid".to_string(),
                    ),
                    tokens: vec![None, Some(token)],
                    rested: Vec::new(),
                }),
                asker,
            })
            .await;
        assert!(rig.reactor.setups.setup("couch").is_none());
        assert_eq!(rig.reactor.book.user(PRIMARY), None);
        goes_and_comes_back(&mut rig, node, 2).await;
        finish(&mut rig.reactor).await;
        assert_eq!(restores(&hider), 1, "the pad hidden was shown again");
        unplugged(&mut rig, node).await;
    }

    /// `couch`, running with its pads hidden by a stand-in that answers
    /// as `script` says. Returns the stand-in, and each pad's node.
    async fn running_hidden(rig: &mut Rig, script: Script) -> (FakeHider, [&'static str; 2]) {
        let hider = with_hider(rig, script).await;
        let nodes = ["/nowhere/event2", "/nowhere/event1"];
        for (pad, node) in [ASSIST, PRIMARY].into_iter().zip(nodes) {
            rig.reactor.book.arrived(&connecting(pad, node));
        }
        follow(&mut rig.reactor, 7, Phase::Running);
        for (place, pad) in [ASSIST, PRIMARY].into_iter().enumerate() {
            let token = hidden_by_the_hider(rig, pad).await;
            let entry = rig.reactor.setups.entries.get_mut("couch").unwrap();
            entry.slots[place].pad = Some(pad.to_string());
            entry.slots[place].token = Some(token);
            entry.slots[place].present = true;
            rig.reactor.book.claim(pad, "couch");
            rig.reactor.book.set_hidden(pad, true);
        }
        (hider, nodes)
    }

    /// A DualSense and a DualShock 4 a setup has hidden are told apart by
    /// their lights alone, the input thread having them to blink. One only
    /// grabbed has no raw node to write them by, and neither has a
    /// speaker to be told by yet.
    #[tokio::test(flavor = "multi_thread")]
    async fn a_hidden_playstation_pad_is_told_apart_by_its_lights() {
        let mut rig = rig().await;
        let (_hider, _) = running_hidden(&mut rig, Script::default()).await;
        let asked = |pad: &str, by: rpc::IdentifyBy| rpc::IdentifyRequest {
            pad: pad.to_string(),
            millis: 100,
            by,
        };
        let none = rpc::IdentifyBy {
            buzz: false,
            light: false,
            sound: false,
        };
        let light = rpc::IdentifyBy {
            light: true,
            ..none
        };
        let sound = rpc::IdentifyBy {
            sound: true,
            ..none
        };
        for pad in [PRIMARY, ASSIST] {
            let told = rig.reactor.buzzable(&asked(pad, light));
            assert!(matches!(told, Ok(None)), "{pad}: {told:?}");
            let told = rig.reactor.buzzable(&asked(pad, rpc::IdentifyBy::ALL));
            assert!(matches!(told, Ok(None)), "{pad}: {told:?}");
            let refused = rig.reactor.buzzable(&asked(pad, sound)).unwrap_err();
            assert_eq!(refused.code, ErrorCode::NothingToIdentifyBy);
        }
        let entry = rig.reactor.setups.entries.get_mut("couch").unwrap();
        entry.slots[0].token = None;
        let refused = rig.reactor.buzzable(&asked(ASSIST, light)).unwrap_err();
        assert_eq!(refused.code, ErrorCode::NothingToIdentifyBy);
        assert!(
            refused.message.ends_with("that it can be told by now"),
            "{}",
            refused.message
        );
        let told = rig.reactor.buzzable(&asked(ASSIST, rpc::IdentifyBy::ALL));
        assert!(matches!(told, Ok(None)), "its buzz is left: {told:?}");

        // The setup's virtual pad is told apart by the lights of the pads
        // behind it only while it has one hidden whose lights are written;
        // one that isn't there is said to be that, whatever was asked.
        let entry = rig.reactor.setups.entries.get_mut("couch").unwrap();
        entry.sinks = vec![payload::SetupSink {
            battery: None,
            name: "pad".to_string(),
            identity: "dualsense".to_string(),
            bluetooth: false,
            node: Some("/dev/input/event99".to_string()),
            speakers: Vec::new(),
            microphones: Vec::new(),
            haptics: Vec::new(),
        }];
        let made = rpc::virtual_pad("couch", "pad");
        let told = rig.reactor.buzzable(&asked(&made, light));
        assert!(
            matches!(told, Ok(None)),
            "the DualSense behind it: {told:?}"
        );
        let told = rig.reactor.buzzable(&asked(&made, rpc::IdentifyBy::ALL));
        assert!(matches!(told, Ok(None)), "by the input thread: {told:?}");
        let refused = rig.reactor.buzzable(&asked(&made, sound)).unwrap_err();
        assert_eq!(refused.code, ErrorCode::NothingToIdentifyBy);
        let missing = rpc::virtual_pad("couch", "other");
        let refused = rig.reactor.buzzable(&asked(&missing, sound)).unwrap_err();
        assert_eq!(refused.code, ErrorCode::UnknownPad);
        let entry = rig.reactor.setups.entries.get_mut("couch").unwrap();
        let token = entry.slots[1].token.take();
        let refused = rig.reactor.buzzable(&asked(&made, light)).unwrap_err();
        assert_eq!(refused.code, ErrorCode::NothingToIdentifyBy);
        rig.reactor.setups.entries.get_mut("couch").unwrap().slots[1].token = token;

        // With audio to play it by, the DualSense, on USB, is played a
        // tone into its sound card, and so can be told by its speaker
        // alone; the DualShock 4 has none to be told by.
        let (seen, _said) = tokio::sync::mpsc::unbounded_channel();
        let nowhere = PathBuf::from("/nonexistent/pipewire-0");
        rig.reactor.audio = Some(audio::AudioThread::start(nowhere, seen).unwrap());
        let told = rig.reactor.buzzable(&asked(PRIMARY, sound));
        assert!(matches!(told, Ok(None)), "{told:?}");
        assert!(rig.reactor.identifiable(PRIMARY));
        let refused = rig.reactor.buzzable(&asked(ASSIST, sound)).unwrap_err();
        assert_eq!(refused.code, ErrorCode::NothingToIdentifyBy);
        // One a setup fed and has no longer isn't played to by that feed.
        let feed = audio::Feed::deaf();
        let mut feeds = rig.reactor.hiding.feeds.lock().unwrap();
        feeds.insert(ASSIST.to_string(), feed);
        drop(feeds);
        let refused = rig.reactor.buzzable(&asked(ASSIST, sound)).unwrap_err();
        assert_eq!(refused.code, ErrorCode::NothingToIdentifyBy);
    }

    /// A profile that starts by itself, stopped by hand, stays stopped
    /// through its pad's re-binds the hiding service asked, in whatever
    /// number: the showing again its stop asked, a hide given up and the
    /// service's showing the pad again for it, its sweep's. None is
    /// published as the pad leaving. Unplugged, the pad is told gone.
    #[tokio::test(flavor = "multi_thread")]
    async fn a_profile_stopped_by_hand_is_not_started_again_by_re_binds() {
        let mut rig = rig().await;
        let managed = format!("{PROFILE}managed = true\n");
        rig.reactor.profiles.put("couch", &managed).unwrap();
        let (_hider, [_, node]) = running_hidden(&mut rig, Script::default()).await;
        let stopping = ask(&mut rig, true).await;
        rig.reactor
            .reported(Report::Stopped(SetupId(7), handed_back()))
            .await;
        finish(&mut rig.reactor).await;
        stopping.await.unwrap().unwrap();
        assert!(rig.reactor.setups.setup("couch").is_none());
        assert!(!rig.reactor.book.pad(PRIMARY).unwrap().hidden, "shown");
        goes_and_comes_back(&mut rig, node, 4).await;
        unplugged(&mut rig, node).await;
    }

    /// A pad away for a re-bind is published as connected, so it can't
    /// be forgotten, and `identify` says it is away rather than that it
    /// isn't connected.
    #[tokio::test(flavor = "multi_thread")]
    async fn a_pad_away_is_neither_forgotten_nor_said_to_be_disconnected() {
        let mut rig = rig().await;
        let [_, node] = managed_with_both_pads(&mut rig);
        let anchor = anchor_of(PRIMARY).path;
        let present = Vec::new();
        rig.reactor.saw(Seen::Rebinding { anchor, present }).await;
        rig.reactor.saw(Seen::Left(place(PRIMARY, node))).await;
        let refused = rig.reactor.book.forget(PRIMARY).unwrap_err();
        assert_eq!(refused.code, ErrorCode::PadConnected);
        let request = rpc::IdentifyRequest {
            pad: PRIMARY.to_string(),
            millis: 100,
            by: rpc::IdentifyBy::ALL,
        };
        let refused = rig.reactor.buzzable(&request).unwrap_err();
        assert_eq!(refused.code, ErrorCode::PadRefused);
        assert!(refused.message.contains("away"), "{}", refused.message);
    }

    /// A pad with two joystick nodes on one anchor, re-bound at the
    /// hiding service's request: each node is away and back on its own,
    /// so the second back is no pad plugged in either, and a profile that
    /// starts by itself, stopped by hand, stays stopped. The pad is
    /// connected throughout.
    #[tokio::test(flavor = "multi_thread")]
    async fn a_pad_of_two_nodes_re_bound_starts_nothing() {
        let mut rig = rig().await;
        let managed = format!("{PROFILE}managed = true\n");
        rig.reactor.profiles.put("couch", &managed).unwrap();
        let (_hider, [_, node]) = running_hidden(&mut rig, Script::default()).await;
        let second = "/nowhere/event3";
        rig.reactor.book.arrived(&connecting(PRIMARY, second));
        let stopping = ask(&mut rig, true).await;
        rig.reactor
            .reported(Report::Stopped(SetupId(7), handed_back()))
            .await;
        finish(&mut rig.reactor).await;
        stopping.await.unwrap().unwrap();
        assert!(rig.reactor.setups.setup("couch").is_none());
        let anchor = anchor_of(PRIMARY).path;
        let present = Vec::new();
        rig.reactor.saw(Seen::Rebinding { anchor, present }).await;
        for gone in [node, second] {
            rig.reactor.saw(Seen::Left(place(PRIMARY, gone))).await;
            assert!(rig.reactor.book.pad(PRIMARY).unwrap().connected, "{gone}");
        }
        for back in [node, second] {
            rig.reactor
                .saw(Seen::Arrived(connecting(PRIMARY, back)))
                .await;
            assert!(rig.reactor.book.pad(PRIMARY).unwrap().connected);
            assert!(
                rig.reactor.setups.setup("couch").is_none(),
                "not started again by {back} coming back"
            );
        }
    }

    /// A pad unplugged and plugged in again, on an anchor the book hasn't
    /// seen, is a pad plugged in: a profile that starts by itself does.
    /// The start makes its virtual pad, so this needs uinput.
    #[tokio::test(flavor = "multi_thread")]
    async fn a_pad_plugged_in_starts_a_profile_that_starts_by_itself() {
        const TEST: &str = "a_pad_plugged_in_starts_a_profile_that_starts_by_itself";
        let mut rig = rig().await;
        let [_, node] = managed_with_both_pads(&mut rig);
        unplugged(&mut rig, node).await;
        if !ctrlassist_test::can_make_pads(TEST) {
            return;
        }
        let again = Found {
            anchor: Some(Anchor {
                enumeration: Some(2),
                ..anchor_of(PRIMARY)
            }),
            ..connecting(PRIMARY, node)
        };
        rig.reactor.saw(Seen::Arrived(again)).await;
        assert!(rig.reactor.setups.setup("couch").is_some(), "started");
        finish(&mut rig.reactor).await;
    }

    /// A profile that starts by itself, its pads connected, isn't started
    /// while its virtual pad can't be made, as when logind sets uinput's
    /// ACL a moment after the seat's record, and is started once it can
    /// be. The start makes its virtual pad, so this needs uinput.
    #[tokio::test(flavor = "multi_thread")]
    async fn a_profile_that_starts_by_itself_waits_for_its_virtual_pad_to_be_makeable() {
        const TEST: &str =
            "a_profile_that_starts_by_itself_waits_for_its_virtual_pad_to_be_makeable";
        let mut rig = rig().await;
        managed_with_both_pads(&mut rig);
        rig.reactor.unmakeable = Identity::ALL.to_vec();
        rig.reactor.start_what_can(None).await;
        assert!(rig.reactor.setups.setup("couch").is_none(), "unmakeable");
        if !ctrlassist_test::can_make_pads(TEST) {
            return;
        }
        let unmakeable = std::mem::take(&mut rig.reactor.unmakeable);
        rig.reactor.made_since(&unmakeable).await;
        assert!(rig.reactor.setups.setup("couch").is_some(), "started");
        finish(&mut rig.reactor).await;
    }

    /// A pad whose node goes while its anchor stays, with no re-bind the
    /// hiding service asked, as a pad on a wireless receiver switched off
    /// does, has left, and is published so; switched on again it is a
    /// pad plugged in, and a profile that starts by itself and waits for
    /// it does. The start makes its virtual pad, so this needs uinput.
    #[tokio::test(flavor = "multi_thread")]
    async fn a_pad_back_on_its_receiver_starts_a_profile_that_starts_by_itself() {
        const TEST: &str = "a_pad_back_on_its_receiver_starts_a_profile_that_starts_by_itself";
        let mut rig = rig().await;
        let [_, node] = managed_with_both_pads(&mut rig);
        rig.reactor.saw(Seen::Left(place(PRIMARY, node))).await;
        assert!(!rig.reactor.book.pad(PRIMARY).unwrap().connected, "left");
        if !ctrlassist_test::can_make_pads(TEST) {
            return;
        }
        rig.reactor
            .saw(Seen::Arrived(connecting(PRIMARY, node)))
            .await;
        assert!(rig.reactor.setups.setup("couch").is_some(), "started");
        finish(&mut rig.reactor).await;
    }

    /// A stop is answered without waiting on the hiding service, and
    /// each pad is shown again on its own: one the service never answers
    /// for holds itself alone, published as hidden until it is shown,
    /// while the other is shown and published so. As the daemon stops,
    /// the one held is hung up, and nothing is left waiting.
    #[tokio::test(flavor = "multi_thread")]
    async fn a_stop_waits_on_no_pad_s_showing_again() {
        let mut rig = rig().await;
        let (hider, _) = running_hidden(
            &mut rig,
            Script {
                hold_restores: 1,
                ..Script::default()
            },
        )
        .await;
        let stopping = ask(&mut rig, true).await;
        rig.reactor
            .reported(Report::Stopped(SetupId(7), handed_back()))
            .await;
        let retired = rig.reactor.work.join_next().await.unwrap().unwrap();
        assert!(matches!(retired, Done::Retired { .. }), "{retired:?}");
        rig.reactor.done(retired).await;
        stopping.await.unwrap().unwrap();
        let pads = [ASSIST, PRIMARY];
        assert!(
            pads.iter()
                .all(|pad| rig.reactor.book.pad(pad).unwrap().hidden),
            "each is hidden until the service has shown it"
        );
        hider.wait_held();
        let shown = rig.reactor.work.join_next().await.unwrap().unwrap();
        let Done::Shown { pad } = &shown else {
            unreachable!("a pad is shown again: {shown:?}")
        };
        let (shown_pad, held) = if pad == ASSIST {
            (ASSIST, PRIMARY)
        } else {
            (PRIMARY, ASSIST)
        };
        rig.reactor.done(shown).await;
        assert!(!rig.reactor.book.pad(shown_pad).unwrap().hidden);
        assert!(rig.reactor.book.pad(held).unwrap().hidden, "still out");
        let requests = &rig.requests;
        rig.reactor.wind_down(&[requests]).await;
        finish(&mut rig.reactor).await;
    }

    /// What a pad's writer leaving it at rest stands in for: shut until
    /// the test opens it.
    #[derive(Clone, Default)]
    struct Gate(Arc<(std::sync::Mutex<bool>, std::sync::Condvar)>);

    impl Gate {
        fn rest(&self) -> Rest {
            let gate = self.clone();
            Rest(Box::new(move || {
                let (open, opened) = &*gate.0;
                let mut open = open.lock().unwrap();
                while !*open {
                    open = opened.wait(open).unwrap();
                }
            }))
        }

        fn open(&self) {
            let (open, opened) = &*self.0;
            *open.lock().unwrap() = true;
            opened.notify_all();
        }
    }

    /// How many restores the stand-in was asked.
    fn restores(hider: &FakeHider) -> usize {
        let asked = hider.asked();
        let restore = ctrlassist_test::Asked::Restore(String::new());
        asked.iter().filter(|asked| **asked == restore).count()
    }

    /// `couch` running, its primary pad taken grabbed for want of a
    /// hiding service at a path where none is yet, and a stand-in for the
    /// service made there.
    async fn grabbed_for_want(rig: &mut Rig) -> FakeHider {
        let path = rig._dir.path().join("hider.sock");
        rig.reactor.hiding = Arc::new(Hiding::new(&path));
        rig.reactor.look_for_the_hiding_service();
        finish(&mut rig.reactor).await;
        rig.reactor
            .book
            .arrived(&connecting(PRIMARY, "/nowhere/event1"));
        follow(&mut rig.reactor, 7, Phase::Running);
        let hiding = Arc::clone(&rig.reactor.hiding);
        let errand = Arc::clone(&rig.reactor.setups.entries["couch"].errand);
        let grabbed = tokio::task::spawn_blocking(move || {
            let fd = File::open("/dev/null").unwrap();
            hiding.hide(&errand, PRIMARY, fd.as_fd()).map(|_| ())
        });
        assert_eq!(grabbed.await.unwrap(), Err(Unhidden::Not));
        rig.reactor.setups.entries.get_mut("couch").unwrap().slots[1].present = true;
        FakeHider::scripted(&path, Script::default()).unwrap()
    }

    /// `couch`'s slot of its primary pad, its second by name.
    fn primary(rig: &Rig) -> &Slot {
        &rig.reactor.setups.entries["couch"].slots[1]
    }

    /// A pad refused as its user was away, where the seat changes hands
    /// to another user and closes it, isn't sent to be hidden, which
    /// can't open it: it stays to be asked, and is sent as the seat gives
    /// it back. Nothing is closed to root, who is shown nothing.
    #[tokio::test(flavor = "multi_thread")]
    async fn a_pad_refused_as_its_user_left_is_sent_to_be_hidden_once_it_is_theirs_again() {
        use std::os::unix::fs::PermissionsExt as _;

        let dir = tempfile::tempdir().unwrap();
        let node = dir.path().join("event1");
        std::fs::write(&node, b"").unwrap();
        let mode = |mode| std::fs::set_permissions(&node, std::fs::Permissions::from_mode(mode));
        mode(0).unwrap();
        if !closed_to_us(&node, &Handed::default()) {
            return;
        }
        mode(0o600).unwrap();
        let mut rig = rig().await;
        let path = rig._dir.path().join("hider.sock");
        rig.reactor.hiding = Arc::new(Hiding::new(&path));
        rig.reactor.look_for_the_hiding_service();
        finish(&mut rig.reactor).await;
        rig.reactor
            .book
            .arrived(&connecting(PRIMARY, node.to_str().unwrap()));
        follow(&mut rig.reactor, 7, Phase::Running);
        let script = Script {
            refuse: 1,
            ..Script::default()
        };
        let _hider = FakeHider::scripted(&path, script).unwrap();
        let hiding = Arc::clone(&rig.reactor.hiding);
        let errand = Arc::clone(&rig.reactor.setups.entries["couch"].errand);
        let refused = tokio::task::spawn_blocking(move || {
            let fd = File::open("/dev/null").unwrap();
            hiding.hide(&errand, PRIMARY, fd.as_fd()).map(|_| ())
        });
        assert_eq!(refused.await.unwrap(), Err(Unhidden::Refused));
        rig.reactor.setups.entries.get_mut("couch").unwrap().slots[1].present = true;

        // Gone to another user: the service is found, and the pad, closed
        // now, is left to be asked.
        mode(0).unwrap();
        rig.reactor.saw(Seen::SeatChanged).await;
        let looked = rig.reactor.work.join_next().await.unwrap().unwrap();
        assert!(matches!(looked, Done::Looked));
        rig.reactor.done(looked).await;
        assert_eq!(rig.reactor.hiding.mechanism(), payload::Hiding::Service);
        assert!(!primary(&rig).returning, "not while it is closed");
        assert!(rig.reactor.hiding.is_wanting(PRIMARY), "still to be asked");

        // Back: sent to be hidden.
        mode(0o600).unwrap();
        rig.reactor.saw(Seen::SeatChanged).await;
        assert!(primary(&rig).returning, "being hidden");
        finish(&mut rig.reactor).await;
    }

    /// A pad a running setup holds grabbed for want of the hiding service
    /// is sent to be hidden once the service is found there, as its
    /// socket is made, and asked once; a setup whose profile asks only for
    /// a grab is left as it is. A socket made while the service is known
    /// there asks nothing, which would only start a service nothing needs.
    /// One that can't be opened again stays grabbed, and isn't asked
    /// again.
    #[tokio::test(flavor = "multi_thread")]
    async fn a_pad_grabbed_for_want_of_the_service_is_sent_to_be_hidden_once_it_is_found() {
        let mut rig = rig().await;
        let hider = grabbed_for_want(&mut rig).await;
        rig.reactor.setups.entries.get_mut("couch").unwrap().hide = HideMode::Grab;
        rig.reactor.saw(Seen::HiderSocket).await;
        finish(&mut rig.reactor).await;
        assert_eq!(rig.reactor.hiding.mechanism(), payload::Hiding::Service);
        assert!(!primary(&rig).returning, "only grabbed, as asked");
        assert!(rig.reactor.hiding.is_wanting(PRIMARY));
        rig.reactor.saw(Seen::HiderSocket).await;
        assert!(rig.reactor.work.is_empty(), "known there: not looked for");

        // Gone, as a hide finds, and its socket made again.
        drop(hider);
        let hiding = Arc::clone(&rig.reactor.hiding);
        tokio::task::spawn_blocking(move || {
            let fd = File::open("/dev/null").unwrap();
            hiding
                .hide(&Arc::new(Errand::default()), ASSIST, fd.as_fd())
                .map(|_| ())
        })
        .await
        .unwrap()
        .unwrap_err();
        assert_eq!(rig.reactor.hiding.mechanism(), payload::Hiding::Grab);
        let path = rig._dir.path().join("hider.sock");
        let _hider = FakeHider::scripted(&path, Script::default()).unwrap();
        rig.reactor.setups.entries.get_mut("couch").unwrap().hide = HideMode::Full;
        rig.reactor.saw(Seen::HiderSocket).await;
        // Looked for, and once found, the pad sent to be hidden.
        let looked = rig.reactor.work.join_next().await.unwrap().unwrap();
        assert!(matches!(looked, Done::Looked));
        rig.reactor.done(looked).await;
        assert!(primary(&rig).returning, "being hidden");
        assert!(!rig.reactor.hiding.is_wanting(PRIMARY), "asked once");
        // Nothing is at its node in this test, so it stays grabbed, and
        // isn't asked again.
        finish(&mut rig.reactor).await;
        let slot = primary(&rig);
        assert!(!slot.returning && slot.present && slot.token.is_none());
    }

    /// A pad a running setup holds grabbed as the hiding service refused
    /// a user not in front of a seat, as a daemon started before its user
    /// was at the seat is refused, isn't asked again by other work, but
    /// is sent to be hidden as a seat changes hands: the service, not
    /// known there, is looked for, and once found the pad is asked once.
    #[tokio::test(flavor = "multi_thread")]
    async fn a_pad_refused_as_its_user_was_away_is_sent_to_be_hidden_as_a_seat_changes_hands() {
        let mut rig = rig().await;
        let path = rig._dir.path().join("hider.sock");
        rig.reactor.hiding = Arc::new(Hiding::new(&path));
        rig.reactor.look_for_the_hiding_service();
        finish(&mut rig.reactor).await;
        rig.reactor
            .book
            .arrived(&connecting(PRIMARY, "/nowhere/event1"));
        follow(&mut rig.reactor, 7, Phase::Running);
        let away = || {
            FakeHider::scripted(
                &path,
                Script {
                    refuse: 1,
                    ..Script::default()
                },
            )
            .unwrap()
        };
        let refused = |rig: &Rig| {
            let hiding = Arc::clone(&rig.reactor.hiding);
            let errand = Arc::clone(&rig.reactor.setups.entries["couch"].errand);
            tokio::task::spawn_blocking(move || {
                let fd = File::open("/dev/null").unwrap();
                hiding.hide(&errand, PRIMARY, fd.as_fd()).map(|_| ())
            })
        };
        let hider = away();
        assert_eq!(refused(&rig).await.unwrap(), Err(Unhidden::Refused));
        rig.reactor.setups.entries.get_mut("couch").unwrap().slots[1].present = true;
        assert!(
            !rig.reactor.hiding.is_wanting(PRIMARY),
            "refused, not wanting"
        );
        assert_eq!(rig.reactor.hiding.mechanism(), payload::Hiding::Grab);

        rig.reactor.saw(Seen::SeatChanged).await;
        let looked = rig.reactor.work.join_next().await.unwrap().unwrap();
        assert!(matches!(looked, Done::Looked));
        rig.reactor.done(looked).await;
        assert_eq!(rig.reactor.hiding.mechanism(), payload::Hiding::Service);
        assert!(primary(&rig).returning, "being hidden");
        assert!(!rig.reactor.hiding.is_wanting(PRIMARY), "asked once");
        // Nothing is at its node in this test, so it stays grabbed.
        finish(&mut rig.reactor).await;
        let slot = primary(&rig);
        assert!(!slot.returning && slot.present && slot.token.is_none());

        // Refused so again with the service known there, as a user who
        // switched away is: sent to be hidden at once as the seat
        // changes hands, with nothing to look for.
        drop(hider);
        let _hider = away();
        assert_eq!(refused(&rig).await.unwrap(), Err(Unhidden::Refused));
        assert_eq!(rig.reactor.hiding.mechanism(), payload::Hiding::Service);
        rig.reactor.saw(Seen::SeatChanged).await;
        assert!(primary(&rig).returning, "being hidden");
        let rehidden = rig.reactor.work.join_next().await.unwrap().unwrap();
        assert!(matches!(rehidden, Done::Rehidden { .. }), "not a look");
        rig.reactor.done(rehidden).await;
        finish(&mut rig.reactor).await;
    }

    /// A pad a running setup holds grabbed for want of the hiding service
    /// is hidden once the service is found there: opened again at its
    /// node, checked to be the pad, and hidden, it is its setup's under
    /// the service's name, and said to be hidden. The stand-in re-binds
    /// nothing, so the pad stays where it is. Needs a pad to open.
    #[tokio::test(flavor = "multi_thread")]
    async fn a_pad_grabbed_for_want_of_the_service_is_hidden_once_it_is_found() {
        const TEST: &str = "a_pad_grabbed_for_want_of_the_service_is_hidden_once_it_is_found";
        let mut rig = rig().await;
        let Some((fake, _)) = a_pad(TEST, "Daemon Wanting Pad") else {
            return;
        };
        let found = ctrlassist_device::connected()
            .unwrap()
            .into_iter()
            .find(|found| found.node == fake.event_node())
            .unwrap();
        let id = found.identifiers.id().to_string();
        rig.reactor.book.arrived(&found);
        let path = rig._dir.path().join("hider.sock");
        rig.reactor.hiding = Arc::new(Hiding::new(&path));
        rig.reactor.look_for_the_hiding_service();
        finish(&mut rig.reactor).await;
        follow(&mut rig.reactor, 7, Phase::Running);
        let entry = rig.reactor.setups.entries.get_mut("couch").unwrap();
        entry.hide = HideMode::Full;
        entry.slots[1].pad = Some(id.clone());
        entry.slots[1].present = true;
        let (hiding, errand) = (Arc::clone(&rig.reactor.hiding), Arc::clone(&entry.errand));
        let wanted = id.clone();
        let grabbed = tokio::task::spawn_blocking(move || {
            let fd = File::open("/dev/null").unwrap();
            hiding.hide(&errand, &wanted, fd.as_fd()).map(|_| ())
        });
        assert_eq!(grabbed.await.unwrap(), Err(Unhidden::Not));
        assert!(rig.reactor.hiding.is_wanting(&id));

        let hider = FakeHider::scripted(&path, Script::default()).unwrap();
        rig.reactor.saw(Seen::HiderSocket).await;
        finish(&mut rig.reactor).await;
        let hide = ctrlassist_test::Asked::Hide(String::new());
        assert_eq!(hider.asked(), [hide]);
        let slot = primary(&rig);
        assert!(!slot.returning && slot.present);
        assert!(slot.token.is_some(), "its setup's under the service's name");
        assert!(rig.reactor.book.pad(&id).unwrap().hidden);
        assert!(!rig.reactor.hiding.is_wanting(&id));
        drop(hider);
    }

    /// A look for the hiding service that panics ends as one that found
    /// nothing: it comes back, the pads are grabbed, and the next socket
    /// made is looked at.
    #[tokio::test(flavor = "multi_thread")]
    async fn a_look_that_panics_has_found_nothing() {
        let mut rig = rig().await;
        let path = rig._dir.path().join("hider.sock");
        rig.reactor.hiding = Arc::new(Hiding::new(&path));
        rig.reactor.look_with(|_| panic!("as a test"));
        finish(&mut rig.reactor).await;
        assert_eq!(rig.reactor.hiding.mechanism(), payload::Hiding::Grab);
        rig.reactor.saw(Seen::HiderSocket).await;
        assert!(!rig.reactor.work.is_empty(), "looked for again");
        finish(&mut rig.reactor).await;
    }

    /// A pad grabbed for want of the hiding service and hidden since is
    /// its setup's under the service's name, said to be hidden, and
    /// taken back through the service once the setup has lost it to the
    /// hide's re-bind, whether that is heard of before the hide is back or
    /// after. One hidden for a setup that went meanwhile is shown again.
    #[tokio::test(flavor = "multi_thread")]
    async fn a_pad_hidden_where_it_was_grabbed_is_taken_back_through_the_service() {
        for lost_first in [false, true] {
            let mut rig = rig().await;
            let hider = grabbed_for_want(&mut rig).await;
            let hiding = Arc::clone(&rig.reactor.hiding);
            tokio::task::spawn_blocking(move || hiding.look())
                .await
                .unwrap();
            let token = hidden_by_the_hider(&rig, PRIMARY).await;
            rig.reactor.setups.entries.get_mut("couch").unwrap().slots[1].returning = true;
            let lost = |rig: &mut Rig| {
                let entry = rig.reactor.setups.entries.get_mut("couch").unwrap();
                entry.slots[1].present = false;
                entry.settle();
                rig.reactor.bring_back("couch", 1);
            };
            if lost_first {
                lost(&mut rig);
                assert!(primary(&rig).again, "waits for the hide");
            }
            rig.reactor
                .done(Done::Rehidden {
                    name: "couch".to_string(),
                    setup: SetupId(7),
                    id: PRIMARY.to_string(),
                    token: Some(token),
                })
                .await;
            assert_eq!(primary(&rig).token, Some(token));
            assert!(rig.reactor.book.pad(PRIMARY).unwrap().hidden);
            if !lost_first {
                assert!(!primary(&rig).returning, "held as it is until lost");
                lost(&mut rig);
            }
            assert!(primary(&rig).returning, "taken back");
            finish(&mut rig.reactor).await;
            let reopen = ctrlassist_test::Asked::Reopen(String::new());
            assert!(hider.asked().contains(&reopen), "{:?}", hider.asked());
            assert_eq!(primary(&rig).token, Some(token), "kept");
        }

        let mut rig = rig().await;
        let hider = grabbed_for_want(&mut rig).await;
        let hiding = Arc::clone(&rig.reactor.hiding);
        tokio::task::spawn_blocking(move || hiding.look())
            .await
            .unwrap();
        let token = hidden_by_the_hider(&rig, PRIMARY).await;
        rig.reactor
            .done(Done::Rehidden {
                name: "couch".to_string(),
                setup: SetupId(6),
                id: PRIMARY.to_string(),
                token: Some(token),
            })
            .await;
        finish(&mut rig.reactor).await;
        assert_eq!(restores(&hider), 1, "shown again");
        assert_eq!(primary(&rig).token, None);
    }

    /// `couch`, running with both pads hidden by a stand-in, stopped by a
    /// client: the stop is answered once the setup is dropped, while the
    /// primary pad's writer, a gate, has yet to leave it at rest. The
    /// assist is shown again meanwhile, and the primary isn't. Returns
    /// the gate and the stand-in.
    async fn stopped_before_the_rest(rig: &mut Rig) -> (Gate, FakeHider) {
        let (hider, _) = running_hidden(rig, Script::default()).await;
        let stopping = ask(rig, true).await;
        rig.reactor
            .reported(Report::Stopped(SetupId(7), handed_back()))
            .await;
        let mut retired = rig.reactor.work.join_next().await.unwrap().unwrap();
        let Done::Retired { shows, .. } = &mut retired else {
            unreachable!("the setup is dropped: {retired:?}")
        };
        let gate = Gate::default();
        let primary = shows.iter_mut().find(|show| show.pad == PRIMARY).unwrap();
        primary.rest = Some(gate.rest());
        rig.reactor.done(retired).await;
        stopping.await.unwrap().unwrap();

        let shown = rig.reactor.work.join_next().await.unwrap().unwrap();
        let Done::Shown { pad } = &shown else {
            unreachable!("a pad is shown again: {shown:?}")
        };
        assert_eq!(pad, ASSIST, "not held by the primary's writer");
        rig.reactor.done(shown).await;
        assert!(!rig.reactor.book.pad(ASSIST).unwrap().hidden);
        assert_eq!(restores(&hider), 1, "the primary's isn't asked yet");
        assert!(rig.reactor.book.pad(PRIMARY).unwrap().hidden);
        (gate, hider)
    }

    /// A pad is shown again only once its writer has left it at rest, on
    /// the showing's own task: the stop is answered before, and another
    /// pad isn't held by it.
    #[tokio::test(flavor = "multi_thread")]
    async fn a_pad_is_shown_again_once_its_writer_has_left_it_at_rest() {
        let mut rig = rig().await;
        let (gate, hider) = stopped_before_the_rest(&mut rig).await;
        gate.open();
        let shown = rig.reactor.work.join_next().await.unwrap().unwrap();
        let Done::Shown { pad } = &shown else {
            unreachable!("a pad is shown again: {shown:?}")
        };
        assert_eq!(pad, PRIMARY);
        rig.reactor.done(shown).await;
        assert_eq!(restores(&hider), 2);
        assert!(!rig.reactor.book.pad(PRIMARY).unwrap().hidden);
        assert!(rig.reactor.work.is_empty());
    }

    /// A showing again hung up as it waits for the pad's writer, as the
    /// daemon stops, asks nothing once the writer is through, and its
    /// task ends: the service shows the pad as the connection closes.
    #[tokio::test(flavor = "multi_thread")]
    async fn a_showing_again_hung_up_as_it_waits_for_the_writer_asks_nothing() {
        let mut rig = rig().await;
        let (gate, hider) = stopped_before_the_rest(&mut rig).await;
        rig.reactor.hiding.close();
        gate.open();
        let shown = rig.reactor.work.join_next().await.unwrap().unwrap();
        let Done::Shown { pad } = &shown else {
            unreachable!("a pad is shown again: {shown:?}")
        };
        assert_eq!(pad, PRIMARY);
        rig.reactor.done(shown).await;
        assert_eq!(restores(&hider), 1, "nothing more was asked");
        assert!(rig.reactor.work.is_empty(), "nothing is left waiting");
    }

    /// Work done off the reactor comes back to it if it panics.
    #[test]
    fn work_that_panics_comes_back_all_the_same() {
        assert_eq!(caught("a test", || 1, || 2), 1);
        assert_eq!(caught("a test", || -> i32 { panic!("as a test") }, || 2), 2);
    }

    /// A pad that returns to a setup that failed while it was being
    /// opened is let go: the failed setup isn't brought back to running.
    #[tokio::test(flavor = "multi_thread")]
    async fn a_pad_that_returns_to_a_setup_that_failed_meanwhile_is_let_go() {
        const TEST: &str = "a_pad_that_returns_to_a_setup_that_failed_meanwhile_is_let_go";
        let mut rig = rig().await;
        follow(&mut rig.reactor, 7, Phase::Held);
        rig.reactor.setups.entries.get_mut("couch").unwrap().slots[1].returning = true;
        rig.reactor
            .reported(Report::Failed(SetupId(7), handed_back()))
            .await;
        let Some((_fake, pad)) = a_pad(TEST, "Daemon Failed Pad") else {
            return;
        };
        rig.reactor
            .done(Done::Returned {
                name: "couch".to_string(),
                setup: SetupId(7),
                id: PRIMARY.to_string(),
                pad: Some(pad),
                token: None,
                refused: None,
            })
            .await;
        let failed = rig.reactor.setups.setup("couch").unwrap();
        assert_eq!(failed.phase, Phase::Failed);
        assert!(failed.sources.iter().all(|source| !source.present));
        finish(&mut rig.reactor).await;
        ask(&mut rig, true).await.await.unwrap().unwrap();
        assert!(rig.reactor.setups.setup("couch").is_none());
    }

    /// A profile that starts by itself, stopped by hand inside its
    /// primary pad's hide, which a stand-in holds: the start's work comes
    /// back at once, the stop is answered, and the hide is given up by
    /// hanging up, the stand-in showing the pad again as the connection
    /// closes once let go. The pad's re-binds start nothing.
    #[tokio::test(flavor = "multi_thread")]
    async fn a_stop_inside_a_hide_is_answered_and_starts_nothing_again() {
        let mut rig = rig().await;
        let hider = with_hider(
            &mut rig,
            Script {
                hold_hides: true,
                ..Script::default()
            },
        )
        .await;
        let [_, node] = managed_with_both_pads(&mut rig);
        follow(&mut rig.reactor, 7, Phase::Starting);
        let asker = rig.reactor.owe(Owed::Start(Asker::Daemon));
        let (hiding, errand) = (
            Arc::clone(&rig.reactor.hiding),
            Arc::clone(&rig.reactor.setups.entries["couch"].errand),
        );
        rig.reactor.work.spawn_blocking(move || {
            let pad = File::open("/dev/null").unwrap();
            let hidden = hiding.hide(&errand, PRIMARY, pad.as_fd());
            assert_eq!(hidden.map(|_| ()), Err(Unhidden::Ended), "given up");
            Done::Started {
                name: "couch".to_string(),
                outcome: Err(Unmade::stopped()),
                asker,
            }
        });
        hider.wait_held();

        let stopping = ask(&mut rig, true).await;
        let started = rig.reactor.work.join_next().await.unwrap().unwrap();
        assert!(matches!(started, Done::Started { .. }), "{started:?}");
        rig.reactor.done(started).await;
        finish(&mut rig.reactor).await;
        stopping.await.unwrap().unwrap();
        assert!(rig.reactor.setups.setup("couch").is_none());
        hider.let_go();
        goes_and_comes_back(&mut rig, node, 2).await;
        unplugged(&mut rig, node).await;
    }

    /// The pads a change brings, opened for one start of a setup, are no
    /// later start's: they come back to find the setup stopped and run
    /// again, and the change that run is taking is left alone.
    #[tokio::test(flavor = "multi_thread")]
    async fn a_change_s_pads_are_not_a_later_start_s() {
        let mut rig = rig().await;
        rig.reactor.profiles.put("couch", TOGGLE).unwrap();
        follow(&mut rig.reactor, 10, Phase::Running);
        let updating = ask_update(&mut rig).await;
        let entry = rig.reactor.setups.entries.get_mut("couch").unwrap();
        entry.taking.as_mut().unwrap().sent = false;
        let graph = Graph::build(Profile::check(TOGGLE).unwrap().graph).unwrap();
        rig.reactor
            .done(Done::Retaken {
                name: "couch".to_string(),
                setup: SetupId(9),
                graph: Box::new(graph),
                ids: vec![None, None],
                pads: vec![None, None],
                refused: None,
            })
            .await;
        let taking = rig.reactor.setups.entries["couch"].taking.as_ref();
        assert!(taking.is_some_and(|taking| !taking.sent), "left alone");
        assert!(!updating.is_finished());
        rig.reactor
            .reported(Report::Stopped(SetupId(10), handed_back()))
            .await;
        finish(&mut rig.reactor).await;
        assert!(updating.await.unwrap().is_err());
    }

    /// The primary's pad refused as it came back, as a Steam Controller
    /// whose raw node isn't the user's is.
    async fn refuse_the_primary(rig: &mut Rig, why: &str) {
        rig.reactor
            .done(Done::Returned {
                name: "couch".to_string(),
                setup: SetupId(7),
                id: PRIMARY.to_string(),
                pad: None,
                token: None,
                refused: Some(why.to_string()),
            })
            .await;
    }

    fn primary_refused(rig: &Rig) -> Option<String> {
        rig.reactor.setups.entries["couch"].slots[1].refused.clone()
    }

    /// A pad refused as it came back is said in its setup's reason, and
    /// isn't sent for again until it is plugged in afresh, its node's
    /// return from something the daemon did being no plugging in, nor
    /// until its raw node changes, as a rule installed and applied to it
    /// makes it; each clears the refusal and the reason.
    #[tokio::test(flavor = "multi_thread")]
    async fn a_pad_refused_as_it_comes_back_waits_for_what_could_change_that() {
        let mut rig = rig().await;
        follow(&mut rig.reactor, 7, Phase::Held);
        refuse_the_primary(&mut rig, "no rule").await;
        assert_eq!(
            rig.reactor.setups.setup("couch").unwrap().reason.as_deref(),
            Some("no rule")
        );
        rig.reactor.bring_back("couch", 1);
        assert!(!rig.reactor.setups.entries["couch"].slots[1].returning);
        rig.reactor.pad_arrived(PRIMARY, false).await;
        assert!(primary_refused(&rig).is_some(), "back, not plugged in");

        rig.reactor.pad_arrived(PRIMARY, true).await;
        assert_eq!(primary_refused(&rig), None);
        assert_eq!(rig.reactor.setups.setup("couch").unwrap().reason, None);

        refuse_the_primary(&mut rig, "no rule").await;
        rig.reactor.try_refused_again(ASSIST).await;
        assert!(primary_refused(&rig).is_some(), "another pad's node");
        rig.reactor.try_refused_again(PRIMARY).await;
        assert_eq!(primary_refused(&rig), None);
        assert_eq!(rig.reactor.setups.setup("couch").unwrap().reason, None);
        finish(&mut rig.reactor).await;
    }

    /// A change taken as the setup runs keeps what became of a kept pad
    /// meanwhile: a refusal cleared, as the pad was plugged in again, is
    /// cleared still, and one made meanwhile is kept.
    #[tokio::test(flavor = "multi_thread")]
    async fn a_change_taken_keeps_what_became_of_a_refusal_meanwhile() {
        for refused_first in [true, false] {
            let mut rig = rig().await;
            rig.reactor.profiles.put("couch", TOGGLE).unwrap();
            follow(&mut rig.reactor, 7, Phase::Held);
            if refused_first {
                refuse_the_primary(&mut rig, "no rule").await;
            }
            let updating = ask_update(&mut rig).await;
            assert!(rig.reactor.setups.entries["couch"].taking.is_some());
            // Another change kept meanwhile is owed, and the setup says
            // what it is doing, which isn't stopping.
            let second = ask_update(&mut rig).await.await.unwrap();
            assert_eq!(second, Err(None));
            assert_eq!(
                behind(&rig).as_deref(),
                Some("it is taking an earlier change, and takes the change once it has")
            );
            if refused_first {
                rig.reactor.pad_arrived(PRIMARY, true).await;
            } else {
                refuse_the_primary(&mut rig, "no rule").await;
            }
            rig.reactor
                .reported(Report::GraphTaken {
                    setup: SetupId(7),
                    old: graph_of(PROFILE),
                })
                .await;
            finish(&mut rig.reactor).await;
            updating.await.unwrap().unwrap();
            assert_eq!(
                primary_refused(&rig).is_some(),
                !refused_first,
                "refused first: {refused_first}"
            );
        }
    }

    /// A change that brings a pad there that can't be taken as the
    /// profile asks isn't made, and says why; the setup runs as it was.
    #[tokio::test(flavor = "multi_thread")]
    async fn a_change_that_brings_a_pad_refused_is_not_made() {
        let mut rig = rig().await;
        rig.reactor.profiles.put("couch", TOGGLE).unwrap();
        follow(&mut rig.reactor, 7, Phase::Running);
        let updating = ask_update(&mut rig).await;
        rig.reactor
            .setups
            .entries
            .get_mut("couch")
            .unwrap()
            .taking
            .as_mut()
            .unwrap()
            .sent = false;
        let graph = Graph::build(Profile::check(TOGGLE).unwrap().graph).unwrap();
        rig.reactor
            .done(Done::Retaken {
                name: "couch".to_string(),
                setup: SetupId(7),
                graph: Box::new(graph),
                ids: vec![None, None],
                pads: vec![None, None],
                refused: Some("its raw interface can't be opened".to_string()),
            })
            .await;
        let refusal = match updating.await.unwrap() {
            Err(Some(refusal)) => refusal,
            other => panic!("{other:?}"),
        };
        assert_eq!(refusal.code, ErrorCode::SetupFailed);
        assert!(refusal.message.contains("raw interface"), "{refusal:?}");
        let entry = &rig.reactor.setups.entries["couch"];
        assert!(entry.taking.is_none() && entry.phase == Phase::Running);
        finish(&mut rig.reactor).await;
    }

    /// A Steam Controller the book knows, connected or not.
    fn steam_controller(rig: &mut Rig, id: &str) {
        let mut found = connecting(id, "/dev/input/event77");
        (found.identifiers.vendor, found.identifiers.product) = (0x28de, 0x1302);
        rig.reactor.book.arrived(&found);
    }

    /// A Steam Controller whose kernel driver has no rumble can be rumbled
    /// only while a setup reads it, through its raw node: not while the
    /// setup waits for it, nor once it refused it, though the setup names
    /// it all along. Another pad without rumble has none either way.
    #[tokio::test(flavor = "multi_thread")]
    async fn a_steam_controller_can_be_rumbled_only_while_a_setup_reads_it() {
        let mut rig = rig().await;
        steam_controller(&mut rig, PRIMARY);
        let at = place(PRIMARY, "/dev/input/event77");
        rig.reactor
            .book
            .learned(Path::new("/dev/input/event77"), &at, false);
        follow(&mut rig.reactor, 7, Phase::Held);
        assert_eq!(rig.reactor.book.user(PRIMARY), Some("couch"));
        assert_eq!(rig.reactor.rumble_now(PRIMARY), Some(false), "waited for");
        // Asked to buzz meanwhile, it says when it could be.
        let identify = |pad: &str| rpc::IdentifyRequest {
            pad: pad.to_string(),
            millis: 100,
            by: rpc::IdentifyBy::ALL,
        };
        let refused = rig.reactor.buzzable(&identify(PRIMARY)).unwrap_err();
        assert_eq!(refused.code, ErrorCode::PadWithoutRumble);
        assert!(
            refused
                .message
                .contains("while a running profile is using it"),
            "{}",
            refused.message
        );

        fn slot(rig: &mut Rig) -> &mut Slot {
            &mut rig.reactor.setups.entries.get_mut("couch").unwrap().slots[1]
        }
        slot(&mut rig).present = true;
        assert_eq!(rig.reactor.rumble_now(PRIMARY), Some(true), "read");
        slot(&mut rig).refused = Some("its raw interface can't be opened".to_string());
        assert_eq!(rig.reactor.rumble_now(PRIMARY), Some(false), "refused");
        assert!(!rig.reactor.identifiable(PRIMARY), "nothing to tell it by");

        slot(&mut rig).refused = None;
        let mut other = connecting(ASSIST, "/dev/input/event78");
        other.identifiers.vendor = 0x054c;
        rig.reactor.book.arrived(&other);
        rig.reactor.book.learned(
            Path::new("/dev/input/event78"),
            &place(ASSIST, "/dev/input/event78"),
            false,
        );
        rig.reactor.setups.entries.get_mut("couch").unwrap().slots[0].present = true;
        assert_eq!(rig.reactor.rumble_now(ASSIST), Some(false), "no rumble");
        let by = |by: rpc::IdentifyBy| rpc::IdentifyRequest {
            by,
            ..identify(ASSIST)
        };
        let nothing = rpc::IdentifyBy {
            buzz: false,
            sound: false,
            light: false,
        };
        let buzz = rpc::IdentifyBy {
            buzz: true,
            ..nothing
        };
        let refused = rig.reactor.buzzable(&by(buzz)).unwrap_err();
        assert_eq!(refused.code, ErrorCode::PadWithoutRumble);
        assert!(
            refused.message.ends_with("has no rumble to buzz with"),
            "{}",
            refused.message
        );
        // It is a DualShock 4, free: asked by everything, it is told
        // apart by its lights, by its raw node. It has no speaker to be
        // told by; and asked by nothing, the request is wrong.
        assert!(rig.reactor.identifiable(ASSIST), "its lights");
        let told = rig.reactor.buzzable(&identify(ASSIST)).unwrap().unwrap();
        assert!(told.light && !told.buzz && !told.sound, "{told:?}");
        let sound = rpc::IdentifyBy {
            sound: true,
            ..nothing
        };
        let refused = rig.reactor.buzzable(&by(sound)).unwrap_err();
        assert_eq!(refused.code, ErrorCode::NothingToIdentifyBy);
        assert!(!nothing.has_any());
        let refused = rig.reactor.buzzable(&by(nothing)).unwrap_err();
        assert_eq!(refused.code, ErrorCode::BadRequest);
        finish(&mut rig.reactor).await;
    }

    /// A profile that asks for its pads to be left to games, with a Steam
    /// Controller among them, connected or remembered or by its model, is
    /// refused at a start and at a change, before anything is taken.
    #[tokio::test(flavor = "multi_thread")]
    async fn a_steam_controller_left_to_games_is_refused_at_start_and_change() {
        let mut rig = rig().await;
        let steam = "address:CATEST0001";
        steam_controller(&mut rig, steam);
        rig.reactor.book.left(&place(steam, "/dev/input/event77"));
        for named in [steam, "address:catest0001", "model:28de:1303"] {
            let toml = format!("mode = \"unicast\"\npad = \"{named}\"\nhide = \"none\"\n");
            rig.reactor.profiles.put("couch", &toml).unwrap();
            let refused = refusal(ask(&mut rig, false).await.await.unwrap());
            assert_eq!(refused.code, ErrorCode::SetupFailed, "{named}");
            assert!(refused.message.contains("hide"), "{refused:?}");
            assert!(rig.reactor.setups.entries.is_empty());
        }

        rig.reactor.profiles.put("couch", PROFILE).unwrap();
        follow(&mut rig.reactor, 7, Phase::Held);
        let toml = format!(
            "mode = \"priority\"\nprimary = \"{steam}\"\nassist = \"model:054c:09cc\"\nhide = \"none\"\n"
        );
        rig.reactor.profiles.put("couch", &toml).unwrap();
        let refused = match ask_update(&mut rig).await.await.unwrap() {
            Err(Some(refusal)) => refusal,
            other => panic!("{other:?}"),
        };
        assert_eq!(refused.code, ErrorCode::SetupFailed);
        let entry = &rig.reactor.setups.entries["couch"];
        assert!(entry.taking.is_none() && entry.stopping.is_none());
        finish(&mut rig.reactor).await;
    }

    /// Gives the reactor a Steam of the test's own, with nothing in its
    /// list, and says where its file is.
    fn with_steam(rig: &mut Rig) -> PathBuf {
        let steam = rig._dir.path().join("config.vdf");
        let empty = "\"InstallConfigStore\"\n{\n\t\"controller_blacklist\"\t\t\"\"\n}\n";
        std::fs::write(&steam, empty).unwrap();
        let blacklist = Blacklist::open(vec![steam.clone()], rig._dir.path());
        rig.reactor.blacklist = Arc::new(blacklist);
        steam
    }

    /// What Steam's file has in its list.
    fn listed(steam: &Path) -> String {
        let text = std::fs::read_to_string(steam).unwrap();
        let line = text
            .lines()
            .find(|line| line.contains("controller_blacklist"))
            .unwrap();
        line.split('"').nth(3).unwrap().to_string()
    }

    /// A start takes its entries out of Steam's blacklist once what it
    /// made is dropped, which a later start of the same name doesn't wait
    /// for: the later one's entries are its own, and stay.
    #[tokio::test(flavor = "multi_thread")]
    async fn a_start_s_end_leaves_a_later_start_s_entries_in_steam_s_blacklist() {
        let mut rig = rig().await;
        let steam = with_steam(&mut rig);
        let list = |rig: &Rig, start: u32| {
            let models = ["054c/09cc".to_string()].into();
            let key = listing_key("couch", SetupId(start));
            rig.reactor.blacklist.set(&key, models);
        };
        // A setup with a pad only grabbed, and the same started again,
        // its pad grabbed, before the first is handed back and dropped.
        follow(&mut rig.reactor, 7, Phase::Running);
        list(&rig, 7);
        list(&rig, 8);
        rig.reactor
            .reported(Report::Stopped(SetupId(7), handed_back()))
            .await;
        finish(&mut rig.reactor).await;
        assert_eq!(listed(&steam), "054c/09cc", "the later start's");

        follow(&mut rig.reactor, 8, Phase::Running);
        rig.reactor
            .reported(Report::Stopped(SetupId(8), handed_back()))
            .await;
        finish(&mut rig.reactor).await;
        assert_eq!(listed(&steam), "", "taken out with the start it was for");
    }

    /// A hide the service refuses once it has re-bound the pad's driver
    /// leaves the descriptor the hide was asked with dead. The pad isn't
    /// taken on it, and the service isn't asked to hide the pad again for
    /// that setup: taken once it is back, it is grabbed where it is now.
    /// Asked each time, the service would re-bind and refuse without end,
    /// the pad leaving and returning for every program. Another start of
    /// the setup asks afresh. Needs a pad to open.
    #[tokio::test(flavor = "multi_thread")]
    async fn a_pad_whose_node_went_as_its_hide_was_refused_is_grabbed_from_then_on() {
        const TEST: &str = "a_pad_whose_node_went_as_its_hide_was_refused_is_grabbed_from_then_on";
        const NAME: &str = "Daemon Refused Pad";
        let wanted = |fake: &ctrlassist_test::FakePad| {
            let found = ctrlassist_device::connected()
                .unwrap()
                .into_iter()
                .find(|found| found.node == fake.event_node())
                .unwrap();
            Wanted {
                id: found.identifiers.id().to_string(),
                node: found.node,
                handed: Handed::default(),
            }
        };
        let Some((fake, held)) = a_pad(TEST, NAME) else {
            return;
        };
        drop(held);
        let dir = tempfile::Builder::new()
            .prefix("ca")
            .tempdir_in("/tmp")
            .unwrap();
        let path = dir.path().join("hider.sock");
        let script = Script {
            hold_hides: true,
            fail_hides: 1,
            ..Script::default()
        };
        let hider = FakeHider::scripted(&path, script).unwrap();
        let hiding = Arc::new(Hiding::new(&path));
        let taken = |wanted: Wanted, errand: &Arc<Errand>| {
            let (hiding, errand) = (Arc::clone(&hiding), Arc::clone(errand));
            tokio::task::spawn_blocking(move || {
                hiding.look();
                let holds = Holds::new(tokio::sync::mpsc::unbounded_channel().0);
                take(
                    &wanted,
                    &Database::parse(""),
                    ((&hiding, &errand), &holds),
                    HideMode::Full,
                )
            })
        };
        let hides = || {
            let hide = ctrlassist_test::Asked::Hide(String::new());
            hider.asked().iter().filter(|asked| **asked == hide).count()
        };

        // The service has the hide, and re-binds: the node goes from
        // under the descriptor the daemon opened, and then it refuses.
        let errand = Arc::new(Errand::default());
        let first = wanted(&fake);
        let id = first.id.clone();
        let taking = taken(first, &errand);
        hider.wait_held();
        drop(fake);
        hider.let_go();
        let untaken = taking.await.unwrap().map(|_| ()).unwrap_err();
        assert!(
            untaken.why().contains("went as the pad was taken"),
            "{untaken:?}"
        );

        // Back on a node of its own, the pad is grabbed where it is, and
        // the service hears nothing of it.
        let (fake, held) = a_pad(TEST, NAME).unwrap();
        drop(held);
        let back = wanted(&fake);
        assert_eq!(back.id, id, "the pad that went");
        let (pad, token) = taken(back, &errand).await.unwrap().unwrap();
        assert_eq!(token, None);
        assert_eq!(hides(), 1, "asked once for this setup");
        let mut bystander = open(fake.event_node(), &Handed::default())
            .and_then(|fd| read(fd, fake.event_node(), &Database::parse("")))
            .unwrap();
        assert!(bystander.grab().is_err(), "the setup's pad holds the grab");
        drop(pad);

        // The setup started again is another errand, which asks afresh,
        // of a service that hides the pad this time.
        let (_pad, token) = taken(wanted(&fake), &Arc::new(Errand::default()))
            .await
            .unwrap()
            .unwrap();
        assert!(token.is_some(), "hidden");
        assert_eq!(hides(), 2);
    }

    /// A pad whose raw node a setup holds is away while the hold has its
    /// event node, and gone only once the input thread says it was lost,
    /// which is said once. A hold that took nothing leaves the node's
    /// going the pad's own. What the holds say reaches the book on the
    /// hotplug watch's queue. A pad whose raw node changed is taken in as
    /// one that arrived.
    #[tokio::test(flavor = "multi_thread")]
    async fn a_pad_held_by_its_raw_node_is_gone_once_lost_and_not_as_its_node_goes() {
        let mut rig = rig().await;
        let (seen, mut heard) = tokio::sync::mpsc::unbounded_channel();
        let holds = Holds::new(seen);
        let node = "/nowhere/event1";
        let syspath = place(PRIMARY, node);
        let connected = |rig: &Rig| rig.reactor.book.pad(PRIMARY).unwrap().connected;
        rig.reactor
            .saw(Seen::RawNodeChanged(connecting(PRIMARY, node)))
            .await;
        assert!(connected(&rig), "taken in");

        holds.holding(&syspath);
        rig.reactor.saw(heard.try_recv().unwrap()).await;
        rig.reactor.saw(Seen::Left(syspath.clone())).await;
        assert!(connected(&rig), "away for the hold");
        for said in ["lost", "said once"] {
            holds.lost(PRIMARY);
            rig.reactor.saw(heard.try_recv().unwrap()).await;
            assert!(!connected(&rig), "{said}");
        }

        rig.reactor
            .saw(Seen::Arrived(connecting(PRIMARY, node)))
            .await;
        assert!(connected(&rig), "plugged in again");
        holds.holding(&syspath);
        holds.not_holding(&syspath);
        for _ in 0..2 {
            rig.reactor.saw(heard.try_recv().unwrap()).await;
        }
        rig.reactor.saw(Seen::Left(syspath)).await;
        assert!(!connected(&rig), "its node's going is its own");
        finish(&mut rig.reactor).await;
    }

    /// A virtual Steam Controller's serial is the same each time its
    /// setup runs, another for every other sink, setup and daemon, and
    /// one the kernel's driver can name the pad's battery by: a capital
    /// `F` and twelve hex digits.
    #[test]
    fn a_virtual_steam_controller_s_serial_is_its_own_and_kept() {
        let home = Path::new("/home/sam/.local/state/ctrlassist");
        let serial = serial_of(home, "couch", "virtual");
        assert_eq!(serial, serial_of(home, "couch", "virtual"));
        assert_eq!(serial.len(), 13, "{serial}");
        assert!(serial.starts_with('F'), "{serial}");
        assert!(
            serial
                .chars()
                .skip(1)
                .all(|digit| digit.is_ascii_digit() || ('A'..='F').contains(&digit)),
            "{serial}"
        );
        for other in [
            serial_of(home, "couch", "assist"),
            serial_of(home, "den", "virtual"),
            serial_of(
                Path::new("/home/kim/.local/state/ctrlassist"),
                "couch",
                "virtual",
            ),
        ] {
            assert_ne!(other, serial);
        }
    }

    /// A pad wanted by a setup stopped as it started isn't taken: the
    /// hiding service isn't asked to hide it, nothing grabs it, and why
    /// is the setup's stop. Needs a pad to open.
    #[tokio::test(flavor = "multi_thread")]
    async fn a_pad_wanted_by_a_setup_stopped_as_it_started_is_left_as_it_is() {
        const TEST: &str = "a_pad_wanted_by_a_setup_stopped_as_it_started_is_left_as_it_is";
        const NAME: &str = "Daemon Stopped Pad";
        let Some((fake, held)) = a_pad(TEST, NAME) else {
            return;
        };
        drop(held);
        let found = ctrlassist_device::connected()
            .unwrap()
            .into_iter()
            .find(|found| found.node == fake.event_node())
            .unwrap();
        let wanted = Wanted {
            id: found.identifiers.id().to_string(),
            node: found.node,
            handed: Handed::default(),
        };
        let dir = tempfile::Builder::new()
            .prefix("ca")
            .tempdir_in("/tmp")
            .unwrap();
        let path = dir.path().join("hider.sock");
        let hider = FakeHider::scripted(&path, Script::default()).unwrap();
        let hiding = Arc::new(Hiding::new(&path));
        let errand = Arc::new(Errand::default());
        hiding.end(&errand);

        let untaken = tokio::task::spawn_blocking(move || {
            hiding.look();
            let holds = Holds::new(tokio::sync::mpsc::unbounded_channel().0);
            take(
                &wanted,
                &Database::parse(""),
                ((&hiding, &errand), &holds),
                HideMode::Full,
            )
            .map(|_| ())
        })
        .await
        .unwrap()
        .unwrap_err();
        assert!(matches!(untaken, Untaken::Missing(_)), "{untaken:?}");
        assert_eq!(untaken.why(), STOPPED);
        let hide = ctrlassist_test::Asked::Hide(String::new());
        assert!(!hider.asked().contains(&hide), "{:?}", hider.asked());
        let mut bystander = open(fake.event_node(), &Handed::default())
            .and_then(|fd| read(fd, fake.event_node(), &Database::parse("")))
            .unwrap();
        bystander.grab().unwrap();
    }

    /// A Steam Controller is held by its raw node and never grabbed, so
    /// no grab says its node went as its hide was refused: the descriptor
    /// says so itself. It isn't taken on the dead node, and back on a new
    /// one it is held without the service being asked again. Needs a
    /// kernel that knows the pad, and its nodes this user's to open.
    #[tokio::test(flavor = "multi_thread")]
    async fn a_steam_controller_whose_node_went_as_its_hide_was_refused_is_not_asked_for_again() {
        use ctrlassist_test::{FakeSteamController, may_open_once_udev_is_done};
        const TEST: &str =
            "a_steam_controller_whose_node_went_as_its_hide_was_refused_is_not_asked_for_again";
        if !ctrlassist_test::can_make_steam_pads(TEST) {
            return;
        }
        let wanted = |fake: &FakeSteamController| {
            let node = fake.gamepad().expect("the driver makes the gamepad").event;
            let raw = fake.raw_node().expect("the driver makes a raw node");
            let ours =
                may_open_once_udev_is_done(&node, false) && may_open_once_udev_is_done(&raw, true);
            ours.then(|| {
                let pad = open(&node, &Handed::default())
                    .and_then(|fd| read(fd, &node, &Database::parse("")))
                    .unwrap();
                assert!(pad.identifiers().is_steam_controller());
                Wanted {
                    id: pad.identifiers().id().to_string(),
                    node,
                    handed: Handed::default(),
                }
            })
        };
        let fake = FakeSteamController::new().unwrap();
        let serial = fake.serial().to_string();
        let Some(first) = wanted(&fake) else {
            use std::io::Write as _;
            let _ = writeln!(
                std::io::stderr(),
                "SKIPPED {TEST}: the fake's nodes aren't this user's to open here"
            );
            return;
        };
        let dir = tempfile::Builder::new()
            .prefix("ca")
            .tempdir_in("/tmp")
            .unwrap();
        let path = dir.path().join("hider.sock");
        let script = Script {
            hold_hides: true,
            fail_hides: 1,
            ..Script::default()
        };
        let hider = FakeHider::scripted(&path, script).unwrap();
        let hiding = Arc::new(Hiding::new(&path));
        let taken = |wanted: Wanted, errand: &Arc<Errand>| {
            let (hiding, errand) = (Arc::clone(&hiding), Arc::clone(errand));
            tokio::task::spawn_blocking(move || {
                hiding.look();
                let holds = Holds::new(tokio::sync::mpsc::unbounded_channel().0);
                take(
                    &wanted,
                    &Database::parse(""),
                    ((&hiding, &errand), &holds),
                    HideMode::Full,
                )
            })
        };
        let hides = || {
            let hide = ctrlassist_test::Asked::Hide(String::new());
            hider.asked().iter().filter(|asked| **asked == hide).count()
        };

        // The service has the hide, and re-binds: the node goes from
        // under the descriptor the daemon opened, and then it refuses.
        let errand = Arc::new(Errand::default());
        let id = first.id.clone();
        let taking = taken(first, &errand);
        hider.wait_held();
        drop(fake);
        hider.let_go();
        let untaken = taking.await.unwrap().map(|_| ()).unwrap_err();
        assert!(
            untaken.why().contains("went as the pad was taken"),
            "{untaken:?}"
        );

        // Back on nodes of its own, the pad is held by its raw node, and
        // the service hears nothing of it.
        let fake = FakeSteamController::builder()
            .same_pad_as(&serial)
            .build()
            .unwrap();
        let back = wanted(&fake).expect("its nodes were this user's to open before");
        assert_eq!(back.id, id, "the pad that went");
        let (pad, token) = taken(back, &errand).await.unwrap().unwrap();
        assert_eq!(token, None);
        assert_eq!(hides(), 1, "asked once for this setup");
        assert!(fake.inputs_gone(), "held by its raw node");
        drop(pad);
    }
}
