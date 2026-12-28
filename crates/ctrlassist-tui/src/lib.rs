//! CtrlAssist's terminal interface. It draws what the SDK client mirrors
//! of the daemon, and every pick is an rpc: it holds nothing of its own
//! but the changes it asked for that the daemon hasn't published yet.
//!
//! Three parts, as the tray is built: [`view`] is what the client
//! mirrors at one moment; [`app`] is the interface's own state, moved by
//! keys, which answers with what to ask of the daemon; [`draw`] draws the
//! two. The loop here is all that touches the terminal and the daemon.

pub mod app;
pub mod draw;
pub mod view;

use std::io::IsTerminal;
use std::path::{Path, PathBuf};
use std::time::Duration;

use anyhow::Result;
use crossterm::event::{Event, EventStream, KeyEventKind};
use ctrlassist::interface::{self, Answered, Asking, Outcome};
use ctrlassist::picks::PendingPicks;
use ctrlassist::{DaemonClient, PresetForm, StateWatcher, StateWatcherConfig};
use ctrlassist_runtime::bus;
use futures_util::{Stream, StreamExt};
use ratatui::Terminal;
use ratatui::backend::Backend;
use tokio::signal::unix::{SignalKind, signal};

use app::{App, Request};
use view::View;

/// How something asked of the daemon came out.
#[derive(Clone, Debug, PartialEq, Eq)]
enum Answer {
    /// Done, with a line to say of it where the page won't show it.
    Done(Option<String>),
    /// Not done, and why.
    Refused(String),
    /// A rename whose new name is kept and whose old one couldn't be
    /// deleted, and why.
    Both(String),
    /// What taking a setup's changed profile up would cost.
    Cost {
        /// The setup.
        setup: String,
        /// Whether its virtual pads would be made anew.
        disruptive: bool,
    },
}

/// Asks the daemon for what a key asked for, as every interface asks.
async fn perform(daemon: DaemonClient, request: Request) -> Answer {
    let outcome = interface::perform(&daemon, &request).await;
    said(&request, outcome)
}

/// What the status line says of what came of `request`.
fn said(request: &Request, outcome: Outcome) -> Answer {
    let what = match request {
        Request::Identify(pad) => format!("couldn't identify {pad}"),
        Request::Forget(pad) => format!("couldn't forget {pad}"),
        Request::Start(name) => format!("couldn't start {name}"),
        Request::Stop(name) => format!("couldn't stop {name}"),
        Request::Select { node, choice, .. } => format!("couldn't hand {node} to {choice}"),
        Request::Cost(setup) => format!("couldn't ask what updating {setup} costs"),
        Request::Update(setup) => format!("couldn't update {setup}"),
        Request::Reload => "couldn't reload".to_string(),
        Request::Put { name, .. } => format!("couldn't keep {name}"),
        Request::Copy { to, .. } | Request::Rename { to, .. } => format!("couldn't keep {to}"),
        Request::Delete(name) => format!("couldn't delete {name}"),
    };
    match (request, outcome) {
        (_, Outcome::Refused(error)) => Answer::Refused(format!("{what}: {error}")),
        (Request::Rename { from, to, .. }, Outcome::HalfRenamed(error)) => Answer::Both(format!(
            "{to} is kept, but {from} couldn't be deleted: {error}"
        )),
        // Kept, so the pick stands; what its setup made of it is said.
        (Request::Put { name, .. }, Outcome::Untaken(error)) => Answer::Both(format!(
            "{name} is kept, but its setup didn't take the change: {error}"
        )),
        (Request::Put { name, .. }, Outcome::Restarted { .. }) => {
            Answer::Done(Some(format!("{name} restarted to take the change")))
        }
        (Request::Cost(setup), Outcome::Cost { disruptive }) => Answer::Cost {
            setup: setup.clone(),
            disruptive,
        },
        (Request::Update(setup), Outcome::Updated { disruptive: true }) => {
            Answer::Done(Some(format!("{setup} restarted with its profile")))
        }
        (Request::Update(setup), Outcome::Updated { disruptive: false }) => {
            Answer::Done(Some(format!("{setup} took its profile up as it runs")))
        }
        (_, Outcome::Reloaded(read)) => Answer::Done(Some(
            if read.changed.is_empty() && read.removed.is_empty() {
                "read again: nothing had changed".to_string()
            } else {
                format!(
                    "read again: {} changed, {} gone, {} with something wrong",
                    read.changed.len(),
                    read.removed.len(),
                    read.wrong.len()
                )
            },
        )),
        (Request::Forget(pad), _) => Answer::Done(Some(format!("forgot {pad}"))),
        (Request::Delete(name), _) => Answer::Done(Some(format!("deleted {name}"))),
        (Request::Rename { from, to, .. }, _) => Answer::Done(Some(format!("{from} is now {to}"))),
        _ => Answer::Done(None),
    }
}

/// What the daemon keeps as the interface shows it: each profile with a
/// change of the interface's own that the daemon hasn't published yet
/// as that change leaves it, so that the next is built on it.
fn seen(picks: &mut PendingPicks, mut view: View) -> View {
    picks.apply_to(&mut view.snapshot.profiles);
    view
}

/// Takes up what a key asked for, by `perform`, on its lane. A change
/// to a profile is held, and shown as made from the next view on.
fn ask<F>(
    asking: &mut Asking<Answer>,
    picks: &mut PendingPicks,
    view: &View,
    request: Request,
    perform: impl FnOnce(Request) -> F,
) where
    F: Future<Output = Answer> + Send + 'static,
{
    if let Request::Put { name, toml, .. } = &request {
        // A profile being made has nothing to hold over: its change is
        // counted until answered, as any is.
        let was = view.profile(name).map_or("", |kept| kept.toml.as_str());
        picks.record(name, was, toml);
    }
    asking.ask(request, perform);
}

/// Takes the daemon's answer to something asked.
fn answer(picks: &mut PendingPicks, app: &mut App, view: &View, answered: Answered<Answer>) {
    let Answered {
        request,
        came,
        stopped,
    } = answered;
    if let Request::Put { name, .. } = &request {
        picks.mark_answered(name);
        // The change was shown as made. Refused, the profile is shown
        // as the daemon keeps it again.
        if matches!(came, Answer::Refused(_)) {
            picks.discard(name);
        }
    }
    match came {
        Answer::Done(Some(said)) => app.say(said),
        // A start that a stop was sent past is refused, as the stop
        // asked.
        Answer::Refused(_) if stopped => {}
        Answer::Refused(why) => {
            // The cursor went ahead to a new name that isn't coming.
            if let Request::Rename { from, to, .. } = &request {
                app.unrenamed(from, to);
            }
            app.refuse(why);
        }
        Answer::Both(why) => app.refuse(why),
        Answer::Cost { setup, disruptive } => app.costed(view, &setup, disruptive),
        Answer::Done(None) => {}
    }
}

/// Draws what `daemon` mirrors on `terminal` and takes `keys` until the
/// person leaves or the keys end. Each thing asked of the daemon is
/// asked beside the loop, so a slow answer never holds up a key: what
/// is asked of one profile in the order asked, but for a stop, which is
/// asked at once.
///
/// # Errors
///
/// Fails if the terminal can't be drawn on or a key can't be read.
pub async fn follow<B>(
    terminal: &mut Terminal<B>,
    daemon: DaemonClient,
    mut keys: impl Stream<Item = std::io::Result<Event>> + Unpin,
) -> Result<()>
where
    B: Backend,
    B::Error: std::error::Error + Send + Sync + 'static,
{
    // Said to the daemon's other clients for as long as this runs.
    let _announcement = daemon.announce(ctrlassist::ClientKind::Tui);
    // No tick of the watcher's own: nothing here is timed, and what the
    // mirror holds is read again at every event.
    let mut untimed = StateWatcherConfig::default();
    untimed.fallback_poll_interval = Duration::ZERO;
    let mut watcher = StateWatcher::new(&daemon, None, untimed);
    let mut asking = Asking::new();
    let mut picks = PendingPicks::default();
    let mut terminate = signal(SignalKind::terminate())?;
    let mut hangup = signal(SignalKind::hangup())?;
    let mut app = App::default();
    // Why the daemon last served no fields, as it was last told to
    // the person: told once for each refusal, the client asking again
    // by itself.
    let mut told: Option<String> = None;
    let mut answered = std::pin::pin!(daemon.wait_presence_known());
    loop {
        let view = seen(&mut picks, View::of(&daemon));
        match &view.snapshot.preset_form {
            PresetForm::Refused(why) if told.as_ref() != Some(why) => {
                app.refuse(format!(
                    "the daemon didn't say what a profile's settings are ({why}); it is asked again"
                ));
                told = Some(why.clone());
            }
            PresetForm::Refused(_) => {}
            _ => told = None,
        }
        app.settle(&view);
        terminal.draw(|frame| draw::draw(frame, &view, &app))?;
        tokio::select! {
            key = keys.next() => match key {
                Some(Ok(Event::Key(key))) if key.kind == KeyEventKind::Press => {
                    let request = app.on_key(&view, key);
                    if app.leaving {
                        return Ok(());
                    }
                    if let Some(request) = request {
                        ask(&mut asking, &mut picks, &view, request, |request| {
                            perform(daemon.clone(), request)
                        });
                    }
                }
                // Anything else, a resize among it, is drawn again for.
                Some(Ok(_)) => {}
                Some(Err(error)) => return Err(error.into()),
                None => return Ok(()),
            },
            event = watcher.next() => {
                if event.is_none() {
                    return Ok(());
                }
            }
            // The answer that no daemon is there comes with no event to
            // draw again on.
            () = &mut answered, if !view.known => {}
            Some(answered) = asking.answered(|request| perform(daemon.clone(), request)) => {
                answer(&mut picks, &mut app, &view, answered);
            }
            _ = terminate.recv() => return Ok(()),
            _ = hangup.recv() => return Ok(()),
        }
    }
}

/// With no daemon on `socket`, asks the session bus for one, once, as
/// the interface starts: the client's connection finds it as it comes. Returns
/// whether a daemon then holds its name.
async fn ask_for_daemon(daemon: DaemonClient, socket: PathBuf) -> bool {
    let absent = async {
        daemon.wait_presence_known().await;
        !daemon.is_available()
    };
    bus::ask_where_absent(ctrlassist_protocol::DAEMON_BUS_NAME, &socket, absent).await
}

/// Runs the interface on the terminal until the person leaves it. With
/// `autostart`, the session bus is asked to start the daemon when none
/// is running.
///
/// # Errors
///
/// Fails if standard input or output isn't a terminal, if the session
/// to the daemon can't be opened, or if the terminal can't be drawn on
/// or read. The terminal is given back first.
pub async fn run(socket: &Path, autostart: bool) -> Result<()> {
    // Said here, where raw mode's own refusal is only an errno.
    if !(std::io::stdin().is_terminal() && std::io::stdout().is_terminal()) {
        anyhow::bail!(
            "the terminal interface needs a terminal to draw on and read keys from; for a script, see `ctrlassist --help`"
        );
    }
    let daemon = DaemonClient::connect(socket)?;
    if autostart {
        tokio::spawn(ask_for_daemon(daemon.clone(), socket.to_path_buf()));
    }
    // This puts the terminal back as it was on a panic as well.
    let mut terminal = ratatui::try_init()?;
    let outcome = follow(&mut terminal, daemon, EventStream::new()).await;
    ratatui::try_restore()?;
    outcome
}

#[cfg(test)]
mod tests {
    use std::pin::Pin;
    use std::sync::{Arc, Mutex};

    use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
    use ctrlassist::Profile;
    use tokio::sync::{Notify, Semaphore};

    use super::*;
    use crate::app::{Focus, Row};

    /// What the status line says of each thing that can come of a
    /// request: the request named, the daemon's reason after it, and a
    /// rename half done and a change kept and not taken told from a
    /// refusal.
    #[test]
    fn what_came_of_a_request_is_said_on_the_status_line() {
        let refused = || ctrlassist::Error::Rpc {
            code: ctrlassist::ErrorCode::BadRequest,
            message: "no".to_string(),
        };
        let name = || "couch".to_string();
        let pad = || "address:aa".to_string();
        let put = Request::Put {
            name: name(),
            toml: String::new(),
            identify: None,
        };
        let rename = Request::Rename {
            from: "den".to_string(),
            to: name(),
            toml: String::new(),
        };
        let copy = Request::Copy {
            from: "den".to_string(),
            to: name(),
            toml: String::new(),
        };
        let select = Request::Select {
            setup: name(),
            node: "mux".to_string(),
            choice: "assist".to_string(),
        };
        // Refused, each by what was asked.
        for (request, what) in [
            (Request::Identify(pad()), "couldn't identify address:aa"),
            (Request::Forget(pad()), "couldn't forget address:aa"),
            (Request::Start(name()), "couldn't start couch"),
            (Request::Stop(name()), "couldn't stop couch"),
            (select, "couldn't hand mux to assist"),
            (
                Request::Cost(name()),
                "couldn't ask what updating couch costs",
            ),
            (Request::Update(name()), "couldn't update couch"),
            (Request::Reload, "couldn't reload"),
            (put.clone(), "couldn't keep couch"),
            (copy.clone(), "couldn't keep couch"),
            (rename.clone(), "couldn't keep couch"),
            (Request::Delete(name()), "couldn't delete couch"),
        ] {
            let Answer::Refused(why) = said(&request, Outcome::Refused(refused())) else {
                unreachable!("a refusal is said as one");
            };
            assert!(why.starts_with(&format!("{what}: no")), "{why}");
        }
        // Done, with a line where the page won't show it.
        let done = |request: &Request, outcome| match said(request, outcome) {
            Answer::Done(line) => line,
            other => unreachable!("done is said as done: {other:?}"),
        };
        assert_eq!(done(&Request::Start(name()), Outcome::Done), None);
        assert_eq!(done(&put, Outcome::Done), None);
        assert_eq!(done(&copy, Outcome::Done), None);
        assert_eq!(
            done(&Request::Forget(pad()), Outcome::Done).as_deref(),
            Some("forgot address:aa")
        );
        assert_eq!(
            done(&Request::Delete(name()), Outcome::Done).as_deref(),
            Some("deleted couch")
        );
        assert_eq!(
            done(&rename, Outcome::Done).as_deref(),
            Some("den is now couch")
        );
        assert_eq!(
            done(&put, Outcome::Restarted { start: 2 }).as_deref(),
            Some("couch restarted to take the change")
        );
        let updated = |disruptive| done(&Request::Update(name()), Outcome::Updated { disruptive });
        assert_eq!(
            updated(true).as_deref(),
            Some("couch restarted with its profile")
        );
        assert_eq!(
            updated(false).as_deref(),
            Some("couch took its profile up as it runs")
        );
        let reloaded = |changed: &[&str]| {
            let read = ctrlassist::ReloadReport {
                changed: changed.iter().map(|name| (*name).to_string()).collect(),
                removed: Vec::new(),
                wrong: Vec::new(),
                updating: Vec::new(),
            };
            done(&Request::Reload, Outcome::Reloaded(read))
        };
        assert_eq!(
            reloaded(&[]).as_deref(),
            Some("read again: nothing had changed")
        );
        assert_eq!(
            reloaded(&["couch"]).as_deref(),
            Some("read again: 1 changed, 0 gone, 0 with something wrong")
        );
        // Kept, and something of it not done: said, and not a refusal.
        assert_eq!(
            said(&rename, Outcome::HalfRenamed(refused())),
            Answer::Both(
                "couch is kept, but den couldn't be deleted: no (bad-request)".to_string()
            )
        );
        assert_eq!(
            said(&put, Outcome::Untaken(refused())),
            Answer::Both(
                "couch is kept, but its setup didn't take the change: no (bad-request)".to_string()
            )
        );
        assert_eq!(
            said(&Request::Cost(name()), Outcome::Cost { disruptive: true }),
            Answer::Cost {
                setup: name(),
                disruptive: true,
            }
        );
    }

    /// Started on a socket that isn't the user's own, with no daemon
    /// there, the interface asks no bus for one: the bus starts a daemon
    /// on the user's own socket and nowhere else.
    #[tokio::test(flavor = "multi_thread")]
    async fn with_no_daemon_on_a_socket_not_the_users_own_no_bus_is_asked() {
        let dir = tempfile::Builder::new()
            .prefix("ctrlassist-tui-")
            .tempdir_in("/tmp")
            .unwrap();
        let socket = dir.path().join("zenoh.sock");
        let daemon = DaemonClient::connect(&socket).unwrap();
        assert!(!ask_for_daemon(daemon, socket).await);
    }

    /// A daemon that keeps `couch`: it takes each change once it is
    /// let, keeps it or refuses it, and never answers a start until it
    /// is let go.
    struct Fake {
        kept: Mutex<Vec<Profile>>,
        /// One permit for each change it may answer.
        changes: Semaphore,
        refuses: bool,
        start: Notify,
    }

    impl Fake {
        fn new(refuses: bool) -> Arc<Self> {
            Arc::new(Self {
                kept: Mutex::new(view::tests::view(None).snapshot.profiles),
                changes: Semaphore::new(0),
                refuses,
                start: Notify::new(),
            })
        }

        /// What it publishes now, as the interface shows it.
        fn seen(&self, picks: &mut PendingPicks) -> View {
            let mut view = view::tests::view(None);
            view.snapshot
                .profiles
                .clone_from(&self.kept.lock().unwrap());
            seen(picks, view)
        }

        /// The text it keeps `couch` as.
        fn couch(&self) -> String {
            let kept = self.kept.lock().unwrap();
            let couch = kept.iter().find(|profile| profile.name == "couch");
            couch.unwrap().toml.clone()
        }
    }

    type Performed = Pin<Box<dyn Future<Output = Answer> + Send>>;

    fn performer(fake: &Arc<Fake>) -> impl Fn(Request) -> Performed {
        let fake = Arc::clone(fake);
        move |request| {
            let fake = Arc::clone(&fake);
            Box::pin(async move {
                match request {
                    Request::Put { name, toml, .. } => {
                        fake.changes.acquire().await.unwrap().forget();
                        if fake.refuses {
                            return Answer::Refused(format!("couldn't keep {name}"));
                        }
                        let mut kept = fake.kept.lock().unwrap();
                        let profile = kept.iter_mut().find(|profile| profile.name == name);
                        profile.unwrap().toml = toml;
                        Answer::Done(None)
                    }
                    Request::Start(name) => {
                        fake.start.notified().await;
                        Answer::Refused(format!("couldn't start {name}"))
                    }
                    _ => Answer::Done(None),
                }
            })
        }
    }

    /// The interface at `couch`, with the daemon it asks.
    struct Rig {
        fake: Arc<Fake>,
        asking: Asking<Answer>,
        picks: PendingPicks,
        app: App,
    }

    impl Rig {
        fn new(refuses: bool) -> Self {
            Self {
                fake: Fake::new(refuses),
                asking: Asking::new(),
                picks: PendingPicks::default(),
                app: App {
                    profile: Some("couch".to_string()),
                    focus: Focus::Detail,
                    ..App::default()
                },
            }
        }

        fn seen(&mut self) -> View {
            self.fake.seen(&mut self.picks)
        }

        fn ask(&mut self, request: Request) {
            let view = self.seen();
            let perform = performer(&self.fake);
            ask(&mut self.asking, &mut self.picks, &view, request, perform);
        }

        /// Presses `keys` on the row of the field `key`, over what is
        /// seen now, and asks for what they ask.
        fn press(&mut self, key: &str, keys: &[KeyCode]) {
            self.app.on = Some(Row::Field(key.to_string()));
            for code in keys {
                let view = self.seen();
                let key = KeyEvent::new(*code, KeyModifiers::NONE);
                if let Some(request) = self.app.on_key(&view, key) {
                    self.ask(request);
                }
            }
        }

        /// Takes the next answer, and gives what was asked.
        async fn answered(&mut self) -> Request {
            let perform = performer(&self.fake);
            let answered = self.asking.answered(perform).await.unwrap();
            let request = answered.request.clone();
            let view = self.seen();
            answer(&mut self.picks, &mut self.app, &view, answered);
            request
        }

        /// The text `couch` is shown as.
        fn shown(&mut self) -> String {
            self.seen().profile("couch").unwrap().toml.clone()
        }
    }

    const DUALSENSE: &str = "identity = \"dualsense\"\n";
    const MANAGED: &str = "managed = true\n";

    /// A second pick keyed before the daemon has published the first is
    /// built on the first, and both are kept.
    #[tokio::test]
    async fn two_picks_inside_one_round_trip_both_land() {
        let mut rig = Rig::new(false);
        let was = rig.fake.couch();
        rig.press("identity", &[KeyCode::Enter, KeyCode::Down, KeyCode::Enter]);
        // Shown as made, the daemon keeping it as it was.
        assert!(rig.shown().contains(DUALSENSE));
        assert_eq!(rig.fake.couch(), was);
        rig.press("managed", &[KeyCode::Enter]);
        let shown = rig.shown();
        assert!(
            shown.contains(DUALSENSE) && shown.contains(MANAGED),
            "{shown}"
        );

        // The first is kept and published: the second is still shown.
        rig.fake.changes.add_permits(1);
        rig.answered().await;
        assert!(!rig.fake.couch().contains(MANAGED));
        assert_eq!(rig.shown(), shown);
        rig.fake.changes.add_permits(1);
        rig.answered().await;
        assert_eq!(rig.fake.couch(), shown);
        assert_eq!(rig.shown(), shown);
        assert!(rig.picks.is_empty() && rig.picks.all_answered());
        assert_eq!(rig.app.message, None);
    }

    /// A change the daemon refuses is said, and the profile is shown as
    /// the daemon keeps it again.
    #[tokio::test]
    async fn a_refused_change_is_no_longer_shown() {
        let mut rig = Rig::new(true);
        let was = rig.fake.couch();
        rig.press("managed", &[KeyCode::Enter]);
        assert!(rig.shown().contains(MANAGED));
        rig.fake.changes.add_permits(1);
        rig.answered().await;
        assert_eq!(rig.shown(), was);
        assert!(rig.picks.is_empty() && rig.picks.all_answered());
        assert!(rig.app.message.as_ref().is_some_and(|said| said.error));
    }

    /// Picks that wait behind a start are shown, and are still shown and
    /// then kept when a stop is sent past the start.
    #[tokio::test]
    async fn a_stop_leaves_the_picks_that_waited_held_and_then_kept() {
        let mut rig = Rig::new(false);
        let was = rig.fake.couch();
        rig.ask(Request::Start("couch".to_string()));
        rig.press("identity", &[KeyCode::Enter, KeyCode::Down, KeyCode::Enter]);
        rig.press("managed", &[KeyCode::Enter]);
        let shown = rig.shown();
        assert!(
            shown.contains(DUALSENSE) && shown.contains(MANAGED),
            "{shown}"
        );
        rig.fake.changes.add_permits(2);

        rig.ask(Request::Stop("couch".to_string()));
        assert_eq!(rig.answered().await, Request::Stop("couch".to_string()));
        // Neither change is asked until the start has answered.
        assert_eq!(rig.fake.couch(), was);
        assert_eq!(rig.shown(), shown);

        // The start the stop ended isn't said as refused.
        rig.fake.start.notify_one();
        assert_eq!(rig.answered().await, Request::Start("couch".to_string()));
        assert_eq!(rig.app.message, None);
        rig.answered().await;
        rig.answered().await;
        assert_eq!(rig.fake.couch(), shown);
        assert_eq!(rig.shown(), shown);
        assert!(rig.picks.is_empty() && rig.picks.all_answered());
    }
}
