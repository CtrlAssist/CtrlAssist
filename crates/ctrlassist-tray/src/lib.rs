//! CtrlAssist's system tray. The menu is rendered from the SDK client's
//! mirror of the daemon, every click is an rpc, and what changes in the
//! mirror that a person should know of becomes a notification.

mod badge;
mod desktop;
mod i18n;
mod lanes;
pub mod menu;
pub mod notify;
pub mod service;
mod settings;
pub mod state;
pub mod tip;
pub mod tray;

use std::ops::ControlFlow;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use ctrlassist::{DaemonClient, StateEvent, StateWatcher, StateWatcherConfig};
use tokio::sync::{Notify, mpsc};
use tracing::{debug, info, warn};

pub use desktop::{TrayOptions, run};

use i18n::gettext;
use lanes::Settled;
use notify::Notifier;
use state::{Toast, View};
use tray::{Action, PadTray};

/// How long `Identify` in the menu buzzes a pad.
const BUZZ: Duration = Duration::from_millis(600);

/// Where the tray's state lives: in the desktop's tray, or for tests in
/// none.
#[derive(Clone)]
pub(crate) enum Handle {
    Desktop(ksni::Handle<PadTray>),
    #[cfg(test)]
    Headless(Arc<tokio::sync::Mutex<PadTray>>),
}

impl Handle {
    async fn update<R>(&self, update: impl FnOnce(&mut PadTray) -> R) -> Option<R> {
        match self {
            Self::Desktop(handle) => handle.update(update).await,
            #[cfg(test)]
            Self::Headless(tray) => Some(update(&mut *tray.lock().await)),
        }
    }
}

/// What the client mirrors right now, in the daemon's `lifetime` as the
/// loop that follows it counts them.
fn snapshot(daemon: &DaemonClient, lifetime: u64) -> View {
    let mut view = View {
        alive: daemon.is_available(),
        hydrated: daemon.is_hydrated(),
        lifetime,
        mismatch: daemon
            .service_info()
            .map(|info| info.version)
            .filter(|theirs| {
                !ctrlassist_protocol::is_compatible(ctrlassist_protocol::VERSION, theirs)
            }),
        daemon: daemon.daemon_state().ok().flatten(),
        pads: daemon.list_pads().unwrap_or_default(),
        profiles: daemon.list_profiles().unwrap_or_default(),
        setups: daemon.list_setups().unwrap_or_default(),
        identities: daemon.list_identities().unwrap_or_default(),
        // Asked for by the loop that follows the daemon, not mirrored.
        fields: Vec::new(),
    };
    // Each of these is a read of its own, and the client empties its
    // mirror of a daemon that goes between two of them. It drops both
    // flags as it does, so read again they tell a view read across that
    // from one of a daemon that is there with nothing: it is a view of
    // a daemon that is away.
    view.alive &= daemon.is_available();
    view.hydrated &= daemon.is_hydrated();
    view
}

/// Keeps the tray showing what the client mirrors, rebuilt on each of
/// the client's events, and says what changed that is worth saying.
/// `watching` is how the events are watched for: a fallback poll in it is
/// a look like any other, with nothing heard.
///
/// The tray says the daemon is away only once the client knows its
/// presence: a client that has just started reads no daemon before it
/// has looked.
pub(crate) async fn follow(
    daemon: DaemonClient,
    handle: Handle,
    notifier: Notifier,
    watching: StateWatcherConfig,
) {
    let mut watcher = StateWatcher::new(&daemon, None, watching);
    // Whether the daemon was there at the last look, from the look that
    // first found it there. Until then nothing is known of it, however
    // many looks found it absent, so the first coming of a daemon the
    // tray started without is no news, and its going after that is.
    let mut was_alive: Option<bool> = None;
    // The daemon's lifetimes, counted by its coming: one that goes and
    // comes back between two looks is another all the same. A watcher
    // that falls more than its queue behind loses the events, and with
    // them a restart in that gap.
    let mut lifetime = 0;
    // A preset's fields, asked once of each daemon that comes.
    let mut fields = Vec::new();
    let mut answered = std::pin::pin!(daemon.wait_presence_known());
    loop {
        // Before the view is read: known first, the view then agrees.
        let known = daemon.is_presence_known();
        if !daemon.is_available() {
            fields.clear();
        } else if fields.is_empty() {
            match daemon.fetch_preset_form().await {
                Ok(served) => fields = served,
                Err(error) => warn!(%error, "the daemon didn't say what a preset's fields are"),
            }
        }
        // Read under the tray's lock, as the answers to its picks read
        // it too: the views it takes are in the order they were read.
        let (news, alive) = handle
            .update(|tray| {
                let mut view = snapshot(&daemon, lifetime);
                view.fields.clone_from(&fields);
                let alive = view.alive;
                let mut news = view.news_for(&tray.view, &mut tray.asked);
                news.extend(state::daemon_news(
                    was_alive,
                    alive,
                    !tray.view.setups.is_empty(),
                ));
                tray.see(view);
                if known {
                    tray.hear();
                }
                (news, alive)
            })
            .await
            .unwrap_or_default();
        for toast in news {
            notifier.notify(toast);
        }
        if alive || was_alive.is_some() {
            was_alive = Some(alive);
        }
        tokio::select! {
            event = watcher.next() => match event {
                None => return,
                Some(StateEvent::DaemonAppeared) => lifetime += 1,
                Some(_) => {}
            },
            // The answer that no daemon is there comes with no event to
            // look again on.
            () = &mut answered, if !known => {}
        }
    }
}

/// Brings the tray's view up to what the client mirrors now, and says
/// what changed: as the loop that follows the daemon does, for a daemon
/// that is there and whose state has arrived. That loop says the rest.
fn catch_up(tray: &mut PadTray, daemon: &DaemonClient) -> Vec<Toast> {
    let mut view = snapshot(daemon, tray.view.lifetime);
    if !(view.alive && view.hydrated) {
        return Vec::new();
    }
    view.fields.clone_from(&tray.view.fields);
    let news = view.news_for(&tray.view, &mut tray.asked);
    tray.see(view);
    news
}

/// What an action from the menu failed at, to be said.
#[derive(Debug)]
struct Failure {
    /// What to say.
    toast: Toast,
    /// Whether it was something asked of a setup: a start, a hand-over,
    /// or taking up a change that was kept. A stop sent past the action
    /// is then what it came to, and nothing is said.
    of_the_setup: bool,
}

impl Failure {
    /// What is said of it, `stopped` being whether a stop was sent past
    /// the action while it was under way.
    fn said(self, stopped: bool) -> Option<Toast> {
        (!(stopped && self.of_the_setup)).then_some(self.toast)
    }
}

/// What to say when something asked from the menu didn't happen.
fn refused(what: String, error: &ctrlassist::Error, of_the_setup: bool) -> Failure {
    warn!(%error, what, "an action from the menu failed");
    Failure {
        toast: Toast {
            category: notify::Category::Refused,
            summary: what,
            body: error.to_string(),
            icon: "dialog-error",
        },
        of_the_setup,
    }
}

/// Does what the menu's clicks ask, as rpcs: each profile's and each
/// pad's in turn, and beside the others', but for a stop, which is
/// asked at once. One that fails is said as a notification: a menu has
/// nowhere else to say it.
pub(crate) async fn act(
    daemon: DaemonClient,
    clicked: mpsc::UnboundedReceiver<Action>,
    notifier: Notifier,
    quit: Arc<Notify>,
    config: Option<std::path::PathBuf>,
    handle: Handle,
) {
    let opening = Arc::new(AtomicBool::new(false));
    let now = {
        let notifier = notifier.clone();
        move |action: Action| {
            info!(action = action.named(), "an action from the menu");
            match action {
                Action::Quit => {
                    quit.notify_one();
                    return ControlFlow::Break(());
                }
                // A window that is starting takes a while to answer, and
                // the menu's other clicks don't wait for it. One opening
                // at a time: clicks while one is under way are that one's.
                Action::Settings if !opening.swap(true, Ordering::AcqRel) => {
                    let (opening, notifier) = (Arc::clone(&opening), notifier.clone());
                    tokio::spawn(async move {
                        if let Err(failure) = settings::open().await {
                            warn!(error = %failure, "the settings window didn't open");
                            notifier.notify(Toast {
                                category: notify::Category::Refused,
                                summary: settings_summary(),
                                body: failure.said(),
                                icon: "dialog-error",
                            });
                        }
                        opening.store(false, Ordering::Release);
                    });
                }
                _ => {}
            }
            ControlFlow::Continue(())
        }
    };
    let job = {
        let (notifier, handle) = (notifier.clone(), handle.clone());
        move |action: Action| {
            let (daemon, notifier, config, handle) = (
                daemon.clone(),
                notifier.clone(),
                config.clone(),
                handle.clone(),
            );
            async move {
                // Said as it is taken up, so that a click that led
                // nowhere can be told from one that was never made. An
                // aim isn't a click, and comes with every notch of the
                // wheel.
                if !matches!(action, Action::Aim(_)) {
                    info!(action = action.named(), "an action from the menu");
                }
                perform(&daemon, &notifier, config, &handle, action).await
            }
        }
    };
    let settled = move |settled: Settled<Option<Failure>>| match settled {
        Settled::Done { came, stopped } => {
            if let Some(toast) = came.and_then(|failure| failure.said(stopped)) {
                notifier.notify(toast);
            }
        }
        Settled::Ended(action) => {
            info!(
                action = action.named(),
                "an action from the menu ended with the stop asked after it"
            );
            // A start that is never asked is never seen: it is marked
            // as asked no longer.
            if let Action::Start(name) = action {
                let handle = handle.clone();
                tokio::spawn(async move {
                    handle
                        .update(|tray| state::unmark(&mut tray.asked, &name, state::Mark::Start))
                        .await;
                });
            }
        }
    };
    lanes::dispatch(clicked, now, job, settled).await;
}

/// What is said of a settings window that didn't open, as a notification's
/// summary.
fn settings_summary() -> String {
    gettext("Couldn't open CtrlAssist's settings")
}

/// What is said of `action` when it didn't happen, as a notification's
/// summary; nothing for one that asks nothing of the daemon.
fn couldnt(action: &Action) -> Option<String> {
    Some(match action {
        Action::Start(name) => gettext("Couldn't start {0}").replace("{0}", name),
        Action::Stop(name) => gettext("Couldn't stop {0}").replace("{0}", name),
        Action::Select { setup, choice, .. } => gettext("Couldn't hand {0} over to {1}")
            .replace("{0}", setup)
            .replace("{1}", choice),
        Action::Identify(_) => gettext("Couldn't identify the pad"),
        Action::Forget(_) => gettext("Couldn't forget the pad"),
        Action::Put { name, .. } => gettext("Couldn't change {0}").replace("{0}", name),
        Action::Aim(_) | Action::Settings | Action::Quit => return None,
    })
}

/// Does one action from a lane, and says what came of it that is news.
/// What it failed at, for one whose failure is said.
async fn perform(
    daemon: &DaemonClient,
    notifier: &Notifier,
    config: Option<std::path::PathBuf>,
    handle: &Handle,
    action: Action,
) -> Option<Failure> {
    let what = couldnt(&action);
    let (outcome, of_the_setup) = match action {
        // Kept, and nothing said of it.
        Action::Aim(name) => {
            if let Some(config) = &config {
                notify::save_target(config, name).await;
            }
            return None;
        }
        Action::Start(name) => {
            let outcome = daemon.start_setup(&name).await;
            answered_mark(handle, daemon, notifier, &name, state::Mark::Start).await;
            (outcome, true)
        }
        Action::Stop(name) => {
            let outcome = daemon.stop_setup(&name).await;
            answered_mark(handle, daemon, notifier, &name, state::Mark::Stop).await;
            (outcome, true)
        }
        Action::Select {
            setup,
            node,
            choice,
        } => (
            daemon.select_choice(&setup, &node, Some(&choice)).await,
            true,
        ),
        Action::Identify(pad) => (daemon.identify_pad(&pad, BUZZ).await, false),
        Action::Forget(pad) => (daemon.forget_pad(&pad).await, false),
        Action::Put {
            name,
            toml,
            identify,
        } => {
            // The daemon the change is asked of: one that comes after
            // has nothing of it to answer.
            let asked_in = handle.update(|tray| tray.view.lifetime).await;
            let outcome = put_and_apply(daemon, &name, &toml).await;
            let restarted = match outcome {
                Ok(Applied::Restarted(start)) => Some(start),
                _ => None,
            };
            let refused = matches!(outcome, Err(Unapplied::Refused(_)));
            // The answer is taken with the view caught up with the
            // daemon as it gave it: a restart is said once, and what
            // was seen meanwhile that wasn't the restart is said too.
            let (news, running) = handle
                .update(|tray| {
                    tray.put_answered(&name);
                    // The tray showed the pick as made. Refused, it
                    // shows what is kept again.
                    if refused {
                        tray.unpick(&name, daemon.profile(&name).ok().flatten());
                    }
                    let mut news = catch_up(tray, daemon);
                    if asked_in == Some(tray.view.lifetime) {
                        news.extend(state::answered(
                            &mut tray.asked,
                            &tray.view,
                            &name,
                            restarted,
                        ));
                    }
                    (news, tray.view.setup(&name).is_some())
                })
                .await
                .unwrap_or_default();
            for toast in news {
                notifier.notify(toast);
            }
            match outcome {
                Ok(_) => {
                    // The pad picked shows itself, so the pick can be
                    // checked against the pad in hand. A pad that won't
                    // is no failure of the pick.
                    if let Some(pad) = identify
                        && let Err(error) = daemon.identify_pad(&pad, BUZZ).await
                    {
                        debug!(%error, pad, "the pad picked wasn't identified");
                    }
                    return None;
                }
                Err(Unapplied::Refused(error)) => (Err(error), false),
                Err(Unapplied::Untaken(error)) => {
                    warn!(%error, setup = name, "a change was kept but not taken");
                    return Some(Failure {
                        toast: state::untaken(&name, &error, running),
                        of_the_setup: true,
                    });
                }
            }
        }
        // Taken up at once, never on a lane.
        Action::Settings | Action::Quit => return None,
    };
    let error = outcome.err()?;
    Some(refused(what?, &error, of_the_setup))
}

/// What came of a pick that was kept.
#[derive(Debug)]
enum Applied {
    /// Kept: a setup that runs it took it as it ran, or none runs it.
    Kept,
    /// Kept, and the setup that runs it restarted with it, as the start
    /// numbered so (0 from a daemon too old to say).
    Restarted(u32),
}

/// Why a pick didn't come to all it asked.
#[derive(Debug)]
enum Unapplied {
    /// It wasn't kept: nothing changed.
    Refused(ctrlassist::Error),
    /// It was kept, but the setup that runs it didn't take it.
    Untaken(ctrlassist::Error),
}

/// Keeps `toml` as the profile `name`, and has a setup that runs it
/// take the change: as it runs where it can, and by a restart where it
/// can't. One that doesn't run is only kept.
async fn put_and_apply(
    daemon: &DaemonClient,
    name: &str,
    toml: &str,
) -> Result<Applied, Unapplied> {
    daemon
        .put_profile(name, toml)
        .await
        .map_err(Unapplied::Refused)?;
    let taken = async {
        if daemon.setup(name)?.is_some() {
            return daemon.update_setup(name, true).await.map(Some);
        }
        Ok(None)
    };
    match taken.await {
        Ok(Some(updated)) if updated.disruptive => Ok(Applied::Restarted(updated.start)),
        Ok(_) => Ok(Applied::Kept),
        Err(error) => Err(Unapplied::Untaken(error)),
    }
}

/// Takes the answer to a start or a stop of `name` asked from here,
/// whatever it was: the view caught up with the daemon as it answered,
/// and what that says, said; the start or the stop no longer marked as
/// asked, as what was to be seen of it has been or never will be.
async fn answered_mark(
    handle: &Handle,
    daemon: &DaemonClient,
    notifier: &Notifier,
    name: &str,
    mark: state::Mark,
) {
    let news = handle
        .update(|tray| {
            let news = catch_up(tray, daemon);
            state::unmark(&mut tray.asked, name, mark);
            news
        })
        .await
        .unwrap_or_default();
    for toast in news {
        notifier.notify(toast);
    }
}

#[cfg(test)]
mod tests {
    //! The tray's loop against a live daemon and fake pads, with no
    //! desktop: the tray's state is held here, and its notifications are
    //! caught instead of shown.

    use std::path::Path;

    use ctrlassist_daemon::{Daemon, Paths};
    use ctrlassist_test::{FakePad, RumblePad, can_make_pads};
    use tokio::sync::Mutex;

    use super::*;
    use crate::menu::{Command, outline};

    struct Rig {
        _dir: tempfile::TempDir,
        daemon: Option<Daemon>,
        paths: Paths,
        /// The client the tray follows the daemon through.
        client: DaemonClient,
        tray: Arc<Mutex<PadTray>>,
        toasts: mpsc::UnboundedReceiver<Toast>,
    }

    /// A start the tray's own stop ended isn't said to have failed, nor
    /// a kept change the stopped setup didn't take up; a change that
    /// wasn't kept is, whatever was stopped, and anything is when no
    /// stop was sent past it.
    #[test]
    fn what_a_stop_sent_past_an_action_ended_is_not_said_as_a_failure() {
        let error = ctrlassist::Error::Rpc {
            code: ctrlassist::ErrorCode::SetupFailed,
            message: "it was stopped as it started".to_string(),
        };
        let start = || refused("Couldn't start couch".to_string(), &error, true);
        let change = || refused("Couldn't change couch".to_string(), &error, false);
        assert!(start().said(true).is_none());
        assert_eq!(start().said(false).unwrap().summary, "Couldn't start couch");
        assert_eq!(
            change().said(true).unwrap().summary,
            "Couldn't change couch"
        );
    }

    async fn start_daemon(paths: &Paths) -> Daemon {
        let (input, reports) = Daemon::input_thread().unwrap();
        Daemon::start(paths, input, reports).await.unwrap()
    }

    async fn rig() -> Rig {
        rig_remembering(0).await
    }

    /// A rig whose daemon starts out remembering this many pads.
    async fn rig_remembering(pads: usize) -> Rig {
        let (dir, paths) = place(pads);
        let daemon = start_daemon(&paths).await;
        tray_at(dir, paths, Some(daemon), StateWatcherConfig::default()).await
    }

    /// Where a daemon keeps its files and listens, in a directory of its
    /// own, with this many pads remembered there.
    fn place(pads: usize) -> (tempfile::TempDir, Paths) {
        let dir = tempfile::Builder::new()
            .prefix("ca")
            .tempdir_in("/tmp")
            .unwrap();
        let at = |name: &str| dir.path().join(name);
        if pads > 0 {
            use std::fmt::Write as _;
            let mut known = "schema = 1\n".to_string();
            for pad in 0..pads {
                let _ = write!(
                    known,
                    "\n[[pad]]\nid = \"port:1209:5eed:somewhere/{pad}\"\nname = \"Remembered Pad {pad}\"\nmodel = \"1209:5eed\"\n"
                );
            }
            std::fs::create_dir_all(at("state")).unwrap();
            std::fs::write(at("state").join("pads.toml"), known).unwrap();
        }
        let paths = Paths {
            socket: at("zenoh.sock"),
            state: at("state"),
            config: at("config"),
            hider: at("hider.sock"),
            test_pads: true,
            steam: Vec::new(),
            audio: Err("none in a test".to_string()),
        };
        (dir, paths)
    }

    /// A tray at `paths`, where `daemon` listens or nothing does yet,
    /// watching for the client's events as `watching` says.
    async fn tray_at(
        dir: tempfile::TempDir,
        paths: Paths,
        daemon: Option<Daemon>,
        watching: StateWatcherConfig,
    ) -> Rig {
        let client = DaemonClient::connect(&paths.socket).unwrap();
        let (actions, clicked) = mpsc::unbounded_channel();
        let (notifier, toasts) = Notifier::capturing(notify::NotificationSettings::default());
        let tray = Arc::new(Mutex::new(PadTray::new(actions)));
        let handle = Handle::Headless(Arc::clone(&tray));
        tokio::spawn(follow(
            client.clone(),
            handle.clone(),
            notifier.clone(),
            watching,
        ));
        tokio::spawn(act(
            client.clone(),
            clicked,
            notifier,
            Arc::new(Notify::new()),
            None,
            handle,
        ));
        Rig {
            _dir: dir,
            daemon,
            paths,
            client,
            tray,
            toasts,
        }
    }

    impl Rig {
        /// Waits until the tray's menu, as an outline, has `wanted` in it.
        async fn shows(&self, wanted: &str) -> String {
            let deadline = tokio::time::Instant::now() + Duration::from_secs(20);
            loop {
                let menu = outline(&self.tray.lock().await.entries());
                if menu.contains(wanted) {
                    return menu;
                }
                assert!(
                    tokio::time::Instant::now() < deadline,
                    "the menu never showed {wanted:?}:\n{menu}"
                );
                tokio::time::sleep(Duration::from_millis(20)).await;
            }
        }

        async fn click(&self, command: Command) {
            self.tray.lock().await.activate(command);
        }

        /// The summaries of the notifications up to the one that has
        /// `wanted` in it.
        async fn heard_until(&mut self, wanted: &str) -> Vec<String> {
            let mut heard = Vec::new();
            tokio::time::timeout(Duration::from_secs(20), async {
                loop {
                    let toast = self.toasts.recv().await.expect("the notifier is open");
                    let found = toast.summary.contains(wanted);
                    heard.push(toast.summary);
                    if found {
                        return;
                    }
                }
            })
            .await
            .unwrap_or_else(|_| unreachable!("never told {wanted:?}"));
            heard
        }

        /// The next notification whose summary has `wanted` in it.
        async fn told(&mut self, wanted: &str) -> Toast {
            tokio::time::timeout(Duration::from_secs(20), async {
                loop {
                    let toast = self.toasts.recv().await.expect("the notifier is open");
                    if toast.summary.contains(wanted) {
                        return toast;
                    }
                }
            })
            .await
            .unwrap_or_else(|_| unreachable!("never told {wanted:?}"))
        }
    }

    fn id(name: &str, product: u16) -> String {
        format!("model:1209:{product:04x}:{name}")
    }

    /// A pick in the default profile's menu.
    fn pick(key: &str, value: &str) -> Command {
        Command::set("default", key, value)
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn the_default_profile_runs_two_pads_and_the_menu_follows_what_happens_to_them() {
        const TEST: &str =
            "the_default_profile_runs_two_pads_and_the_menu_follows_what_happens_to_them";
        if !can_make_pads(TEST) {
            return;
        }
        let _primary = FakePad::new("Tray Primary", 0x1209, 0x8701).unwrap();
        let assist = FakePad::new("Tray Assist", 0x1209, 0x8702).unwrap();
        let mut rig = rig().await;
        // The default profile is there from the start, its pads to
        // choose, and nothing to start yet.
        let menu = rig.shows("Primary: not chosen >").await;
        assert!(menu.starts_with("default ✓ (Not set up) >\n"), "{menu}");
        assert!(menu.contains("  - Choose its pads to start\n"), "{menu}");
        assert!(menu.contains("Hiding: grab"), "{menu}");

        // Two pads, picked from its menu one after the other, then
        // started.
        rig.click(pick("primary", &id("Tray Primary", 0x8701)))
            .await;
        rig.click(pick("assist", &id("Tray Assist", 0x8702))).await;
        let menu = rig.shows("default ✓ >\n  Start\n").await;
        assert!(menu.contains("Primary: Tray Primary >"), "{menu}");
        assert!(menu.contains("Assist: Tray Assist >"), "{menu}");
        rig.click(Command::Start("default".into())).await;
        rig.shows("default ✓ (Running) >").await;
        // Without the hiding service the pads are grabbed, which is said
        // once, as the setup starts.
        let grabbed = rig.told("grabbed, not hidden").await;
        assert!(grabbed.summary.starts_with("default:"), "{grabbed:?}");
        rig.told("no rumble on Tray").await;

        // A mode picked while it runs is taken at once, by the virtual
        // pad it has: nothing waits for a click.
        let node = |tray: &PadTray| tray.view.setup("default").unwrap().sinks[0].node.clone();
        let made = |rig: &Rig| {
            let tray = Arc::clone(&rig.tray);
            async move { node(&*tray.lock().await) }
        };
        let before = made(&rig).await;
        assert!(before.is_some());
        rig.click(pick("mode", "toggle")).await;
        rig.shows("Has control >").await;
        assert_eq!(made(&rig).await, before);
        // The pad the other part has can be picked: the two change
        // places in one pick, as the setup runs, and back.
        let menu = rig.shows("Mode: Toggle >").await;
        assert!(
            menu.contains("    (o) Tray Primary\n    ( ) Tray Assist (swap with Assist)\n"),
            "{menu}"
        );
        rig.click(pick("primary", &id("Tray Assist", 0x8702))).await;
        let menu = rig.shows("Primary: Tray Assist >").await;
        assert!(menu.contains("Assist: Tray Primary >"), "{menu}");
        rig.click(pick("assist", &id("Tray Assist", 0x8702))).await;
        let menu = rig.shows("Primary: Tray Primary >").await;
        assert!(menu.contains("Assist: Tray Assist >"), "{menu}");
        assert_eq!(made(&rig).await, before);
        // What the daemon refuses is said, and the menu goes back to
        // what is kept.
        rig.click(pick("identity", "nobody")).await;
        rig.told("Couldn't change default").await;
        rig.shows("Identity: Generic >").await;
        assert_eq!(made(&rig).await, before);
        // Another identity is another virtual pad: picking it restarts
        // the setup at once, with nothing more to click.
        rig.click(pick("identity", "xbox")).await;
        rig.shows("Identity: Xbox >").await;
        eventually_pad(&rig, "Microsoft Xbox Series S|X Controller (in default)").await;
        rig.shows("default ✓ (Running) >").await;
        // Said once, as a restart: not as a stop and a start, and
        // nothing was said of the start and the picks before it either.
        let heard = rig.heard_until("default restarted").await;
        assert!(
            !heard
                .iter()
                .any(|said| said.ends_with(" started") || said.ends_with(" stopped")),
            "{heard:?}"
        );
        rig.click(pick("identity", "generic")).await;
        eventually_pad(&rig, "CtrlAssist Virtual Pad (in default)").await;
        // Stopped, a pick is kept, and Start runs the profile as kept.
        rig.click(Command::Stop("default".into())).await;
        rig.shows("default ✓ >\n  Start\n").await;
        rig.click(pick("identity", "xbox")).await;
        rig.shows("Identity: Xbox >").await;
        rig.click(Command::Start("default".into())).await;
        eventually_pad(&rig, "Microsoft Xbox Series S|X Controller (in default)").await;
        rig.click(pick("identity", "generic")).await;
        eventually_pad(&rig, "CtrlAssist Virtual Pad (in default)").await;

        // The toggle's holder is in the menu, and a click hands over.
        let menu = rig.shows("(o) primary").await;
        assert!(menu.contains("Has control >"), "{menu}");
        rig.click(Command::Select {
            setup: "default".into(),
            node: "mux".into(),
            choice: "assist".into(),
        })
        .await;
        rig.shows("(o) assist").await;

        // The assist leaves: the setup is held, the menu and a
        // notification say so, and it can't be handed to a pad that is gone.
        drop(assist);
        rig.shows("default ✓ (Held) >").await;
        // The pad's own leaving is published apart from its setup's
        // being held, and may be seen a moment after.
        rig.shows("Assist: Tray Assist (disconnected) >").await;
        let held = rig.told("default is held").await;
        assert!(
            held.body.starts_with("Tray Assist disconnected"),
            "{held:?}"
        );
        rig.shows("( ) - assist").await;

        // It returns: running again, and said.
        let _assist = FakePad::new("Tray Assist", 0x1209, 0x8702).unwrap();
        rig.shows("default ✓ (Running) >").await;
        rig.told("default is running again").await;

        // Stopped from the menu; the profile stays, to start again.
        rig.click(Command::Stop("default".into())).await;
        rig.shows("default ✓ >\n  Start\n").await;

        // What can't be done is said, since a menu has nowhere to say it.
        rig.click(Command::Stop("default".into())).await;
        let refused = rig.told("Couldn't stop default").await;
        assert!(refused.body.contains("unknown-setup"), "{refused:?}");
        rig.click(Command::Start("nothing".into())).await;
        rig.told("Couldn't start nothing").await;
        rig.click(Command::Identify(id("Tray Primary", 0x8701)))
            .await;
        let silent = rig.told("Couldn't identify the pad").await;
        assert!(silent.body.contains("pad-without-rumble"), "{silent:?}");
        rig.click(Command::Forget(id("Tray Primary", 0x8701))).await;
        rig.told("Couldn't forget the pad").await;
        rig.click(Command::Select {
            setup: "default".into(),
            node: "mux".into(),
            choice: "assist".into(),
        })
        .await;
        rig.told("Couldn't hand default over to assist").await;
    }

    /// A pad picked for a part of a profile is identified once the pick
    /// is kept: it buzzes, so the pick can be checked against the pad in
    /// hand.
    #[tokio::test(flavor = "multi_thread")]
    async fn a_pad_picked_from_the_menu_is_identified() {
        const TEST: &str = "a_pad_picked_from_the_menu_is_identified";
        if !can_make_pads(TEST) {
            return;
        }
        let picked = RumblePad::new("Tray Picked", 0x1209, 0x8703).unwrap();
        let rig = rig().await;
        rig.shows("Tray Picked").await;
        assert!(picked.motors().is_empty());
        rig.click(pick("primary", &id("Tray Picked", 0x8703))).await;
        rig.shows("Primary: Tray Picked >").await;
        let deadline = tokio::time::Instant::now() + Duration::from_secs(20);
        while !picked.motors().iter().any(|motors| *motors != (0, 0)) {
            assert!(
                tokio::time::Instant::now() < deadline,
                "the pad picked never buzzed"
            );
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
    }

    /// Waits for a virtual pad of this name among the menu's pads.
    async fn eventually_pad(rig: &Rig, wanted: &str) {
        rig.shows(&format!("  {wanted} >\n")).await;
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn the_tray_outlives_the_daemon_and_a_later_tray_reads_what_was_picked() {
        const TEST: &str = "the_tray_outlives_the_daemon_and_a_later_tray_reads_what_was_picked";
        if !can_make_pads(TEST) {
            return;
        }
        let _primary = FakePad::new("Tray Kept Primary", 0x1209, 0x8711).unwrap();
        let _assist = FakePad::new("Tray Kept Assist", 0x1209, 0x8712).unwrap();
        let mut rig = rig().await;
        rig.shows("Primary: not chosen >").await;
        rig.click(pick("primary", &id("Tray Kept Primary", 0x8711)))
            .await;
        rig.click(pick("assist", &id("Tray Kept Assist", 0x8712)))
            .await;
        rig.click(pick("rumble", "primary")).await;
        // A managed profile starts by itself once its pads are there.
        rig.click(pick("managed", "true")).await;
        rig.shows("default ✓ (Running) >").await;

        // The daemon stops: the menu says so, and a notification says
        // what went with it.
        rig.daemon.take().unwrap().stop().await;
        let menu = rig.shows("The CtrlAssist daemon isn't running").await;
        assert!(!menu.contains("default"), "{menu}");
        let stopped = rig.told("daemon stopped").await;
        assert!(
            stopped.body.contains("virtual pads are gone"),
            "{stopped:?}"
        );

        // It comes back, and the profile, which asks to, starts by itself.
        rig.daemon = Some(start_daemon(&rig.paths).await);
        rig.told("daemon is back").await;
        rig.shows("default ✓ (Running) >").await;

        // A tray that starts later shows what was picked: it is the
        // profile, and nothing of it is the tray's to remember.
        let client = DaemonClient::connect(Path::new(&rig.paths.socket)).unwrap();
        let (actions, _clicked) = mpsc::unbounded_channel();
        let (notifier, _toasts) = Notifier::capturing(notify::NotificationSettings::default());
        let later = Arc::new(Mutex::new(PadTray::new(actions)));
        tokio::spawn(follow(
            client,
            Handle::Headless(Arc::clone(&later)),
            notifier,
            StateWatcherConfig::default(),
        ));
        let deadline = tokio::time::Instant::now() + Duration::from_secs(20);
        let menu = loop {
            let menu = outline(&later.lock().await.entries());
            if menu.contains("Primary: Tray Kept Primary >") {
                break menu;
            }
            assert!(
                tokio::time::Instant::now() < deadline,
                "it never read the daemon:\n{menu}"
            );
            tokio::time::sleep(Duration::from_millis(20)).await;
        };
        assert!(menu.contains("Rumble: Primary only >"), "{menu}");
        assert!(menu.contains("Managed: On >"), "{menu}");
    }

    /// A tray that starts before the daemon says nothing of the daemon's
    /// first coming, whatever it looked at while there was none: at the
    /// watcher's poll here, set short. Once it has seen the daemon there,
    /// the daemon's going and its coming back are said.
    #[tokio::test(flavor = "multi_thread")]
    async fn a_daemon_s_first_coming_is_no_news_however_late_and_its_return_is() {
        let (dir, paths) = place(0);
        let mut watching = StateWatcherConfig::default();
        watching.fallback_poll_interval = Duration::from_millis(10);
        let mut rig = tray_at(dir, paths, None, watching).await;
        rig.shows("The CtrlAssist daemon isn't running").await;
        // Another look with no daemon still: a mark left on the view
        // the tray holds is gone once it has taken the next.
        rig.tray.lock().await.view.lifetime = u64::MAX;
        let deadline = tokio::time::Instant::now() + Duration::from_secs(20);
        while rig.tray.lock().await.view.lifetime == u64::MAX {
            assert!(
                tokio::time::Instant::now() < deadline,
                "the tray never looked again"
            );
            tokio::time::sleep(Duration::from_millis(20)).await;
        }

        // The daemon comes, and goes: only its going is said.
        rig.daemon = Some(start_daemon(&rig.paths).await);
        rig.shows("default ✓").await;
        rig.daemon.take().unwrap().stop().await;
        let heard = rig.heard_until("daemon stopped").await;
        assert!(
            !heard.iter().any(|said| said.contains("daemon is back")),
            "{heard:?}"
        );
        rig.daemon = Some(start_daemon(&rig.paths).await);
        rig.told("daemon is back").await;
    }

    /// What the tray says of the daemon where a desktop shows it: its
    /// title and its menu.
    async fn said_of_the_daemon(tray: &Mutex<PadTray>) -> (String, String) {
        let tray = tray.lock().await;
        (ksni::Tray::title(&*tray), outline(&tray.entries()))
    }

    /// A tray started with the daemon already up never says the daemon
    /// isn't running: its client reads no daemon until its connection has a session
    /// and the daemon's keys subscribed, and until the daemon's presence
    /// is known the tray says only that it is reading.
    #[tokio::test(flavor = "multi_thread")]
    async fn a_tray_started_beside_a_running_daemon_never_says_it_is_away() {
        let (_dir, paths) = place(0);
        let _daemon = start_daemon(&paths).await;
        // Each tray's client has a connection of its own, so each run races
        // the first looks against the daemon being found anew.
        for _ in 0..10 {
            let client = DaemonClient::connect(&paths.socket).unwrap();
            let (actions, _clicked) = mpsc::unbounded_channel();
            let (notifier, _toasts) = Notifier::capturing(notify::NotificationSettings::default());
            let tray = Arc::new(Mutex::new(PadTray::new(actions)));
            let following = tokio::spawn(follow(
                client,
                Handle::Headless(Arc::clone(&tray)),
                notifier,
                StateWatcherConfig::default(),
            ));
            tokio::time::timeout(Duration::from_secs(20), async {
                loop {
                    let (title, menu) = said_of_the_daemon(&tray).await;
                    assert!(!title.contains("not running"), "the tray said {title:?}");
                    assert!(!menu.contains("isn't running"), "the menu said:\n{menu}");
                    if tray.lock().await.view.alive {
                        return;
                    }
                    tokio::task::yield_now().await;
                }
            })
            .await
            .expect("the tray never found the daemon");
            following.abort();
        }
    }

    /// A tray started with no daemon says only that it is reading until
    /// its client's connection has found nobody on the socket, and that the
    /// daemon isn't running from then. No event comes with that answer:
    /// the tray looks again for it. The daemon's coming after that is
    /// said by no notification.
    #[tokio::test(flavor = "multi_thread")]
    async fn a_tray_with_no_daemon_says_so_once_nobody_is_found_and_not_that_it_came() {
        let (dir, paths) = place(0);
        // No poll: only the answer has the tray look again.
        let mut watching = StateWatcherConfig::default();
        watching.fallback_poll_interval = Duration::ZERO;
        let mut rig = tray_at(dir, paths, None, watching).await;
        tokio::time::timeout(Duration::from_secs(20), async {
            loop {
                // The tray before the client: a tray that says the daemon
                // is away was told so once its presence was known, and
                // known stays known.
                let (title, menu) = said_of_the_daemon(&rig.tray).await;
                let known = rig.client.is_presence_known();
                let away = title == "CtrlAssist [daemon not running]";
                assert!(known || !away, "away before nobody was found");
                assert_eq!(
                    away,
                    menu.starts_with("- The CtrlAssist daemon isn't running\n"),
                    "{title:?} over:\n{menu}"
                );
                if away {
                    return;
                }
                assert_eq!(title, "CtrlAssist");
                assert!(menu.starts_with("- Reading from the daemon…\n"), "{menu}");
                tokio::task::yield_now().await;
            }
        })
        .await
        .expect("the tray never said the daemon isn't running");

        rig.daemon = Some(start_daemon(&rig.paths).await);
        rig.shows("default ✓").await;
        rig.daemon.take().unwrap().stop().await;
        let heard = rig.heard_until("daemon stopped").await;
        assert!(
            !heard.iter().any(|said| said.contains("daemon is back")),
            "{heard:?}"
        );
    }

    /// Picks that undo each other send a text twice, so only the daemon's
    /// answers say when it keeps the last. Once they have, a change from
    /// elsewhere to a text sent on the way is shown: it isn't taken for
    /// a pick's own that the last is still to follow.
    #[tokio::test(flavor = "multi_thread")]
    async fn picks_that_undo_each_other_are_settled_by_their_answers() {
        let rig = rig().await;
        rig.shows("Managed: Off >").await;
        let off = {
            let mut tray = rig.tray.lock().await;
            tray.activate(pick("managed", "true"));
            tray.activate(pick("managed", "false"));
            let off = tray.view.profiles[0].toml.clone();
            tray.activate(pick("managed", "true"));
            off
        };
        // Each answer is taken with the tray's state held, so with none
        // of the three awaited every one has been counted.
        let deadline = tokio::time::Instant::now() + Duration::from_secs(20);
        while !rig.tray.lock().await.asked.is_empty() {
            assert!(
                tokio::time::Instant::now() < deadline,
                "the picks were never answered"
            );
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
        rig.shows("Managed: On >").await;
        let elsewhere = DaemonClient::connect(&rig.paths.socket).unwrap();
        elsewhere.put_profile("default", &off).await.unwrap();
        rig.shows("Managed: Off >").await;
    }

    /// A daemon that knows hundreds of pads is followed like any other:
    /// the tray reads all of its state and shows it.
    #[tokio::test(flavor = "multi_thread")]
    async fn a_daemon_that_knows_hundreds_of_pads_is_still_followed() {
        let rig = rig_remembering(450).await;
        // More than the 256 samples zenoh queues for a subscription
        // that isn't being read yet, all under the one key.
        let menu = rig.shows("Remembered Pad 449").await;
        assert!(menu.contains("Pads ("), "the daemon is followed");
    }
}
