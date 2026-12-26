//! The one asking of the daemon, in turn: what is asked of one profile,
//! of the setup running it, or of one pad waits for what was asked of it
//! before, and for nothing else, so that an answer that takes long holds
//! up nothing but what has to come after it. A stop waits for nothing: a
//! start may not answer until it is stopped.

use std::collections::BTreeMap;

use tokio::task::{Id, JoinSet};

use super::requests::{Lane, Request};
use crate::lanes::Lanes;

/// Something asked in turn: where it waits, and what it is to a stop.
/// The interface model's [`Request`] is; so is an interface's own type
/// for a request, which says these of the request it makes.
pub trait InTurn: Clone {
    /// Where one waits its turn.
    type Lane: Ord + Clone;

    /// The lane it waits its turn on, or none for one asked at once.
    fn lane(&self) -> Option<Self::Lane>;

    /// Whether it is a stop, which is sent past what is under way on its
    /// lane.
    fn is_stop(&self) -> bool;

    /// Whether a stop sent past it while it waits leaves it nothing to
    /// do.
    fn ends_with_its_setup(&self) -> bool;

    /// Whether `next`, asked on the same lane after this one and before
    /// this one is begun, carries it whole.
    fn is_carried_by(&self, next: &Self) -> bool;
}

impl InTurn for Request {
    type Lane = Lane;

    fn lane(&self) -> Option<Lane> {
        Self::lane(self)
    }

    fn is_stop(&self) -> bool {
        Self::is_stop(self)
    }

    fn ends_with_its_setup(&self) -> bool {
        Self::ends_with_its_setup(self)
    }

    fn is_carried_by(&self, next: &Self) -> bool {
        Self::is_carried_by(self, next)
    }
}

/// Where one request under way is, and what it is.
#[derive(Debug)]
struct UnderWay<T: InTurn> {
    /// Its lane, if it has one.
    lane: Option<T::Lane>,
    /// The request.
    request: T,
}

/// What came of a request.
#[derive(Debug, PartialEq, Eq)]
pub struct Answered<A, T = Request> {
    /// What was asked.
    pub request: T,
    /// What was answered; nothing for one whose asking ended early, as
    /// by a panic, which is settled all the same.
    pub came: Option<A>,
    /// Whether a stop was sent past it while it was under way: what it
    /// came to is then what the stop asked for, as a start refused.
    pub stopped: bool,
    /// What waited behind it and is passed over, the request after each
    /// carrying it whole: settled without being asked.
    pub passed: Vec<T>,
}

/// The requests under way and those waiting behind them. Dropping it
/// gives up what is under way.
#[derive(Debug)]
pub struct Asking<A, T: InTurn = Request> {
    lanes: Lanes<T::Lane, T>,
    running: JoinSet<A>,
    /// What each task under way is.
    on: BTreeMap<Id, UnderWay<T>>,
}

impl<A: Send + 'static, T: InTurn> Default for Asking<A, T> {
    fn default() -> Self {
        Self::new()
    }
}

impl<A: Send + 'static, T: InTurn> Asking<A, T> {
    /// An asking with nothing under way.
    #[must_use]
    pub fn new() -> Self {
        Self {
            lanes: Lanes::default(),
            running: JoinSet::new(),
            on: BTreeMap::new(),
        }
    }

    /// Whether nothing is under way, so that there is no answer to wait
    /// for.
    #[must_use]
    pub fn is_idle(&self) -> bool {
        self.running.is_empty()
    }

    /// Starts `request`, which is on `lane` if on any, by `perform`.
    fn start<F>(&mut self, lane: Option<T::Lane>, request: T, perform: impl FnOnce(T) -> F)
    where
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
    /// waited there for the setup it stops is never done: those are
    /// returned, for the caller to settle as asked by nobody.
    pub fn ask<F>(&mut self, request: T, perform: impl FnOnce(T) -> F) -> Vec<T>
    where
        F: Future<Output = A> + Send + 'static,
    {
        let Some(lane) = request.lane() else {
            self.start(None, request, perform);
            return Vec::new();
        };
        let (ended, request) = if request.is_stop() {
            self.lanes
                .preempt(lane.clone(), request, T::ends_with_its_setup)
        } else {
            (Vec::new(), self.lanes.enqueue(lane.clone(), request))
        };
        if let Some(request) = request {
            self.start(Some(lane), request, perform);
        }
        ended
    }

    /// Waits for the next answer, and starts by `perform` what waited
    /// behind it. None when nothing is under way.
    pub async fn answered<F>(&mut self, perform: impl Fn(T) -> F) -> Option<Answered<A, T>>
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
            let (mut stopped, mut passed) = (false, Vec::new());
            if let Some(lane) = was.lane {
                stopped = !was.request.is_stop() && self.lanes.is_preempted(&lane);
                let (over, next) = self.lanes.finish(&lane, T::is_carried_by);
                passed = over;
                if let Some(next) = next {
                    self.start(Some(lane), next, &perform);
                }
            }
            return Some(Answered {
                request: was.request,
                came,
                stopped,
                passed,
            });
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
            assert!(asking.ask(request, &perform).is_empty());
        }
        // The other profile's start doesn't wait for den's.
        assert_eq!(*asked.lock().unwrap(), [start.clone(), other.clone()]);
        let answered = asking.answered(&perform).await.unwrap();
        assert_eq!(
            (answered.came, answered.stopped),
            (Some(other.clone()), false)
        );

        // What waited for the setup is handed back, to be settled.
        let ended = asking.ask(stop.clone(), &perform);
        assert_eq!(ended, [select("den"), Request::Update("den".to_string())]);
        assert_eq!(
            *asked.lock().unwrap(),
            [start.clone(), other.clone(), stop.clone()]
        );
        let answered = asking.answered(&perform).await.unwrap();
        assert_eq!(
            (answered.came, answered.stopped),
            (Some(stop.clone()), false)
        );
        // The change waits for the start the stop went past.
        assert_eq!(asked.lock().unwrap().len(), 3);

        gate.notify_one();
        let answered = asking.answered(&perform).await.unwrap();
        assert_eq!(
            (answered.came, answered.stopped),
            (Some(start.clone()), true)
        );
        let answered = asking.answered(&perform).await.unwrap();
        assert_eq!((answered.came, answered.stopped), (Some(put("den")), false));
        assert_eq!(asking.answered(&perform).await, None);
        assert_eq!(
            *asked.lock().unwrap(),
            [start, other, stop, put("den")],
            "the update and the hand-over were for the setup stopped"
        );
    }

    /// With nothing asked there is nothing to wait for.
    #[tokio::test]
    async fn an_asking_with_nothing_under_way_answers_nothing() {
        let mut asking: Asking<Request> = Asking::default();
        let perform = |request: Request| async move { request };
        assert_eq!(asking.answered(perform).await, None);
    }

    /// What is asked on another lane, or on none, is asked at once,
    /// whatever waits on a profile's.
    #[tokio::test]
    async fn another_lane_s_request_and_one_with_no_lane_wait_for_nothing() {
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
            assert!(asking.ask(request, &perform).is_empty());
        }
        assert_eq!(*asked.lock().unwrap(), requests);
    }
}
