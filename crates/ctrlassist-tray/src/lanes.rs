//! The lanes the menu's clicks are taken up on: what a click asks of one
//! profile or one pad waits for what was asked of it before, and for
//! nothing else, so that an answer that takes long holds up nothing but
//! what has to come after it. A stop waits for nothing: a start may not
//! answer until it is stopped.
//!
//! The turns are the interface model's one asking's, which the window
//! and the terminal interface take theirs by too. What is the tray's
//! own is here: a lane for what it aims at, which asks nothing of the
//! daemon, and the clicks that have no lane at all.

use std::ops::ControlFlow;

use ctrlassist::interface::{self, Answered, Asking, InTurn};
use tokio::sync::mpsc;
use tracing::warn;

use crate::tray::Action;

/// Where a click is taken up beside the others: on a lane, in turn with
/// what was asked on it before. What waits on an answer holds its own
/// lane and no other, so a start that takes long holds neither another
/// profile's nor a click that asks nothing of the daemon.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Lane {
    /// A profile's, and its setup's: started, changed and handed over
    /// in the order asked, and stopped at once.
    Profile(String),
    /// A pad's: buzzed and forgotten in the order asked.
    Pad(String),
    /// The profile last used, kept in the order it was aimed at.
    Target,
}

impl Action {
    /// The lane the action waits its turn on, or none for one taken up
    /// at once: quitting and opening the window. What it asks of the
    /// daemon waits where the interface model has it wait.
    pub(crate) fn lane(&self) -> Option<Lane> {
        match (self.request().and_then(|request| request.lane()), self) {
            (Some(interface::Lane::Profile(name)), _) => Some(Lane::Profile(name)),
            (Some(interface::Lane::Pad(pad)), _) => Some(Lane::Pad(pad)),
            (None, Self::Aim(_)) => Some(Lane::Target),
            (None, _) => None,
        }
    }
}

/// A click takes its turn as what it asks of the daemon does, where it
/// asks anything.
impl InTurn for Action {
    type Lane = Lane;

    fn lane(&self) -> Option<Lane> {
        Self::lane(self)
    }

    fn is_stop(&self) -> bool {
        self.request().is_some_and(|request| request.is_stop())
    }

    /// As the interface model has it: a start, or a hand-over of the
    /// setup that is being stopped. A pick still waits: it is kept,
    /// whatever runs.
    fn ends_with_its_setup(&self) -> bool {
        self.request()
            .is_some_and(|request| request.ends_with_its_setup())
    }

    /// Never: each pick is asked, though the one after it carries its
    /// whole text. The tray counts each pick it asked to tell a restart
    /// that came of one from news of the setup, and counts it answered
    /// when the daemon answers it; one passed over would be answered by
    /// nobody.
    fn is_carried_by(&self, _next: &Self) -> bool {
        false
    }
}

/// What became of a click that had a lane.
#[derive(Debug, PartialEq, Eq)]
pub(crate) enum Settled<R> {
    /// It was done, and came to this.
    Done {
        /// What its job answered.
        came: R,
        /// Whether a stop was sent past it while it was under way: what
        /// it then failed at was what the stop asked for.
        stopped: bool,
    },
    /// It waited, and a stop sent past it left it nothing to do.
    Ended(Action),
}

/// Takes the clicks up as they come: one with no lane at once, by `now`,
/// which says whether to go on; any other by `job`, on its lane, after
/// what was asked there before it and beside what is under way on the
/// others. A stop is the exception: it is taken up at once, beside what
/// is under way on its lane, and ends the starts and hand-overs that
/// waited there. `settled` is told what became of each. Ends when `now`
/// says to or the clicks end, dropping what is under way.
pub(crate) async fn dispatch<F, R>(
    mut clicked: mpsc::UnboundedReceiver<Action>,
    mut now: impl FnMut(Action) -> ControlFlow<()>,
    job: impl Fn(Action) -> F,
    mut settled: impl FnMut(Settled<R>),
) where
    F: Future<Output = R> + Send + 'static,
    R: Send + 'static,
{
    let mut asking: Asking<R, Action> = Asking::new();
    loop {
        tokio::select! {
            action = clicked.recv() => {
                let Some(action) = action else {
                    return;
                };
                if action.lane().is_none() {
                    if now(action).is_break() {
                        return;
                    }
                    continue;
                }
                for ended in asking.ask(action, &job) {
                    settled(Settled::Ended(ended));
                }
            }
            Some(answered) = asking.answered(&job), if !asking.is_idle() => {
                let Answered { came, stopped, .. } = answered;
                match came {
                    Some(came) => settled(Settled::Done { came, stopped }),
                    None => warn!("an action from the menu ended early"),
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use std::sync::{Arc, Mutex};

    use tokio::sync::oneshot;

    use super::*;

    fn start(name: &str) -> Action {
        Action::Start(name.to_string())
    }

    fn put(name: &str) -> Action {
        Action::Put {
            name: name.to_string(),
            toml: String::new(),
            identify: None,
        }
    }

    /// What a profile is asked, a pad is asked and the target kept each
    /// have a lane of their own; quitting and opening the window none.
    #[test]
    fn each_profile_and_each_pad_has_a_lane_and_quit_and_settings_none() {
        let couch = Some(Lane::Profile("couch".to_string()));
        for action in [
            start("couch"),
            Action::Stop("couch".to_string()),
            put("couch"),
            Action::Select {
                setup: "couch".to_string(),
                node: "mux".to_string(),
                choice: "assist".to_string(),
            },
        ] {
            assert_eq!(action.lane(), couch, "{action:?}");
        }
        assert_eq!(start("desk").lane(), Some(Lane::Profile("desk".into())));
        let pad = Some(Lane::Pad("couch".to_string()));
        assert_eq!(Action::Identify("couch".into()).lane(), pad);
        assert_eq!(Action::Forget("couch".into()).lane(), pad);
        assert_eq!(Action::Aim("couch".into()).lane(), Some(Lane::Target));
        assert_eq!(Action::Quit.lane(), None);
        assert_eq!(Action::Settings.lane(), None);
    }

    fn select(setup: &str) -> Action {
        Action::Select {
            setup: setup.to_string(),
            node: "mux".to_string(),
            choice: "assist".to_string(),
        }
    }

    /// A start that is never answered holds the pick after it on its
    /// profile, and nothing else: another profile's start, aiming,
    /// opening the window and quitting all go on. Nor does it hold the
    /// profile's stop, which is done while the start still waits, and
    /// ends the hand-over and the second start that waited behind it,
    /// done by nobody. The start, answered after, is said to have had a
    /// stop sent past it, and the stop and what came after aren't.
    #[tokio::test]
    async fn a_start_never_answered_holds_what_comes_after_it_on_its_profile_but_a_stop() {
        let (clicks, clicked) = mpsc::unbounded_channel();
        let done: Arc<Mutex<Vec<String>>> = Arc::default();
        let now_seen: Arc<Mutex<Vec<String>>> = Arc::default();
        // The answer to couch's first start, held until the test sends.
        let (answer, answered) = oneshot::channel::<()>();
        let answered = Arc::new(Mutex::new(Some(answered)));
        let (all_done, mut finished) = mpsc::unbounded_channel::<()>();
        let job = {
            let done = Arc::clone(&done);
            move |action: Action| {
                let wait = matches!(&action, Action::Start(name) if name == "couch")
                    .then(|| answered.lock().unwrap().take())
                    .flatten();
                let (done, all_done) = (Arc::clone(&done), all_done.clone());
                async move {
                    if let Some(wait) = wait {
                        let _ = wait.await;
                    }
                    done.lock().unwrap().push(action.named());
                    let _ = all_done.send(());
                    action.named()
                }
            }
        };
        let now = {
            let now_seen = Arc::clone(&now_seen);
            move |action: Action| {
                now_seen.lock().unwrap().push(action.named());
                if action == Action::Quit {
                    ControlFlow::Break(())
                } else {
                    ControlFlow::Continue(())
                }
            }
        };
        let settled: Arc<Mutex<Vec<Settled<String>>>> = Arc::default();
        let settle = {
            let settled = Arc::clone(&settled);
            move |what| settled.lock().unwrap().push(what)
        };
        let dispatcher = tokio::spawn(dispatch(clicked, now, job, settle));
        for action in [
            start("couch"),
            put("couch"),
            select("couch"),
            start("couch"),
            Action::Stop("couch".into()),
            start("desk"),
            Action::Aim("desk".into()),
            Action::Settings,
            Action::Identify("pad".into()),
        ] {
            clicks.send(action).unwrap();
        }
        // Four are done while couch's start waits, its stop among them.
        for _ in 0..4 {
            finished.recv().await.unwrap();
        }
        let mut seen = done.lock().unwrap().clone();
        seen.sort();
        assert_eq!(
            seen,
            ["aim at desk", "identify pad", "start desk", "stop couch"]
        );
        assert_eq!(*now_seen.lock().unwrap(), ["open the settings window"]);
        // Answered: the pick that waited, after the start and the stop.
        answer.send(()).unwrap();
        for _ in 0..2 {
            finished.recv().await.unwrap();
        }
        assert_eq!(
            done.lock().unwrap()[4..],
            ["start couch", "keep couch as picked"]
        );
        // Quit ends it, with nothing under way.
        clicks.send(Action::Quit).unwrap();
        dispatcher.await.unwrap();
        assert_eq!(now_seen.lock().unwrap().last().unwrap(), "quit");
        assert_eq!(done.lock().unwrap().len(), 6, "no more was done");
        let settled = settled.lock().unwrap();
        assert_eq!(
            settled[..2],
            [
                Settled::Ended(select("couch")),
                Settled::Ended(start("couch"))
            ]
        );
        let stopped = |named: &str| {
            settled.iter().find_map(|settled| match settled {
                Settled::Done { came, stopped } if came == named => Some(*stopped),
                _ => None,
            })
        };
        assert_eq!(stopped("start couch"), Some(true));
        assert_eq!(stopped("stop couch"), Some(false));
        assert_eq!(stopped("keep couch as picked"), Some(false));
        assert_eq!(stopped("start desk"), Some(false));
    }

    /// A click whose work ends early, as by a panic, is settled as
    /// nothing and gives its lane up: what was asked after it on the
    /// same lane is still done.
    #[tokio::test]
    async fn a_click_whose_work_ends_early_holds_nothing_up() {
        let (clicks, clicked) = mpsc::unbounded_channel();
        let job = |action: Action| async move {
            assert!(
                action != start("couch"),
                "the first start's work ends early"
            );
            action.named()
        };
        let now = |_action: Action| ControlFlow::Break(());
        let (settle, mut settled) = mpsc::unbounded_channel();
        let dispatcher = tokio::spawn(dispatch(clicked, now, job, move |what| {
            let _ = settle.send(what);
        }));
        clicks.send(start("couch")).unwrap();
        clicks.send(put("couch")).unwrap();
        assert_eq!(
            settled.recv().await,
            Some(Settled::Done {
                came: "keep couch as picked".to_string(),
                stopped: false
            })
        );
        clicks.send(Action::Quit).unwrap();
        dispatcher.await.unwrap();
    }

    /// Quit is taken up while a start is still unanswered, which is
    /// dropped with the rest.
    #[tokio::test]
    async fn quit_does_not_wait_for_a_start() {
        let (clicks, clicked) = mpsc::unbounded_channel();
        let job = |_action: Action| std::future::pending::<()>();
        let now = |action: Action| {
            if action == Action::Quit {
                ControlFlow::Break(())
            } else {
                ControlFlow::Continue(())
            }
        };
        let dispatcher = tokio::spawn(dispatch(clicked, now, job, |_| {}));
        clicks.send(start("couch")).unwrap();
        clicks.send(Action::Quit).unwrap();
        dispatcher.await.unwrap();
    }
}
