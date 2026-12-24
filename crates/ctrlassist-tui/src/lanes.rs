//! The lanes the keys' requests are asked on: what is asked of one
//! profile, or of the setup running it, waits for what was asked of it
//! before, and for nothing else, so that an answer that takes long holds
//! up nothing but what has to come after it. A stop waits for nothing: a
//! start may not answer until it is stopped.

use std::collections::BTreeMap;

use ctrlassist::lanes::Lanes;
use tokio::task::{Id, JoinSet};

use crate::app::Request;

impl Request {
    /// The profile whose lane it waits its turn on, or none for one
    /// asked at once: of a pad, a reload, and what an update would cost,
    /// a question that changes nothing. A rename waits on the lane of
    /// the name the profile has.
    fn lane(&self) -> Option<&str> {
        match self {
            Self::Start(name)
            | Self::Stop(name)
            | Self::Update(name)
            | Self::Delete(name)
            | Self::Put { name, .. } => Some(name),
            Self::Select { setup, .. } => Some(setup),
            Self::Rename { from, .. } => Some(from),
            Self::Identify(_) | Self::Forget(_) | Self::Cost(_) | Self::Reload | Self::Quit => None,
        }
    }

    /// Whether it is a stop, which is sent past what is under way on its
    /// lane.
    fn stops(&self) -> bool {
        matches!(self, Self::Stop(_))
    }

    /// Whether a stop sent past it while it waits leaves it nothing to
    /// do: a start, or an update or a hand-over of the setup that is
    /// being stopped. What is asked of the profile itself still waits: a
    /// change is kept and a delete made, whatever runs.
    fn ends_with_its_setup(&self) -> bool {
        matches!(self, Self::Start(_) | Self::Update(_) | Self::Select { .. })
    }
}

/// Where one request under way is, and what it is.
#[derive(Debug)]
struct UnderWay {
    /// Its lane, if it has one.
    lane: Option<String>,
    /// The request.
    request: Request,
}

/// What came of a request.
#[derive(Debug, PartialEq, Eq)]
pub(crate) struct Answered<A> {
    /// What was asked.
    pub(crate) request: Request,
    /// What the daemon answered.
    pub(crate) came: A,
    /// Whether it is a start that a stop was sent past while it was
    /// under way: its refusal is then what the stop asked for.
    pub(crate) stopped: bool,
}

/// The requests under way and those waiting behind them. Dropping it
/// gives up what is under way.
#[derive(Debug)]
pub(crate) struct Asking<A> {
    lanes: Lanes<String, Request>,
    running: JoinSet<A>,
    /// What each task under way is.
    on: BTreeMap<Id, UnderWay>,
}

impl<A: Send + 'static> Asking<A> {
    pub(crate) fn new() -> Self {
        Self {
            lanes: Lanes::default(),
            running: JoinSet::new(),
            on: BTreeMap::new(),
        }
    }

    /// Starts `request`, which is on `lane` if on any, by `perform`.
    fn start<F>(
        &mut self,
        lane: Option<String>,
        request: Request,
        perform: impl FnOnce(Request) -> F,
    ) where
        F: Future<Output = A> + Send + 'static,
    {
        let id = self.running.spawn(perform(request.clone())).id();
        let under_way = UnderWay { lane, request };
        self.on.insert(id, under_way);
    }

    /// Takes `request` up, done by `perform`: at once if it has no lane,
    /// and otherwise after what was asked on its lane before it, beside
    /// what is under way on the others. A stop is the exception: it is
    /// done at once, beside what is under way on its lane, and what
    /// waited there for the setup it stops is never done.
    pub(crate) fn ask<F>(&mut self, request: Request, perform: impl FnOnce(Request) -> F)
    where
        F: Future<Output = A> + Send + 'static,
    {
        let Some(lane) = request.lane().map(str::to_string) else {
            self.start(None, request, perform);
            return;
        };
        // What a stop ends was for the setup being stopped, and is asked
        // by nobody.
        let (_ended, request) = if request.stops() {
            self.lanes
                .preempt(lane.clone(), request, Request::ends_with_its_setup)
        } else {
            (Vec::new(), self.lanes.enqueue(lane.clone(), request))
        };
        if let Some(request) = request {
            self.start(Some(lane), request, perform);
        }
    }

    /// Waits for the next answer, and starts by `perform` what waited
    /// behind it. None when nothing is under way.
    pub(crate) async fn answered<F>(
        &mut self,
        perform: impl Fn(Request) -> F,
    ) -> Option<Answered<A>>
    where
        F: Future<Output = A> + Send + 'static,
    {
        loop {
            let (id, came) = match self.running.join_next_with_id().await? {
                Ok((id, came)) => (id, Some(came)),
                // One that ended early still gives its lane up.
                Err(error) => (error.id(), None),
            };
            let Some(was) = self.on.remove(&id) else {
                continue;
            };
            let mut stopped = false;
            if let Some(lane) = was.lane {
                stopped =
                    matches!(was.request, Request::Start(_)) && self.lanes.is_preempted(&lane);
                if let (_, Some(next)) = self.lanes.finish(&lane, |_, _| false) {
                    self.start(Some(lane), next, &perform);
                }
            }
            if let Some(came) = came {
                return Some(Answered {
                    request: was.request,
                    came,
                    stopped,
                });
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use std::sync::{Arc, Mutex};

    use tokio::sync::Notify;

    use super::*;

    fn put(name: &str) -> Request {
        Request::Put {
            name: name.to_string(),
            toml: String::new(),
            identify: None,
        }
    }

    fn select(setup: &str) -> Request {
        Request::Select {
            setup: setup.to_string(),
            node: "mux".to_string(),
            choice: "assist".to_string(),
        }
    }

    /// A daemon that notes each request as it is asked and answers with
    /// the request itself: at once, but for den's start, which waits to
    /// be let go.
    fn daemon(
        asked: &Arc<Mutex<Vec<Request>>>,
        gate: &Arc<Notify>,
    ) -> impl Fn(Request) -> std::pin::Pin<Box<dyn Future<Output = Request> + Send>> {
        let (asked, gate) = (Arc::clone(asked), Arc::clone(gate));
        move |request| {
            asked.lock().unwrap().push(request.clone());
            let gate = Arc::clone(&gate);
            Box::pin(async move {
                if request == Request::Start("den".to_string()) {
                    gate.notified().await;
                }
                request
            })
        }
    }

    /// A start that doesn't answer holds its profile's requests and no
    /// other's, and a stop goes past it: the update and the hand-over
    /// that waited are never asked, the change that waited is put once
    /// both have answered, and the start's answer is marked as stopped.
    #[tokio::test]
    async fn a_stop_goes_past_a_start_that_holds_what_was_asked_after_it() {
        let asked = Arc::new(Mutex::new(Vec::new()));
        let gate = Arc::new(Notify::new());
        let perform = daemon(&asked, &gate);
        let start = Request::Start("den".to_string());
        let stop = Request::Stop("den".to_string());
        let other = Request::Start("loft".to_string());
        let mut asking = Asking::new();
        for request in [
            start.clone(),
            put("den"),
            select("den"),
            Request::Update("den".to_string()),
            other.clone(),
        ] {
            asking.ask(request, &perform);
        }
        // The other profile's start doesn't wait for den's.
        assert_eq!(*asked.lock().unwrap(), [start.clone(), other.clone()]);
        let answered = asking.answered(&perform).await.unwrap();
        assert_eq!((answered.came, answered.stopped), (other.clone(), false));

        asking.ask(stop.clone(), &perform);
        assert_eq!(
            *asked.lock().unwrap(),
            [start.clone(), other.clone(), stop.clone()]
        );
        let answered = asking.answered(&perform).await.unwrap();
        assert_eq!((answered.came, answered.stopped), (stop.clone(), false));
        // The change waits for the start the stop went past.
        assert_eq!(asked.lock().unwrap().len(), 3);

        gate.notify_one();
        let answered = asking.answered(&perform).await.unwrap();
        assert_eq!((answered.came, answered.stopped), (start.clone(), true));
        let answered = asking.answered(&perform).await.unwrap();
        assert_eq!((answered.came, answered.stopped), (put("den"), false));
        assert_eq!(asking.answered(&perform).await, None);
        assert_eq!(
            *asked.lock().unwrap(),
            [start, other, stop, put("den")],
            "the update and the hand-over were for the setup stopped"
        );
    }

    /// What has no lane is asked at once, whatever waits.
    #[tokio::test]
    async fn a_pad_a_reload_and_an_updates_cost_wait_for_nothing() {
        let asked = Arc::new(Mutex::new(Vec::new()));
        let gate = Arc::new(Notify::new());
        let perform = daemon(&asked, &gate);
        let mut asking = Asking::new();
        let requests = [
            Request::Start("den".to_string()),
            Request::Cost("den".to_string()),
            Request::Identify("address:0a:1b:2c:3d:4e:14".to_string()),
            Request::Reload,
        ];
        for request in requests.clone() {
            asking.ask(request, &perform);
        }
        assert_eq!(*asked.lock().unwrap(), requests);
    }
}
