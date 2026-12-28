//! The reactor: the one task that owns what the daemon knows and serves.
//!
//! Pads connecting and leaving, and every rpc, arrive here and are
//! handled one at a time, so nothing it owns needs a lock. What it knows
//! goes out as state, each key from a cache so a client that connects
//! later still receives it.

use std::collections::BTreeMap;
use std::fs::OpenOptions;
use std::os::fd::OwnedFd;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, Instant};

use ctrlassist_core::Level;
use ctrlassist_device::{Database, Found, FreeNode, InputThread, Pad, Way};
use ctrlassist_protocol::endpoint::{daemon, pad, profile, setup};
use ctrlassist_protocol::error::{ErrorCode, WireError};
use ctrlassist_protocol::profile::Identity;
use ctrlassist_protocol::serve::{self, Responder};
use ctrlassist_protocol::{VERSION, keys, payload, rpc};
use serde::Serialize;
use tokio::sync::mpsc::{UnboundedReceiver, UnboundedSender};
use tokio::sync::oneshot;
use tokio::task::JoinSet;
use tracing::{error, info, warn};
use zenoh::Session;
use zenoh::bytes::Encoding;
use zenoh::handlers::FifoChannelHandler;
use zenoh::query::{Query, Queryable};
use zenoh_ext::{AdvancedPublisher, AdvancedPublisherBuilderExt, CacheConfig, MissDetectionConfig};

use crate::audio::{AudioThread, Feed, Tone, Wanted};
use crate::book::{Book, Changed};
use crate::copied::Copied;
use crate::device_identity;
use crate::hiding::Hiding;
use crate::hotplug::{Holds, Seen};
use crate::mirror::Mirrors;
use crate::profiles::Profiles;
use crate::setups::{Done, Owed, Owing, Setups, caught};
use crate::store::Store;

/// Heartbeat period for sample-miss recovery on cached publishers: a
/// heartbeat goes out only in a period after a publish, so an idle key
/// costs a subscriber nothing.
const MISS_HEARTBEAT: Duration = Duration::from_millis(500);

/// How hard `identify` runs a pad's motors: plainly felt, short of full.
const BUZZ: Level = Level {
    strong: 0xa000,
    weak: 0xa000,
};

pub(crate) type Rpc = Queryable<FifoChannelHandler<Query>>;

/// The rpc families the reactor answers, one queryable each.
pub(crate) struct Rpcs {
    pub(crate) daemon: Rpc,
    pub(crate) pad: Rpc,
    pub(crate) profile: Rpc,
    pub(crate) setup: Rpc,
}

impl Rpcs {
    /// Declares every family on `session`.
    pub(crate) async fn declare(session: &Session) -> zenoh::Result<Self> {
        Ok(Self {
            daemon: session.declare_queryable(daemon::Incoming::wild()).await?,
            pad: session.declare_queryable(pad::Incoming::wild()).await?,
            profile: session.declare_queryable(profile::Incoming::wild()).await?,
            setup: session.declare_queryable(setup::Incoming::wild()).await?,
        })
    }
}

/// What the reactor owns.
pub(crate) struct Reactor {
    session: Session,
    pub(crate) book: Book,
    store: Store,
    pub(crate) profiles: Profiles,
    pub(crate) setups: Setups,
    /// The input thread, which runs the setups.
    pub(crate) input: Arc<InputThread>,
    /// The layouts of pads whose drivers don't present a gamepad's.
    pub(crate) database: Arc<Database>,
    /// How a setup's pads are kept from games.
    pub(crate) hiding: Arc<Hiding>,
    /// Blocking work under way for the setups, each piece coming back as
    /// what it did.
    pub(crate) work: JoinSet<Done>,
    /// One cached publisher per key published now.
    publishers: BTreeMap<String, AdvancedPublisher<'static>>,
    /// The running setups' pads and virtual pads, for a client to draw.
    pub(crate) mirrors: Mirrors,
    /// The buzzes under way; each ends itself.
    buzzes: JoinSet<()>,
    /// Each fed pad's turn at the tone it is told by.
    tones: crate::audio::Turns,
    /// What has been copied from a connected pad for a virtual pad to
    /// pass as one.
    pub(crate) copied: Copied,
    /// Whether a connected pad is being copied now.
    pub(crate) copying: bool,
    /// Steam's controller blacklist, for pads that are only grabbed.
    pub(crate) blacklist: Arc<crate::blacklist::Blacklist>,
    /// Whether the tests' fake pads are taken for pads to play with.
    pub(crate) test_pads: bool,
    /// The identities no virtual pad could be made as when last looked,
    /// uinput or uhid being closed to the daemon's user: a profile with a
    /// virtual pad of one doesn't start by itself until it can be made.
    pub(crate) unmakeable: Vec<Identity>,
    /// The daemon's own state, as last published.
    pub(crate) state: Option<payload::Daemon>,
    /// The pads that connected while another was being copied, to try
    /// if that one can't be: a pad another program has hidden can't.
    pub(crate) candidates: Vec<Found>,
    /// Who is owed an answer once work off the reactor comes back.
    pub(crate) owed: BTreeMap<Owing, Owed>,
    /// The last [`Owing`] noted.
    pub(crate) owings: u64,
    /// Whether the hiding service is being looked for, and whether it is
    /// to be looked for again once that look is back.
    looking: bool,
    look_again: bool,
    /// What says a pad's raw node is about to be held, ahead of what udev
    /// says of that.
    pub(crate) holds: Holds,
    /// The game-streaming host's streams asking about their pads.
    pub(crate) streams: crate::streams::Streams,
    /// What keeps the setups' audio in PipeWire, where there can be any,
    /// and what it was last asked for.
    pub(crate) audio: Option<AudioThread>,
    pub(crate) sounds: Wanted,
    /// What keeps it in each stream's session's PipeWire, by its socket,
    /// and what each was last asked for: one for each that a setup wants.
    pub(crate) stream_sounds: BTreeMap<PathBuf, (AudioThread, Wanted)>,
    /// Where a thread says how the audio is.
    pub(crate) audio_seen: Option<UnboundedSender<Seen>>,
    /// What each thread last said, the user's by none.
    pub(crate) heard_audio: BTreeMap<Option<PathBuf>, crate::audio::Said>,
}

impl std::fmt::Debug for Reactor {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Reactor")
            .field("book", &self.book)
            .finish_non_exhaustive()
    }
}

/// The kernel's numbers for USB and Bluetooth, from linux/input.h.
const BUS_USB: u16 = 3;
const BUS_BLUETOOTH: u16 = 5;

/// What `identify` buzzes of a free pad: its event node, and the place
/// in sysfs it was found at, so that a node given its name since, another
/// pad's, is refused rather than buzzed.
#[derive(Debug)]
pub(crate) struct ToBuzz {
    node: PathBuf,
    syspath: PathBuf,
    /// Whether to run its motors.
    pub(crate) buzz: bool,
    /// Whether to blink its lights, by its raw node: a free DualSense's
    /// or DualShock 4's.
    pub(crate) light: bool,
    /// Whether to play it a tone by its raw node: a free DualSense's on
    /// Bluetooth, which has no sound card.
    pub(crate) sound: bool,
    /// Whether it is played a tone already, into its sound card: its raw
    /// node not opening then leaves it told by that, and is no refusal.
    pub(crate) toned: bool,
    /// Its turn at a tone played by its raw node.
    turn: Arc<crate::audio::Turn>,
    /// What was handed over open: a stream's pad, closed to this user,
    /// is told apart on what its stream handed over.
    handed: crate::book::Handed,
}

/// Whether `descriptor` is open on the node at `syspath`, a place in
/// sysfs: the device number there is the descriptor's.
fn is_at(descriptor: &OwnedFd, syspath: &Path) -> bool {
    let Ok(stat) = rustix::fs::fstat(descriptor) else {
        return false;
    };
    let number = format!(
        "{}:{}",
        rustix::fs::major(stat.st_rdev),
        rustix::fs::minor(stat.st_rdev)
    );
    std::fs::read_to_string(syspath.join("dev")).is_ok_and(|there| there.trim() == number)
}

/// A node at `place` in sysfs, opened by its path or, where that is
/// closed to this user, as its stream handed it over. Any other failure
/// is the pad's own, a node that is another pad's now among them.
fn open_or_handed(to: &ToBuzz, node: &Path, place: &Path) -> std::io::Result<OwnedFd> {
    let options = OpenOptions::new().read(true).write(true).clone();
    match ctrlassist_device::open_node(node, place, &options) {
        Ok(file) => Ok(OwnedFd::from(file)),
        Err(error) if error.kind() == std::io::ErrorKind::PermissionDenied => {
            let handed = to.handed.open(node).ok_or(error)?;
            if !is_at(&handed, place) {
                return Err(std::io::Error::new(
                    std::io::ErrorKind::NotFound,
                    "what was handed over for its node is another pad's",
                ));
            }
            Ok(handed)
        }
        Err(error) => Err(error),
    }
}

/// A free pad's raw node, shared by what blinks it and what plays it a
/// tone.
type Shared = Arc<std::sync::Mutex<FreeNode>>;

fn locked(node: &Shared) -> std::sync::MutexGuard<'_, FreeNode> {
    node.lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
}

/// A free pad that plays the tone it is fed, by its speaker.
struct Fed(Shared);

impl crate::audio::Plays for Fed {
    fn way(&self) -> Way {
        Way::Speaker
    }

    fn play(&self, _: &[i8; 64], heard: Option<(Way, &[u8; 200])>) {
        if let Some((_, heard)) = heard {
            let _ = locked(&self.0).play(heard);
        }
    }
}

/// What an identify holds of a free pad while it lasts.
#[must_use = "dropping it stops the pad's motors and gives its lights back to its driver"]
struct Told {
    /// Its event node, while the kernel's driver buzzes it: dropped, its
    /// motors stop.
    #[expect(dead_code, reason = "held for its drop, which stops the pad's motors")]
    pad: Option<Pad>,
    /// Its raw node, while that is what it is told apart by: dropped, its
    /// motors stop and its lights are its driver's again.
    raw: Option<Shared>,
}

/// The pad's event node, open to buzz it by.
fn event_node(to: &ToBuzz) -> std::io::Result<OwnedFd> {
    open_or_handed(to, &to.node, &to.syspath)
}

/// The pad's raw node, open to blink it and to play to it by, where it
/// has one that can be had: opened by its path, which the seat user may
/// do only where a rule says so, or as its stream handed it over.
fn raw_node(to: &ToBuzz) -> Option<FreeNode> {
    let (place, node) = FreeNode::node_of(&to.syspath)?;
    FreeNode::from_fd(open_or_handed(to, &node, &place).ok()?).ok()
}

/// Begins telling a free pad apart, as far as it can be.
fn tell(to: &ToBuzz) -> Result<Told, WireError> {
    let refused = |error: &dyn std::fmt::Display| {
        WireError::refusal(ErrorCode::PadRefused, format!("the pad refused: {error}"))
    };
    // A pad whose raw node is opened is buzzed there too: a report
    // without rumble is the end of the driver's own.
    let raw = (to.light || to.sound).then(|| raw_node(to)).flatten();
    if let Some(mut raw) = raw {
        if to.buzz {
            raw.rumble(BUZZ).map_err(|error| refused(&error))?;
        }
        if to.light {
            raw.blink(true).map_err(|error| refused(&error))?;
        }
        let raw = Arc::new(std::sync::Mutex::new(raw));
        if to.sound && locked(&raw).plays() {
            crate::audio::feed_tone(Feed::new(Fed(Arc::clone(&raw))), Arc::clone(&to.turn));
        }
        return Ok(Told {
            pad: None,
            raw: Some(raw),
        });
    }
    if !to.buzz {
        // The tone it was played into its sound card is what it is told
        // by, with nothing here to hold for it.
        if to.toned {
            return Ok(Told {
                pad: None,
                raw: None,
            });
        }
        return Err(WireError::refusal(
            ErrorCode::NothingToIdentifyBy,
            "the pad's raw interface, which its lights and its speaker are reached by, can't be opened"
                .to_string(),
        ));
    }
    let fd = event_node(to).map_err(|error| refused(&error))?;
    let mut pad = Pad::from_fd(fd).map_err(|error| refused(&error))?;
    pad.rumble(BUZZ).map_err(|error| refused(&error))?;
    Ok(Told {
        pad: Some(pad),
        raw: None,
    })
}

/// Tells a pad apart for `millis`: its motors run, and a free pad's
/// lights blink and its tone plays where its raw node can be opened. The
/// reply goes once the pad has taken the first of it, or with why it
/// can't.
async fn buzz(to: ToBuzz, millis: u32, responder: Responder<pad::Identify>) {
    let light = to.light;
    let told = match tokio::task::spawn_blocking(move || tell(&to)).await {
        Ok(Ok(told)) => told,
        Ok(Err(refusal)) => return responder.err(&refusal).await,
        Err(error) => {
            return responder.err(&WireError::internal(error.to_string())).await;
        }
    };
    responder.ok(&rpc::Ack {}).await;
    // The caller's own duration. Dropping what is held stops the pad's
    // motors and gives its lights back, here or wherever this task is
    // dropped.
    let (began, lasts) = (Instant::now(), Duration::from_millis(u64::from(millis)));
    let blink = Duration::from_millis(ctrlassist_device::BLINK_MS);
    while let Some(left) = lasts
        .checked_sub(began.elapsed())
        .filter(|left| !left.is_zero())
    {
        let Some(raw) = told.raw.as_ref().filter(|_| light) else {
            tokio::time::sleep(left).await;
            break;
        };
        // On for one blink and off for the next, from on.
        let blinks = began.elapsed().as_millis() / blink.as_millis();
        let on = blinks.is_multiple_of(2);
        let raw = Arc::clone(raw);
        let _ = tokio::task::spawn_blocking(move || locked(&raw).blink(on)).await;
        let next = blink * u32::try_from(blinks + 1).unwrap_or(u32::MAX);
        tokio::time::sleep(next.min(lasts).saturating_sub(began.elapsed())).await;
    }
    let _ = tokio::task::spawn_blocking(move || {
        if let Some(raw) = &told.raw {
            let _ = locked(raw).give_back();
        }
        drop(told);
    })
    .await;
}

impl Reactor {
    #[expect(
        clippy::too_many_arguments,
        reason = "each is one of the things the reactor owns; a struct of them would only move the list"
    )]
    pub(crate) fn new(
        session: Session,
        book: Book,
        store: Store,
        profiles: Profiles,
        input: Arc<InputThread>,
        database: Database,
        hiding: Hiding,
        copied: Copied,
        holds: Holds,
    ) -> Self {
        let mirrors = Mirrors::new(session.clone(), &input);
        Self {
            session,
            book,
            store,
            profiles,
            setups: Setups::default(),
            mirrors,
            input,
            database: Arc::new(database),
            hiding: Arc::new(hiding),
            work: JoinSet::new(),
            publishers: BTreeMap::new(),
            buzzes: JoinSet::new(),
            tones: crate::audio::Turns::default(),
            copied,
            copying: false,
            blacklist: Arc::new(crate::blacklist::Blacklist::none()),
            test_pads: false,
            unmakeable: Vec::new(),
            state: None,
            candidates: Vec::new(),
            owed: BTreeMap::new(),
            owings: 0,
            looking: false,
            look_again: false,
            holds,
            streams: crate::streams::Streams::default(),
            audio: None,
            sounds: Wanted::default(),
            stream_sounds: BTreeMap::new(),
            audio_seen: None,
            heard_audio: BTreeMap::new(),
        }
    }

    /// Publishes the daemon's own state.
    pub(crate) async fn publish_daemon(&mut self, state: payload::Daemon) -> zenoh::Result<()> {
        self.publish(keys::daemon(), &state).await?;
        self.state = Some(state);
        Ok(())
    }

    /// Says how pads are hidden now, if that isn't what was last said:
    /// the hiding service may be found after the daemon started, and its
    /// connection may break. What was found is read as it stands, never
    /// waiting on a request to the service under way.
    pub(crate) async fn publish_hiding(&mut self) {
        let (now, version) = (self.hiding.mechanism(), self.hiding.service_version());
        let Some(state) = self
            .state
            .clone()
            .filter(|state| state.hiding != now || state.hider_version != version)
        else {
            return;
        };
        let state = payload::Daemon {
            hiding: now,
            hider_version: version,
            ..state
        };
        if let Err(error) = self.publish_daemon(state).await {
            warn!(%error, "publishing the daemon's state failed");
        }
    }

    /// Says how the audio is, if that isn't what was last said.
    pub(crate) async fn publish_audio(&mut self, audio: payload::Audio) {
        let Some(state) = self.state.clone().filter(|state| state.audio != audio) else {
            return;
        };
        if let Err(error) = self
            .publish_daemon(payload::Daemon { audio, ..state })
            .await
        {
            warn!(%error, "publishing the daemon's state failed");
        }
    }

    /// Looks for the hiding service, off the reactor: as the daemon
    /// starts, and each time the service's socket is made or made to take
    /// connections while it isn't known to be there. What was found is published when the look comes
    /// back, and the pads grabbed for want of the service are hidden if
    /// it is there. One look at a time: a socket made during one has
    /// another once it is back.
    pub(crate) fn look_for_the_hiding_service(&mut self) {
        self.look_with(Hiding::look);
    }

    /// Looks for the hiding service by `look`. A look that panics ends as
    /// one that found nothing, and comes back all the same, so that the
    /// next socket made is looked at, and a start waiting for it goes on.
    pub(crate) fn look_with(&mut self, look: fn(&Hiding)) {
        if self.looking {
            self.look_again = true;
            return;
        }
        self.looking = true;
        let hiding = Arc::clone(&self.hiding);
        self.work.spawn_blocking(move || {
            caught(
                "looking for the hiding service",
                || look(&hiding),
                || hiding.looked(),
            );
            Done::Looked
        });
    }

    /// A look for the hiding service is back.
    pub(crate) fn looked(&mut self) {
        self.looking = false;
        if std::mem::take(&mut self.look_again) {
            self.look_for_the_hiding_service();
        }
    }

    /// Publishes what a virtual pad can present itself as, and whether
    /// each can be made now: through uinput, or for a DualSense through
    /// uhid, or for a Steam Controller through uhid with the kernel's
    /// driver for it loaded.
    pub(crate) async fn publish_identities(&mut self) -> zenoh::Result<()> {
        let writable = |node: &str| OpenOptions::new().write(true).open(node).is_ok();
        let uinput = writable("/dev/uinput");
        let available = |identity| match identity {
            Identity::DualSense => writable("/dev/uhid"),
            Identity::SteamController => {
                writable("/dev/uhid") && Path::new("/sys/bus/hid/drivers/hid-steam").exists()
            }
            Identity::Generic | Identity::Xbox => uinput,
        };
        self.unmakeable = Identity::ALL
            .into_iter()
            .filter(|identity| !available(*identity))
            .collect();
        for identity in Identity::ALL {
            let device = device_identity(identity);
            let (vendor, product) = device.model();
            let available = !self.unmakeable.contains(&identity);
            let body = payload::Identity {
                id: identity.as_str().to_string(),
                name: device.name().to_string(),
                vendor,
                product,
                available,
            };
            self.publish(keys::identity(identity.as_str()), &body)
                .await?;
        }
        Ok(())
    }

    /// Publishes `body` on `key`, from a cache.
    pub(crate) async fn publish(
        &mut self,
        key: String,
        body: &impl Serialize,
    ) -> zenoh::Result<()> {
        let bytes = serde_json::to_vec(body)?;
        if !self.publishers.contains_key(&key) {
            let publisher = self
                .session
                .declare_publisher(key.clone())
                .encoding(Encoding::APPLICATION_JSON)
                .cache(CacheConfig::default().max_samples(1))
                .sample_miss_detection(
                    MissDetectionConfig::default().sporadic_heartbeat(MISS_HEARTBEAT),
                )
                .publisher_detection()
                .await?;
            self.publishers.insert(key.clone(), publisher);
        }
        self.publishers[&key].put(bytes).await
    }

    /// Takes `key` back: subscribers see it deleted.
    pub(crate) async fn unpublish(&mut self, key: &str) {
        if let Some(publisher) = self.publishers.remove(key)
            && let Err(error) = publisher.delete().await
        {
            warn!(key, %error, "withdrawing state failed");
        }
    }

    /// Publishes every pad in the book.
    pub(crate) async fn publish_pads(&mut self) -> zenoh::Result<()> {
        let ids: Vec<String> = self.book.ids().map(str::to_string).collect();
        for id in ids {
            self.publish_pad(&id).await?;
        }
        Ok(())
    }

    async fn publish_pad(&mut self, id: &str) -> zenoh::Result<()> {
        match self.book.pad(id) {
            Some(pad) => {
                let pad = payload::Pad {
                    rumble: self.rumble_now(id),
                    identify: self.identifiable(id),
                    ..pad
                };
                self.publish(keys::pad(&keys::pad_id(id)), &pad).await
            }
            None => Ok(()),
        }
    }

    /// Whether the pad can be rumbled now, which is what is published and
    /// what `identify` goes by: what its event node said when last asked,
    /// but for a Steam Controller a setup reads, which is rumbled through
    /// its raw node whatever its kernel driver has. A setup that names it
    /// and doesn't read it, waiting for it or having refused it, makes no
    /// difference.
    pub(crate) fn rumble_now(&self, id: &str) -> Option<bool> {
        if self.book.is_steam_controller(id) && self.setups.reads(id) {
            Some(true)
        } else {
            self.book.rumble(id)
        }
    }

    /// Publishes every profile kept.
    pub(crate) async fn publish_profiles(&mut self) -> zenoh::Result<()> {
        let names: Vec<String> = self.profiles.names().map(str::to_string).collect();
        for name in names {
            self.publish_profile(&name).await?;
        }
        Ok(())
    }

    async fn publish_profile(&mut self, name: &str) -> zenoh::Result<()> {
        match self.profiles.profile(name) {
            Some(profile) => self.publish(keys::profile(name), &profile).await,
            None => Ok(()),
        }
    }

    pub(crate) async fn profile_rpc(&mut self, query: Query) {
        match profile::Incoming::receive(query).await {
            Some(((), profile::Incoming::Validate(request, responder))) => {
                let validation = rpc::Validation {
                    problem: Profiles::problem(&request.toml),
                };
                responder.ok(&validation).await;
            }
            Some(((), profile::Incoming::Schema((), responder))) => {
                let form = rpc::PresetForm {
                    fields: ctrlassist_protocol::form::fields(),
                };
                responder.ok(&form).await;
            }
            Some(((), profile::Incoming::Put(request, responder))) => {
                let (name, toml) = (request.name.clone(), request.toml.clone());
                let put = self
                    .keep_profiles(move |profiles| profiles.put(&name, &toml))
                    .await;
                match put {
                    Ok(()) => {
                        info!(profile = request.name, "a profile was put");
                        if let Err(error) = self.publish_profile(&request.name).await {
                            warn!(profile = request.name, %error, "publishing a profile failed");
                        }
                        // A setup that runs it takes the change up, as
                        // one does a profile a reload found changed,
                        // and the put is answered with what came of it.
                        self.update_put(&request.name, responder).await;
                        self.profile_changed(&request.name).await;
                        self.start_if_it_can(&request.name).await;
                    }
                    Err(refusal) => responder.err(&refusal).await,
                }
            }
            Some(((), profile::Incoming::Delete(request, responder))) => {
                let name = request.name.clone();
                let deleted = self
                    .keep_profiles(move |profiles| profiles.delete(&name))
                    .await;
                match deleted {
                    Ok(()) => {
                        info!(profile = request.name, "a profile was deleted");
                        self.unpublish(&keys::profile(&request.name)).await;
                        responder.ok(&rpc::Ack {}).await;
                        self.profile_changed(&request.name).await;
                    }
                    Err(refusal) => responder.err(&refusal).await,
                }
            }
            // Refused already, with a typed error.
            None => {}
        }
    }

    /// Publishes a pad's state; a failure is logged.
    pub(crate) async fn publish_pad_logged(&mut self, id: &str) {
        if let Err(error) = self.publish_pad(id).await {
            warn!(pad = id, %error, "publishing a pad's state failed");
        }
    }

    /// Changes the profiles off the async runtime's workers, since that
    /// writes and syncs files: on a copy, which is kept once changed. The
    /// reactor waits for it, so nothing else sees the profiles meanwhile.
    /// What the change says comes back; nothing if it panicked, which
    /// leaves them as they were.
    async fn change_profiles<T: Send + 'static>(
        &mut self,
        change: impl FnOnce(&mut Profiles) -> T + Send + 'static,
    ) -> Option<T> {
        let mut profiles = self.profiles.clone();
        let changed = tokio::task::spawn_blocking(move || {
            let said = change(&mut profiles);
            (profiles, said)
        })
        .await;
        match changed {
            Ok((profiles, said)) => {
                self.profiles = profiles;
                Some(said)
            }
            Err(error) => {
                error!(%error, "changing the profiles panicked; they are as they were");
                None
            }
        }
    }

    /// Puts or deletes a profile, as [`change_profiles`](Self::change_profiles).
    async fn keep_profiles(
        &mut self,
        change: impl FnOnce(&mut Profiles) -> Result<(), WireError> + Send + 'static,
    ) -> Result<(), WireError> {
        self.change_profiles(change)
            .await
            .unwrap_or_else(|| Err(WireError::internal("changing the profiles failed")))
    }

    /// Saves the known pads, off the async runtime's workers.
    async fn save(&self) {
        let (store, known) = (self.store.clone(), self.book.known());
        match tokio::task::spawn_blocking(move || store.save(&known)).await {
            Ok(Ok(())) => {}
            Ok(Err(error)) => {
                warn!(%error, "the known pads couldn't be saved; they are kept until the daemon stops");
            }
            Err(error) => error!(%error, "saving the known pads panicked"),
        }
    }

    /// Takes in what the hotplug watch saw.
    pub(crate) async fn saw(&mut self, seen: Seen) {
        let arrived = matches!(
            seen,
            Seen::Arrived(_) | Seen::RawNodeChanged(_) | Seen::Overran { .. }
        );
        self.take_in(seen).await;
        // A pad a stream asked about that a look couldn't tell, udev not
        // having finished with it then, may be told now.
        if arrived {
            self.look_at_strangers();
        }
        // A pad's node may have come or gone with nothing of its setup
        // changed, as one told of only once the setup runs.
        self.want_audio();
    }

    async fn take_in(&mut self, seen: Seen) {
        match seen {
            Seen::Arrived(found) => self.took_in(found).await,
            Seen::Audio(from, said) => self.audio_said(from, said).await,
            // A pad whose node went for a re-bind the hiding service
            // asked is away, and nothing is said of it unless its anchor
            // goes.
            Seen::Left(syspath) => {
                let gone = self.book.left(&syspath).into_iter().collect();
                self.gone(gone).await;
            }
            Seen::Unplugged(device) => {
                let gone = self.book.unplugged(&device);
                self.gone(gone).await;
            }
            Seen::Rebinding { anchor, present } => self.book.rebinding(&anchor, &present),
            // Said before the raw node is opened, so heard before the
            // node it takes away is heard going.
            Seen::Holding(syspath) => self.book.holding(&syspath),
            Seen::NotHolding(syspath) => self.book.not_holding(&syspath),
            Seen::Lost(id) => {
                if self.book.lost(&id) {
                    info!(pad = id, "a pad disconnected");
                    self.publish_pad_logged(&id).await;
                }
            }
            // Taken in as any arrival, and then what was refused for its
            // raw node is tried again: what may be done with it may have
            // changed, as when a rule that gives it to the seat is
            // applied.
            Seen::RawNodeChanged(found) => {
                let id = found.identifiers.id().to_string();
                self.took_in(found).await;
                self.try_refused_again(&id).await;
            }
            // Looked for unless it is there as far as the daemon knows: a
            // look would start a service nothing needs. A service gone
            // from under hidden pads is known gone as they come back.
            Seen::HiderSocket => {
                if self.hiding.mechanism() != payload::Hiding::Service {
                    self.look_for_the_hiding_service();
                }
            }
            // logind has given the seat's devices to whoever is in front
            // of it now, with no word from udev of any of them.
            Seen::SeatChanged => self.seat_changed().await,
            Seen::Battery { under, battery } => {
                for id in self.book.set_battery(&under, battery) {
                    self.publish_pad_logged(&id).await;
                    if let Some(setup) = self.book.pad(&id).and_then(|pad| pad.setup) {
                        self.say_battery(&setup).await;
                    }
                }
            }
            Seen::Rumble {
                node,
                syspath,
                rumble,
            } => {
                if let Some(id) = self.book.learned(&node, &syspath, rumble) {
                    self.save().await;
                    self.publish_pad_logged(&id).await;
                }
            }
            Seen::Overran { connected, anchors } => {
                warn!(
                    "udev's events overran the hotplug watch; what is connected was looked at again"
                );
                let gone = self.book.reconcile(&connected, &anchors);
                self.gone(gone).await;
                for found in connected {
                    self.took_in(found).await;
                }
            }
        }
    }

    /// Takes in a pad connected, or one already connected changed.
    async fn took_in(&mut self, found: Found) {
        if found.identifiers.is_test_pad() && !self.test_pads {
            return;
        }
        self.copy_from(&found);
        let changed = self.book.arrived(&found);
        // Before anything is published of it or started for it, and again
        // at each change of a node already here, which is how a rule that
        // opens or closes it to this user is heard.
        let closed = crate::setups::closed_to_us(&found.node, &self.book.handed());
        if let Some(id) = self.book.set_closed(&found.node, &found.syspath, closed) {
            if closed {
                info!(pad = id, "a pad is closed to this user");
            } else {
                info!(pad = id, "a pad is open to this user");
            }
            if changed.is_empty() {
                self.publish_pad_logged(&id).await;
                if !closed {
                    self.pad_opened(&id).await;
                }
            }
        }
        // The last is the pad that connected, if one did. One back on the
        // anchor it was away from, as from the hiding service hiding it or
        // showing it again, came back by itself: nobody plugged it in, and
        // to its clients it never left.
        let restored = changed
            .last()
            .is_some_and(|pad| self.book.was_restored(&pad.id));
        match changed.last() {
            // A pad read through its raw node is never re-bound: its node
            // went because that was held, and is back as it was let go.
            Some(pad) if restored && found.identifiers.is_steam_controller() => info!(
                pad = pad.id,
                name = found.identifiers.name,
                "a pad is back from its raw node being held"
            ),
            Some(pad) if restored => info!(
                pad = pad.id,
                name = found.identifiers.name,
                "a pad is back from a re-bind of its driver"
            ),
            Some(pad) => info!(
                pad = pad.id,
                name = found.identifiers.name,
                "a pad connected"
            ),
            None => {}
        }
        if changed.iter().any(|changed| changed.remembered) {
            self.save().await;
        }
        for changed in &changed {
            self.publish_pad_logged(&changed.id).await;
        }
        if let Some(Changed { id, .. }) = changed.last() {
            // One back from a re-bind prompts nothing: a setup stopped by
            // hand would otherwise start again at once.
            self.pad_arrived(id, !restored).await;
            if !restored {
                // A profile that was waiting for this pad may start now.
                self.start_what_can(Some(id)).await;
                // And a setup refused a kept change for the want of it
                // may take the change.
                self.retake_all().await;
            }
        }
    }

    /// Says that each of `gone` has disconnected.
    async fn gone(&mut self, gone: Vec<String>) {
        for pad in &gone {
            info!(pad, "a pad disconnected");
            self.publish_pad_logged(pad).await;
        }
    }

    async fn daemon_rpc(&mut self, query: Query) {
        match daemon::Incoming::receive(query).await {
            Some(((), daemon::Incoming::Info((), responder))) => {
                let info = rpc::ServiceInfo {
                    version: VERSION.to_string(),
                    keys: self.publishers.keys().cloned().collect(),
                    config: String::new(),
                };
                responder.ok(&info).await;
            }
            // Read off the reactor's task, so that a slow `/proc` or udev
            // holds up nothing else.
            Some(((), daemon::Incoming::Host((), responder))) => {
                tokio::spawn(async move {
                    match tokio::task::spawn_blocking(ctrlassist_runtime::host::read).await {
                        Ok(report) => responder.ok(&report).await,
                        Err(error) => {
                            let refusal = WireError::internal(format!(
                                "the host report couldn't be read: {error}"
                            ));
                            responder.err(&refusal).await;
                        }
                    }
                });
            }
            Some(((), daemon::Incoming::Reload((), responder))) => {
                let reloaded = self.reload().await;
                responder.ok(&reloaded).await;
            }
            // Refused already, with a typed error.
            None => {}
        }
    }

    /// Reads the daemon's files again, publishes what changed, starts
    /// what can now start by itself, and sets the running setups whose
    /// profiles changed to taking them up.
    async fn reload(&mut self) -> rpc::ReloadReport {
        let (changed, removed) = self
            .change_profiles(Profiles::reload)
            .await
            .unwrap_or_default();
        info!(?changed, ?removed, "the profiles were read again");
        for name in &removed {
            self.unpublish(&keys::profile(name)).await;
        }
        let mut wrong = Vec::new();
        for name in &changed {
            if let Err(error) = self.publish_profile(name).await {
                warn!(profile = name, %error, "publishing a profile failed");
            }
            wrong.extend(
                self.profiles
                    .profile(name)
                    .filter(|profile| profile.problem.is_some()),
            );
        }
        let updating = self.update_reloaded(&changed).await;
        // One that wasn't updated, or whose profile is gone, runs
        // another text than is kept.
        for name in changed.iter().chain(&removed) {
            self.profile_changed(name).await;
        }
        for name in &changed {
            if !updating.contains(name) {
                self.start_if_it_can(name).await;
            }
        }
        rpc::ReloadReport {
            changed,
            removed,
            wrong,
            updating,
        }
    }

    /// The node to buzz for an `identify`, or why not; no node for a pad
    /// a setup holds or a virtual pad, which have been buzzed through the
    /// input thread.
    pub(crate) fn buzzable(
        &self,
        request: &rpc::IdentifyRequest,
    ) -> Result<Option<ToBuzz>, WireError> {
        if !(1..=rpc::IDENTIFY_MAX_MS).contains(&request.millis) {
            return Err(WireError::bad_request(format!(
                "a buzz lasts from 1 to {} ms, not {}",
                rpc::IDENTIFY_MAX_MS,
                request.millis
            )));
        }
        if !request.by.has_any() {
            return Err(WireError::bad_request(
                "nothing to identify the pad by was asked for",
            ));
        }
        let nothing = |pad: &str| {
            WireError::refusal(
                ErrorCode::NothingToIdentifyBy,
                format!("{pad} has no lights or speaker that it can be told by now"),
            )
        };
        // A setup's virtual pad shows where the setup sends what a game
        // asks of it: the pads its feedback goes to are buzzed and
        // blinked through the input thread. Not by its own node, as a
        // game would: a Steam Controller's is a raw node, which taken
        // open has the kernel's driver take the gamepad from games, and
        // a DualSense's event node has no rumble where the kernel's
        // driver was built without it.
        if let Some((setup, sink)) = rpc::parse_virtual_pad(&request.pad) {
            // Its tone is played into its sink, as a game's sound is.
            let output = crate::audio::Voice::new(setup, sink, false).output;
            let tone = (request.by.sound
                && self
                    .sounds
                    .voices
                    .iter()
                    .any(|voice| voice.output == output))
            .then_some(Tone::Sink(output));
            let tone = tone.zip(self.audio.as_ref());
            let made = self.setups.setup(setup).and_then(|setup| {
                let at = setup.sinks.iter().position(|made| made.name == sink)?;
                setup.sinks[at].node.is_some().then_some(at)
            });
            return match made {
                Some(at) => {
                    // Only a pad the setup has hidden has lights written
                    // by the input thread: a setup with none has none to
                    // blink. Which of its pads the virtual pad's feedback
                    // goes to now is the input thread's to know.
                    let level = request.by.buzz.then_some(BUZZ);
                    let light = request.by.light
                        && self
                            .setups
                            .hidden(setup)
                            .any(|pad| self.book.has_lights(pad));
                    let told = if level.is_some() || light {
                        self.buzz_sink(setup, at, level, light, request.millis)
                    } else {
                        Err(nothing(&request.pad))
                    };
                    // A setup that can't be asked now is why not, unless
                    // its tone is played all the same.
                    if tone.is_none() {
                        told?;
                    }
                    if let Some((tone, audio)) = tone {
                        audio.tone(tone);
                    }
                    Ok(None)
                }
                None => Err(WireError::refusal(
                    ErrorCode::UnknownPad,
                    format!("no setup has a virtual pad {setup}/{sink} now"),
                )),
            };
        }
        let id = self.book.resolve(&request.pad)?;
        // A pad that isn't there is said to be that, before anything it
        // lacks: one away is there in a moment, as its driver is
        // re-bound. One a setup holds is reached through the setup.
        let node = match self.book.user(id) {
            Some(_) => None,
            None if self.book.is_away(id) => {
                return Err(WireError::refusal(
                    ErrorCode::PadRefused,
                    format!(
                        "{id} is away: its driver is being re-bound, which takes a moment, or another program holds its raw interface, as Steam does, and the controller is back once that program lets it go"
                    ),
                ));
            }
            None => Some(self.book.placed_node(id).ok_or_else(|| {
                WireError::refusal(ErrorCode::PadDisconnected, format!("{id} isn't connected"))
            })?),
        };
        // A Steam Controller a setup reads is rumbled through its raw node,
        // and can always be. Any other, free or waited for by a setup,
        // could be only by holding its raw node for the buzz, which would
        // take its joystick from games and give it back as a pad plugged
        // in: it is buzzed through its kernel driver, or not at all.
        //
        // A DualSense or a DualShock 4 a setup has hidden has its lights
        // written by the input thread, which blinks them.
        let light = request.by.light && self.book.has_lights(id) && self.setups.hides(id);
        let buzz = request.by.buzz && self.rumble_now(id) != Some(false);
        // A DualSense plays a tone: by what feeds it, on Bluetooth, where
        // a setup has it hidden, and else into its sound card, on USB.
        let tone = request.by.sound.then(|| self.tone_for(id)).flatten();
        // A free one of those is reached by its raw node, opened for as
        // long as this lasts: its lights, and on Bluetooth, where it has
        // no sound card, its speaker. Whether the node can be opened is
        // found as it is tried.
        let free = node.is_some();
        let free_light = free && request.by.light && self.book.has_lights(id);
        let on_bluetooth = self.book.speaker_on(id) == Some(BUS_BLUETOOTH);
        let free_sound = free && request.by.sound && tone.is_none() && on_bluetooth;
        let more = light || tone.is_some() || free_light || free_sound;
        if !request.by.buzz && !more {
            return Err(nothing(id));
        }
        if !buzz && !more {
            let why = if self.book.is_steam_controller(id) {
                format!(
                    "{id} is a Steam Controller that this system's kernel gives no rumble of its own: it can be buzzed while a running profile is using it"
                )
            } else {
                format!("{id} has no rumble to buzz with")
            };
            return Err(WireError::refusal(ErrorCode::PadWithoutRumble, why));
        }
        let Some((node, syspath)) = node else {
            if buzz || light {
                let setup = self.book.user(id).unwrap_or_default();
                let level = buzz.then_some(BUZZ);
                self.buzz(setup, id, level, light, request.millis)?;
            }
            self.play(tone);
            return Ok(None);
        };
        let toned = tone.is_some();
        self.play(tone);
        if !(buzz || free_light || free_sound) {
            return Ok(None);
        }
        Ok(Some(ToBuzz {
            node: node.to_path_buf(),
            syspath: syspath.to_path_buf(),
            buzz,
            light: free_light,
            sound: free_sound,
            toned,
            turn: self.tones.of(id),
            handed: self.book.handed(),
        }))
    }

    /// Whether `identify` has anything to tell the pad `id` by now, which
    /// is what is published: a buzz, lights the input thread writes, or a
    /// free pad's by its raw node, which is found to open or not only as
    /// it is tried, or a speaker.
    pub(crate) fn identifiable(&self, id: &str) -> bool {
        let free = self.book.user(id).is_none();
        let lights = self.book.has_lights(id) && (free || self.setups.hides(id));
        let on_bluetooth = self.book.speaker_on(id) == Some(BUS_BLUETOOTH);
        self.rumble_now(id) != Some(false)
            || lights
            || self.tone_for(id).is_some()
            || (free && on_bluetooth)
    }

    /// Where the pad `id` would be played a tone, if it can be now.
    fn tone_for(&self, id: &str) -> Option<Tone> {
        self.audio.as_ref()?;
        let bus = self.book.speaker_on(id)?;
        let feeds = self.hiding.feeds.lock();
        let feeds = feeds.unwrap_or_else(std::sync::PoisonError::into_inner);
        // A feed is kept past the pad it was taken from, and goes nowhere
        // then: only a pad a setup has hidden now is played to by its own.
        if self.setups.hides(id)
            && let Some(feed) = feeds.get(id)
        {
            return Some(Tone::Feed(feed.clone(), self.tones.of(id)));
        }
        let (node, _) = self.book.placed_node(id)?;
        (bus == BUS_USB).then(|| Tone::Card(node.to_path_buf()))
    }

    fn play(&self, tone: Option<Tone>) {
        if let Some((tone, audio)) = tone.zip(self.audio.as_ref()) {
            audio.tone(tone);
        }
    }

    async fn pad_rpc(&mut self, query: Query) {
        match pad::Incoming::receive(query).await {
            Some(((), pad::Incoming::Identify(request, responder))) => {
                match self.buzzable(&request) {
                    Ok(Some(to)) => {
                        self.buzzes.spawn(buzz(to, request.millis, responder));
                    }
                    Ok(None) => responder.ok(&rpc::Ack {}).await,
                    Err(refusal) => responder.err(&refusal).await,
                }
            }
            Some(((), pad::Incoming::Forget(request, responder))) => {
                match self.book.forget(&request.pad) {
                    Ok(id) => {
                        self.save().await;
                        self.unpublish(&keys::pad(&keys::pad_id(&id))).await;
                        info!(pad = id, "a pad was forgotten");
                        responder.ok(&rpc::Ack {}).await;
                    }
                    Err(refusal) => responder.err(&refusal).await,
                }
            }
            // Refused already, with a typed error.
            None => {}
        }
    }

    /// Runs until told to stop. What it published goes with it.
    pub(crate) async fn run(
        mut self,
        rpcs: Rpcs,
        mut seen: UnboundedReceiver<Seen>,
        mut streams: UnboundedReceiver<crate::streams::Said>,
        mut reports: crate::Reports,
        mut stop: oneshot::Receiver<()>,
    ) {
        loop {
            tokio::select! {
                _ = &mut stop => break,

                Ok(query) = rpcs.daemon.recv_async() => self.daemon_rpc(query).await,
                Ok(query) = rpcs.pad.recv_async() => self.pad_rpc(query).await,
                Ok(query) = rpcs.profile.recv_async() => self.profile_rpc(query).await,
                Ok(query) = rpcs.setup.recv_async() => self.setup_rpc(query).await,
                report = reports.recv() => match report {
                    Some(report) => self.reported(report).await,
                    // The input thread ended though nothing stopped it:
                    // nothing it was asked will be reported, so a stop or
                    // an update waiting on it would hold its caller for as
                    // long as the daemon lives. The daemon ends instead,
                    // as when it is stopped: every rpc held or queued is
                    // answered that the daemon is stopping.
                    None => {
                        error!("the input thread ended by itself; no setup can run");
                        break;
                    }
                },
                Some(joined) = self.work.join_next() => match joined {
                    Ok(done) => self.done(done).await,
                    // Each piece catches its own panics and comes back
                    // all the same; one that didn't is lost.
                    Err(error) => error!(%error, "work done off the reactor was lost"),
                },
                Some(seen) = seen.recv() => self.saw(seen).await,
                Some(said) = streams.recv() => {
                    // A pad a stream has just asked about or handed over is one a
                    // setup may be waiting to open, by the name the book has it by.
                    if let Some(pad) = self.streams.said(said, &self.book.handed()) {
                        let pad = self.book.known_as(&pad);
                        self.pad_arrived(&pad, true).await;
                    }
                    // One the book doesn't know is looked at, by what was handed.
                    self.look_at_strangers();
                    // A pad closed to this user is open to it once handed.
                    self.look_at_closed(false).await;
                    // A stream begun or gone moves where its setups' audio is.
                    self.want_audio();
                }
                // A finished buzz has nothing to say, unless it panicked.
                Some(joined) = self.buzzes.join_next() => {
                    if let Err(error) = joined {
                        error!(%error, "a buzz was lost");
                    }
                }
            }
            // Whatever just happened, each stream is told what it
            // hasn't been of its pads and of the virtual pads made for it.
            self.tell_streams();
        }
        let Rpcs {
            daemon,
            pad,
            profile,
            setup,
        } = &rpcs;
        self.wind_down(&[daemon, pad, profile, setup]).await;
        // Before the reactor is done, so that nothing of the mirrors
        // outlives it: whoever stops the daemon closes the session and
        // stops the input thread next.
        self.mirrors.end().await;
    }

    /// Ends the reactor's work, waiting on nothing: every rpc it holds,
    /// and every one queued on `queued`, is answered that the daemon is
    /// stopping, and the work still out is given up. A setup's start or
    /// update caught by a restart says so, and isn't dropped unanswered.
    pub(crate) async fn wind_down(&mut self, queued: &[&Rpc]) {
        // Nothing waits on the hiding service from here: every request
        // under way is hung up, which ends it at once, and the service
        // shows again what each connection hid as it closes.
        self.hiding.close();
        self.answer_as_stopping().await;
        let refusal = WireError::daemon_shutting_down();
        for rpcs in queued {
            while let Ok(Some(query)) = rpcs.try_recv() {
                serve::refuse(query, &refusal).await;
            }
        }
        // Pads still buzzing stop as their tasks are dropped.
        self.buzzes.shutdown().await;
        // What is being made or dropped is left to finish by itself, off
        // the runtime's workers, and what it made is dropped there; the
        // setups themselves go with the input thread.
        self.work.detach_all();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A free pad whose raw node can't be had, asked by its lights and its
    /// speaker alone, is refused; played a tone into its sound card
    /// already, it is told by that, with no raw node held for it.
    #[test]
    fn a_pad_played_a_tone_already_is_not_refused_for_its_raw_node() {
        let asked = |toned| ToBuzz {
            node: PathBuf::from("/dev/input/no-event"),
            syspath: PathBuf::from("/sys/devices/no-pad"),
            buzz: false,
            light: true,
            sound: false,
            toned,
            turn: Arc::default(),
            handed: crate::book::Handed::default(),
        };
        let refused = tell(&asked(false)).map(|_| ()).unwrap_err();
        assert_eq!(refused.code, ErrorCode::NothingToIdentifyBy);
        let told = tell(&asked(true)).unwrap();
        assert!(told.raw.is_none());
    }
}
