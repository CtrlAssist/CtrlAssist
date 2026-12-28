//! The lanes the menu's clicks are taken up on: what a click asks of one
//! profile or one pad waits for what was asked of it before, and for
//! nothing else, so that an answer that takes long holds up nothing but
//! what has to come after it. A stop waits for nothing: a start may not
//! answer until it is stopped.

use std::collections::BTreeMap;
use std::ops::ControlFlow;

use ctrlassist::interface;
use ctrlassist::lanes::Lanes;
use tokio::sync::mpsc;
use tokio::task::JoinSet;
use tracing::warn;

use crate::tray::Action;

/// Where a click is taken up beside the others: on a lane, in turn with
/// what was asked on it before. What waits on an answer holds its own
/// lane and no other, so a start that takes long holds neither another
/// profile's nor a click that asks nothing of the daemon.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) enum Lane {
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

    /// Whether it is a stop, which is sent past what is under way on its
    /// lane.
    fn stops(&self) -> bool {
        self.request().is_some_and(|request| request.is_stop())
    }

    /// Whether a stop sent past it while it waits leaves it nothing to
    /// do, as the interface model has it: a start, or a hand-over of the
    /// setup that is being stopped. A pick still waits: it is kept,
    /// whatever runs.
    fn ends_with_its_setup(&self) -> bool {
        self.request()
            .is_some_and(|request| request.ends_with_its_setup())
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
    let mut lanes: Lanes<Lane, Action> = Lanes::default();
    let mut running = JoinSet::new();
    // The lane each is under way on, and whether it is a stop.
    let mut on: BTreeMap<tokio::task::Id, (Lane, bool)> = BTreeMap::new();
    loop {
        tokio::select! {
            action = clicked.recv() => {
                let Some(action) = action else {
                    return;
                };
                let Some(lane) = action.lane() else {
                    if now(action).is_break() {
                        return;
                    }
                    continue;
                };
                let stops = action.stops();
                let (ends, action) = if stops {
                    lanes.preempt(lane.clone(), action, Action::ends_with_its_setup)
                } else {
                    (Vec::new(), lanes.enqueue(lane.clone(), action))
                };
                if let Some(action) = action {
                    on.insert(running.spawn(job(action)).id(), (lane, stops));
                }
                for action in ends {
                    settled(Settled::Ended(action));
                }
            }
            Some(finished) = running.join_next_with_id() => {
                let (id, came) = match finished {
                    Ok((id, came)) => (id, Some(came)),
                    Err(error) => {
                        warn!(%error, "an action from the menu ended early");
                        (error.id(), None)
                    }
                };
                let Some((lane, stops)) = on.remove(&id) else {
                    continue;
                };
                if let Some(came) = came {
                    let stopped = !stops && lanes.is_preempted(&lane);
                    settled(Settled::Done { came, stopped });
                }
                if let (_, Some(next)) = lanes.finish(&lane, |_, _| false) {
                    let stops = next.stops();
                    on.insert(running.spawn(job(next)).id(), (lane, stops));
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
