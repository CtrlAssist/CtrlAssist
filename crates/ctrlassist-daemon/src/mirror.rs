//! Each watched pad's state, published for a client to draw.
//!
//! A running setup's pads and virtual pads each have a key a client may
//! subscribe. While one does, the input thread leaves that pad's state
//! in its [view](ctrlassist_device::View) and this publishes the latest
//! of it once a [frame](FRAME); while none does, the input thread reads
//! one flag for the pad and nothing is published or woken here. Whether
//! one does is the publisher's matching status, which zenoh keeps: no
//! client asks for a mirror or says it is done with one.
//!
//! The publisher drops a sample a client isn't taking and never waits
//! on one, so a client that stops reading holds up neither this task
//! nor another client, and nothing is cached: a state a moment old is
//! worth nothing to a client that comes later.

use std::collections::BTreeMap;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Weak};
use std::time::Duration;

use ctrlassist_core::{SinkId, SourceId};
use ctrlassist_device::{Command, InputThread, SetupId, View, Views};
use ctrlassist_protocol::payload;
use tokio::sync::Notify;
use tokio::sync::mpsc::{UnboundedReceiver, UnboundedSender, unbounded_channel};
use tokio::task::JoinHandle;
use tokio::time::MissedTickBehavior;
use tracing::{debug, warn};
use zenoh::Session;
use zenoh::bytes::Encoding;
use zenoh::pubsub::Publisher;
use zenoh::qos::CongestionControl;

/// How often a watched pad's state is published: once for each frame of
/// a display that draws 60 a second, which is what a mirror is for. It
/// is a rate of drawing and not a wait on anything, and it runs only
/// while a client subscribes a mirror.
const FRAME: Duration = Duration::from_micros(16_667);

/// Which of a setup's views a mirror is of.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum Of {
    /// A pad, by source number.
    Source(usize),
    /// A virtual pad, by sink number.
    Sink(usize),
}

/// A setup's mirrors, as the reactor last said them.
#[derive(Debug)]
pub(crate) struct Mirrored {
    /// The setup's name to the input thread.
    pub(crate) id: SetupId,
    pub(crate) views: Arc<Views>,
    /// Each mirror's key, and what it is of.
    pub(crate) keys: Vec<(String, Of)>,
}

/// One key's publisher and what it publishes.
struct Mirror {
    setup: String,
    id: SetupId,
    views: Arc<Views>,
    of: Of,
    publisher: Publisher<'static>,
    /// Whether anything subscribes the key, as its listener last heard.
    asked: Arc<AtomicBool>,
}

impl Mirror {
    fn view(&self) -> Option<&View> {
        match self.of {
            Of::Source(index) => self.views.source(SourceId(index)),
            Of::Sink(index) => self.views.sink(SinkId(index)),
        }
    }

    fn asked(&self) -> bool {
        self.asked.load(Ordering::Acquire)
    }
}

/// The mirrors of every running setup, published by a task of their
/// own. The task ends once this is [ended](Self::end) or dropped.
#[derive(Debug)]
pub(crate) struct Mirrors {
    changes: Option<UnboundedSender<(String, Option<Mirrored>)>>,
    task: Option<JoinHandle<()>>,
    published: Arc<AtomicU64>,
}

impl Mirrors {
    /// Starts the task that publishes them, on `session`, with `input`
    /// to ask for a look at a pad just watched. The task has no hold on
    /// the input thread: whoever stops the daemon drops it last, on a
    /// thread that may wait for it to end.
    pub(crate) fn new(session: Session, input: &Arc<InputThread>) -> Self {
        let (changes, changed) = unbounded_channel();
        let published = Arc::new(AtomicU64::new(0));
        let run = run(
            session,
            Arc::downgrade(input),
            changed,
            Arc::clone(&published),
        );
        Self {
            changes: Some(changes),
            task: Some(tokio::spawn(run)),
            published,
        }
    }

    /// Ends the task, and waits until it has: its publishers are
    /// withdrawn and every view is unwatched by then.
    pub(crate) async fn end(&mut self) {
        drop(self.changes.take());
        if let Some(task) = self.task.take()
            && let Err(error) = task.await
        {
            warn!(%error, "the mirrors' task panicked");
        }
    }

    /// Says what the setup `name` has to mirror now, or with `None`
    /// that it has nothing: it isn't running, or has gone.
    pub(crate) fn set(&self, name: &str, mirrored: Option<Mirrored>) {
        // Refused only by a task that has ended, as the daemon stops.
        if let Some(changes) = &self.changes {
            let _ = changes.send((name.to_string(), mirrored));
        }
    }

    /// How many states have been published, over every key.
    #[cfg_attr(not(test), expect(dead_code, reason = "what its tests count"))]
    pub(crate) fn published(&self) -> u64 {
        self.published.load(Ordering::Relaxed)
    }
}

async fn run(
    session: Session,
    input: Weak<InputThread>,
    mut changed: UnboundedReceiver<(String, Option<Mirrored>)>,
    published: Arc<AtomicU64>,
) {
    let mut mirrors: BTreeMap<String, Mirror> = BTreeMap::new();
    let heard = Arc::new(Notify::new());
    let mut frames = tokio::time::interval(FRAME);
    frames.set_missed_tick_behavior(MissedTickBehavior::Skip);
    loop {
        let any = mirrors.values().any(Mirror::asked);
        tokio::select! {
            change = changed.recv() => {
                let Some((name, mirrored)) = change else {
                    break;
                };
                take(&session, &mut mirrors, &heard, name, mirrored).await;
            }
            () = heard.notified() => {}
            _ = frames.tick(), if any => {
                publish(&mirrors, &published).await;
                continue;
            }
        }
        watch(&mirrors, &input);
    }
    unwatch(mirrors.values());
}

/// Has the input thread leave the states of the mirrors asked for, and
/// of no other, and look at once at each setup that has one: its pad
/// may be doing nothing.
fn watch(mirrors: &BTreeMap<String, Mirror>, input: &Weak<InputThread>) {
    let mut look: Vec<SetupId> = Vec::new();
    for mirror in mirrors.values() {
        let asked = mirror.asked();
        if let Some(view) = mirror.view() {
            view.watch(asked);
        }
        if asked && !look.contains(&mirror.id) {
            look.push(mirror.id);
        }
    }
    // Gone only as the daemon stops.
    let Some(input) = input.upgrade() else {
        return;
    };
    for id in look {
        // Refused by a full queue or a thread that has stopped: the
        // pad's next frame leaves its state all the same.
        if let Err(error) = input.send(Command::Look(id)) {
            debug!(%error, "the input thread wasn't asked to look");
        }
    }
}

fn unwatch<'a>(mirrors: impl IntoIterator<Item = &'a Mirror>) {
    for view in mirrors.into_iter().filter_map(Mirror::view) {
        view.watch(false);
    }
}

/// Takes what a setup has to mirror now in place of what it had: a key
/// it keeps keeps its publisher, and whoever subscribes it.
async fn take(
    session: &Session,
    mirrors: &mut BTreeMap<String, Mirror>,
    heard: &Arc<Notify>,
    name: String,
    mirrored: Option<Mirrored>,
) {
    unwatch(mirrors.values().filter(|mirror| mirror.setup == name));
    let wanted = mirrored.as_ref().map_or(&[][..], |mirrored| &mirrored.keys);
    mirrors.retain(|key, mirror| {
        mirror.setup != name || wanted.iter().any(|(wanted, _)| wanted == key)
    });
    let Some(Mirrored { id, views, keys }) = mirrored else {
        return;
    };
    for (key, of) in keys {
        if let Some(mirror) = mirrors.get_mut(&key) {
            mirror.id = id;
            mirror.views = Arc::clone(&views);
            mirror.of = of;
            continue;
        }
        match declare(session, &key, heard).await {
            Ok((publisher, asked)) => {
                let mirror = Mirror {
                    setup: name.clone(),
                    id,
                    views: Arc::clone(&views),
                    of,
                    publisher,
                    asked,
                };
                mirrors.insert(key, mirror);
            }
            Err(error) => warn!(key, %error, "a pad's mirror couldn't be declared"),
        }
    }
}

async fn declare(
    session: &Session,
    key: &str,
    heard: &Arc<Notify>,
) -> zenoh::Result<(Publisher<'static>, Arc<AtomicBool>)> {
    let publisher = session
        .declare_publisher(key.to_string())
        .encoding(Encoding::APPLICATION_JSON)
        .congestion_control(CongestionControl::Drop)
        .await?;
    let asked = Arc::new(AtomicBool::new(false));
    let (hears, wakes) = (Arc::clone(&asked), Arc::clone(heard));
    publisher
        .matching_listener()
        .callback(move |status| {
            hears.store(status.matching(), Ordering::Release);
            wakes.notify_one();
        })
        .background()
        .await?;
    // A subscriber from before the listener was heard by nobody.
    asked.fetch_or(
        publisher.matching_status().await?.matching(),
        Ordering::AcqRel,
    );
    Ok((publisher, asked))
}

/// Publishes what each mirror asked for holds now.
async fn publish(mirrors: &BTreeMap<String, Mirror>, published: &AtomicU64) {
    for (key, mirror) in mirrors.iter().filter(|(_, mirror)| mirror.asked()) {
        let Some((_, seen)) = mirror.view().and_then(View::seen) else {
            continue;
        };
        let body = payload::PadSnapshot::from_state(
            &seen.state,
            seen.motion,
            seen.touchpad,
            seen.second_touchpad,
        );
        let sent = match serde_json::to_vec(&body) {
            Ok(bytes) => mirror.publisher.put(bytes).await,
            Err(error) => Err(error.into()),
        };
        match sent {
            Ok(()) => {
                published.fetch_add(1, Ordering::Relaxed);
            }
            Err(error) => debug!(key, %error, "a pad's state wasn't published"),
        }
    }
}

#[cfg(test)]
mod tests {
    use std::sync::mpsc;
    use std::time::Duration;

    use ctrlassist_core::{PadState, gamepad};
    use ctrlassist_device::Seen;
    use ctrlassist_protocol::{bootstrap, keys};
    use tempfile::TempDir;
    use tokio::sync::mpsc::{UnboundedReceiver, unbounded_channel};
    use zenoh::pubsub::Subscriber;

    use super::*;

    /// How long a test waits for what it waits on before it fails.
    const PATIENCE: Duration = Duration::from_secs(20);

    struct Rig {
        _dir: TempDir,
        // Held so the input thread runs, and its reports have somewhere
        // to go.
        _input: (Arc<InputThread>, mpsc::Receiver<ctrlassist_device::Report>),
        socket: std::path::PathBuf,
        mirrors: Mirrors,
        views: Arc<Views>,
        pad: String,
        made: String,
    }

    /// A daemon's session with one setup to mirror, of one pad and one
    /// virtual pad, each holding a state: nothing runs it, so a state is
    /// whatever the test puts.
    async fn rig() -> Rig {
        let dir = tempfile::Builder::new()
            .prefix("ca")
            .tempdir_in("/tmp")
            .unwrap();
        let socket = dir.path().join("zenoh.sock");
        let session = zenoh::open(bootstrap::router_config(&socket).unwrap())
            .await
            .unwrap();
        let (input, reports) = InputThread::spawn().unwrap();
        let input = Arc::new(input);
        let mirrors = Mirrors::new(session, &input);
        let views = Arc::new(Views::new(1));
        let held = Seen {
            state: PadState::NEUTRAL.with(gamepad::SOUTH, 1.0),
            motion: false,
            touchpad: false,
            second_touchpad: false,
        };
        views.source(SourceId(0)).unwrap().put(&held);
        views.sink(SinkId(0)).unwrap().put(&held);
        let pad = keys::mirror(&keys::pad_id("address:aa"));
        let made = keys::mirror(&keys::pad_id("virtual:couch/virtual"));
        mirrors.set(
            "couch",
            Some(Mirrored {
                id: SetupId(1),
                views: Arc::clone(&views),
                keys: vec![(pad.clone(), Of::Source(0)), (made.clone(), Of::Sink(0))],
            }),
        );
        Rig {
            _dir: dir,
            _input: (input, reports),
            socket,
            mirrors,
            views,
            pad,
            made,
        }
    }

    async fn client(rig: &Rig) -> Session {
        zenoh::open(bootstrap::client_config(&rig.socket).unwrap())
            .await
            .unwrap()
    }

    /// Subscribes `key`, each sample going into a queue.
    async fn subscribe(
        session: &Session,
        key: &str,
    ) -> (Subscriber<()>, UnboundedReceiver<payload::PadSnapshot>) {
        let (got, gets) = unbounded_channel();
        let subscriber = session
            .declare_subscriber(key.to_string())
            .callback(move |sample| {
                let snapshot = serde_json::from_slice(&sample.payload().to_bytes()).unwrap();
                let _ = got.send(snapshot);
            })
            .await
            .unwrap();
        (subscriber, gets)
    }

    async fn take(gets: &mut UnboundedReceiver<payload::PadSnapshot>, count: usize) {
        for _ in 0..count {
            tokio::time::timeout(PATIENCE, gets.recv())
                .await
                .expect("a state is published while its key is subscribed")
                .unwrap();
        }
    }

    async fn until(what: &str, holds: impl Fn() -> bool) {
        let waited = tokio::time::timeout(PATIENCE, async {
            while !holds() {
                tokio::task::yield_now().await;
            }
        });
        waited.await.unwrap_or_else(|_| panic!("{what}"));
    }

    /// Watches the virtual pad for `frames` of its states and stops, and
    /// says how many states were published over every key meanwhile
    /// beyond those it was given: some few may be on their way as it
    /// stops, and any more are another key's.
    async fn others_published_over(rig: &Rig, session: &Session, frames: usize) -> u64 {
        let sink = rig.views.sink(SinkId(0)).unwrap();
        let before = rig.mirrors.published();
        let (subscriber, mut gets) = subscribe(session, &rig.made).await;
        take(&mut gets, frames).await;
        subscriber.undeclare().await.unwrap();
        until("a view nobody subscribes is unwatched", || !sink.watched()).await;
        let published = rig.mirrors.published() - before;
        let mut given = frames as u64;
        while gets.try_recv().is_ok() {
            given += 1;
        }
        published - given
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn a_pad_is_published_only_while_something_subscribes_it() {
        let rig = rig().await;
        let session = client(&rig).await;
        let pad = rig.views.source(SourceId(0)).unwrap();

        // Frames pass with the virtual pad watched and the pad not: the
        // pad's view is never watched, and nothing of it is published.
        assert!(others_published_over(&rig, &session, 30).await <= 3);
        assert!(!pad.watched());

        // Subscribed, it is published as it is held.
        let (subscriber, mut gets) = subscribe(&session, &rig.pad).await;
        let got = tokio::time::timeout(PATIENCE, gets.recv()).await.unwrap();
        assert_eq!(
            got.unwrap().buttons,
            [payload::SnapshotButton::South],
            "what the view holds"
        );
        assert!(pad.watched());

        // Its last subscriber gone, it is unwatched, and as frames pass
        // for the virtual pad again nothing more of it is published.
        subscriber.undeclare().await.unwrap();
        until("a pad nobody subscribes is unwatched", || !pad.watched()).await;
        assert!(others_published_over(&rig, &session, 30).await <= 3);
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn a_pad_stays_published_until_its_last_subscriber_leaves() {
        let rig = rig().await;
        let (first, second) = (client(&rig).await, client(&rig).await);
        let pad = rig.views.source(SourceId(0)).unwrap();
        let (one, mut gets_one) = subscribe(&first, &rig.pad).await;
        let (two, mut gets_two) = subscribe(&second, &rig.pad).await;
        take(&mut gets_one, 1).await;
        take(&mut gets_two, 1).await;

        // One leaves, by its session closing: the other is still given
        // each frame.
        drop(one);
        first.close().await.unwrap();
        take(&mut gets_two, 30).await;
        assert!(pad.watched());

        two.undeclare().await.unwrap();
        until("a pad nobody subscribes is unwatched", || !pad.watched()).await;
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn a_subscriber_that_stops_reading_holds_up_no_other() {
        let rig = rig().await;
        let (stalled, reading) = (client(&rig).await, client(&rig).await);
        // One client takes a first state and then nothing: its
        // subscriber doesn't return until the test lets it.
        let (stuck, sticks) = mpsc::channel::<()>();
        let (release, held) = mpsc::channel::<()>();
        let held = std::sync::Mutex::new(held);
        let _stopped = stalled
            .declare_subscriber(rig.pad.clone())
            .callback(move |_| {
                let _ = stuck.send(());
                let _ = held.lock().unwrap().recv();
            })
            .await
            .unwrap();
        let (_subscriber, mut gets) = subscribe(&reading, &rig.pad).await;
        tokio::task::spawn_blocking(move || sticks.recv_timeout(PATIENCE))
            .await
            .unwrap()
            .expect("the first client is given a state");

        // The other is given two seconds' frames all the same.
        take(&mut gets, 120).await;
        drop(release);
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn a_setup_that_has_gone_is_mirrored_no_longer() {
        let rig = rig().await;
        let session = client(&rig).await;
        let pad = rig.views.source(SourceId(0)).unwrap();
        let (_subscriber, mut gets) = subscribe(&session, &rig.pad).await;
        take(&mut gets, 1).await;
        assert!(pad.watched());

        rig.mirrors.set("couch", None);
        until("a setup that has gone has no view watched", || {
            !pad.watched()
        })
        .await;
    }
}
