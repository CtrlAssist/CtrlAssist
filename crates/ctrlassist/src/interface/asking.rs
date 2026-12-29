//! The one asking of the daemon, in turn: what is asked of one profile,
//! of the setup running it, or of one pad waits for what was asked of it
//! before, and for nothing else, so that an answer that takes long holds
//! up nothing but what has to come after it. A stop waits for nothing: a
//! start may not answer until it is stopped.
//!
//! Who asks says how each request's work is run ([`Spawn`]): as a task
//! of tokio's ([`TokioTasks`]) where there is a runtime of tokio's,
//! which is what [`Asking::new`] has, and some other way where there is
//! none, as in a browser. The turns are the same either way.

use std::collections::BTreeMap;
use std::future::Future;
use std::pin::Pin;
use std::task::{Context, Poll};

use futures_util::StreamExt;
use futures_util::stream::FuturesUnordered;
use tokio::task::JoinHandle;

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

    /// A second lane it waits its turn on as well, for one that is of
    /// two things at once, as a rename is of the name a profile has and
    /// of the name it gets: it is begun once its turn has come on both,
    /// and what is asked on either after it waits for it. None for any
    /// other, and none without a first.
    fn second_lane(&self) -> Option<Self::Lane> {
        None
    }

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

    fn second_lane(&self) -> Option<Lane> {
        Self::second_lane(self)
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

/// How an asking has a request's work run, beside whatever else is
/// under way.
pub trait Spawn<A, F: Future<Output = A>> {
    /// The work under way. It answers with what the work came to, or
    /// with nothing if the work ended early, as by a panic. Dropping it
    /// gives the work up.
    type Running: Future<Output = Option<A>> + Unpin;

    /// Starts `work`, which goes on whether or not the asking is
    /// waited on.
    fn spawn(&self, work: F) -> Self::Running;
}

/// Runs each request's work as a task of tokio's: beside the task that
/// asks, on whichever of the runtime's threads is free, and with a
/// panic in one kept to that one.
#[derive(Clone, Copy, Debug, Default)]
pub struct TokioTasks;

/// One request's work, run as a task of tokio's.
#[derive(Debug)]
#[must_use = "dropping it gives up the work it runs"]
pub struct TokioTask<A>(JoinHandle<A>);

impl<A> Future for TokioTask<A> {
    type Output = Option<A>;

    fn poll(mut self: Pin<&mut Self>, context: &mut Context<'_>) -> Poll<Self::Output> {
        // A task that panicked, or was given up, came to nothing.
        Pin::new(&mut self.0).poll(context).map(Result::ok)
    }
}

impl<A> Drop for TokioTask<A> {
    fn drop(&mut self) {
        self.0.abort();
    }
}

impl<A, F> Spawn<A, F> for TokioTasks
where
    A: Send + 'static,
    F: Future<Output = A> + Send + 'static,
{
    type Running = TokioTask<A>;

    fn spawn(&self, work: F) -> TokioTask<A> {
        TokioTask(tokio::spawn(work))
    }
}

/// One request's work under way, with the number the asking knows it
/// by.
#[derive(Debug)]
struct Numbered<R> {
    number: u64,
    running: R,
}

impl<A, R: Future<Output = Option<A>> + Unpin> Future for Numbered<R> {
    type Output = (u64, Option<A>);

    fn poll(mut self: Pin<&mut Self>, context: &mut Context<'_>) -> Poll<Self::Output> {
        let number = self.number;
        Pin::new(&mut self.running)
            .poll(context)
            .map(|came| (number, came))
    }
}

/// One request asked, with where it waits or is under way.
#[derive(Debug)]
struct Asked<T: InTurn> {
    /// Its lanes: none, one, or two.
    lanes: Vec<T::Lane>,
    /// On how many of them its turn has come. It is begun when that is
    /// all of them.
    turns: usize,
    /// The request.
    request: T,
}

impl<T: InTurn> Asked<T> {
    /// Whether it waits on one lane and no more: only such a one is
    /// ended by a stop or passed over for a later one, either of which
    /// takes it off its lane, and one on two lanes would be left on the
    /// other.
    fn is_on_one_lane(&self) -> bool {
        self.lanes.len() == 1
    }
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
pub struct Asking<A, T: InTurn = Request, S = TokioTasks, R = TokioTask<A>> {
    /// Each lane's requests, by their numbers, in the order asked.
    lanes: Lanes<T::Lane, u64>,
    /// How each request's work is run.
    spawn: S,
    running: FuturesUnordered<Numbered<R>>,
    /// The requests waiting their turn, by their numbers.
    waiting: BTreeMap<u64, Asked<T>>,
    /// The requests under way, by their numbers.
    on: BTreeMap<u64, Asked<T>>,
    /// The number the next request asked is known by.
    next: u64,
    answer: std::marker::PhantomData<fn() -> A>,
}

impl<A: Send + 'static, T: InTurn> Default for Asking<A, T> {
    fn default() -> Self {
        Self::new()
    }
}

impl<A: Send + 'static, T: InTurn> Asking<A, T> {
    /// An asking with nothing under way, whose work is run as tasks of
    /// tokio's.
    #[must_use]
    pub fn new() -> Self {
        Self::with_spawn(TokioTasks)
    }
}

impl<A, T: InTurn, S, R> Asking<A, T, S, R>
where
    R: Future<Output = Option<A>> + Unpin,
{
    /// An asking with nothing under way, whose work is run as `spawn`
    /// runs it.
    #[must_use]
    pub fn with_spawn(spawn: S) -> Self {
        Self {
            lanes: Lanes::default(),
            spawn,
            running: FuturesUnordered::new(),
            waiting: BTreeMap::new(),
            on: BTreeMap::new(),
            next: 0,
            answer: std::marker::PhantomData,
        }
    }

    /// Whether nothing is under way, so that there is no answer to wait
    /// for.
    #[must_use]
    pub fn is_idle(&self) -> bool {
        self.running.is_empty()
    }

    /// Notes that the turn of the request `number` has come on one more
    /// of its lanes, and begins it by `perform` once that is all of
    /// them.
    fn turn<F>(&mut self, number: u64, perform: impl FnOnce(T) -> F)
    where
        F: Future<Output = A>,
        S: Spawn<A, F, Running = R>,
    {
        let Some(asked) = self.waiting.get_mut(&number) else {
            return;
        };
        asked.turns += 1;
        if asked.turns < asked.lanes.len() {
            return;
        }
        if let Some(asked) = self.waiting.remove(&number) {
            self.start(number, asked, perform);
        }
    }

    /// Begins the request `number` by `perform`.
    fn start<F>(&mut self, number: u64, asked: Asked<T>, perform: impl FnOnce(T) -> F)
    where
        F: Future<Output = A>,
        S: Spawn<A, F, Running = R>,
    {
        let running = self.spawn.spawn(perform(asked.request.clone()));
        self.running.push(Numbered { number, running });
        self.on.insert(number, asked);
    }

    /// Takes `request` up, done by `perform`: at once if it has no lane,
    /// and otherwise after what was asked on its lane before it, beside
    /// what is under way on the others. One with [a second
    /// lane](InTurn::second_lane) waits its turn on both, and holds both
    /// until it is answered. A stop is the exception: it is done at
    /// once, beside what is under way on its lane, and what waited there
    /// for the setup it stops is never done: those are returned, for the
    /// caller to settle as asked by nobody.
    pub fn ask<F>(&mut self, request: T, perform: impl FnOnce(T) -> F) -> Vec<T>
    where
        F: Future<Output = A>,
        S: Spawn<A, F, Running = R>,
    {
        let number = self.next;
        self.next += 1;
        let lanes: Vec<T::Lane> = request
            .lane()
            .into_iter()
            .chain(request.lane().and(request.second_lane()))
            .collect();
        let asked = Asked {
            lanes: lanes.clone(),
            turns: 0,
            request,
        };
        let Some(first) = lanes.first() else {
            self.start(number, asked, perform);
            return Vec::new();
        };
        // A stop goes past what is under way on its one lane.
        if asked.request.is_stop() && asked.is_on_one_lane() {
            let waiting = &self.waiting;
            let (ended, now) = self.lanes.preempt(first.clone(), number, |waited| {
                waiting.get(waited).is_some_and(|waited| {
                    waited.is_on_one_lane() && waited.request.ends_with_its_setup()
                })
            });
            let ended = ended
                .into_iter()
                .filter_map(|ended| self.waiting.remove(&ended))
                .map(|ended| ended.request)
                .collect();
            self.waiting.insert(number, asked);
            if now.is_some() {
                self.turn(number, perform);
            }
            return ended;
        }
        // Put on every lane of its own before any turn is taken, so
        // that what is asked after it waits behind it on each.
        self.waiting.insert(number, asked);
        let turns = lanes
            .into_iter()
            .filter(|lane| self.lanes.enqueue(lane.clone(), number).is_some())
            .count();
        if let Some(asked) = self.waiting.get_mut(&number) {
            // All but the last, which `turn` counts as it begins it.
            asked.turns = turns.saturating_sub(1);
        }
        if turns > 0 {
            self.turn(number, perform);
        }
        Vec::new()
    }

    /// Waits for the next answer, and starts by `perform` what waited
    /// behind it. None when nothing is under way.
    pub async fn answered<F>(&mut self, perform: impl Fn(T) -> F) -> Option<Answered<A, T>>
    where
        F: Future<Output = A>,
        S: Spawn<A, F, Running = R>,
    {
        loop {
            // One that ended early still gives its lanes up.
            let (number, came) = self.running.next().await?;
            let Some(was) = self.on.remove(&number) else {
                continue;
            };
            let (mut stopped, mut passed) = (false, Vec::new());
            for lane in &was.lanes {
                stopped |= !was.request.is_stop() && self.lanes.is_preempted(lane);
                let waiting = &self.waiting;
                let (over, next) = self.lanes.finish(lane, |waited, after| {
                    match (waiting.get(waited), waiting.get(after)) {
                        (Some(waited), Some(after)) => {
                            waited.is_on_one_lane()
                                && after.is_on_one_lane()
                                && waited.request.is_carried_by(&after.request)
                        }
                        _ => false,
                    }
                });
                passed.extend(
                    over.into_iter()
                        .filter_map(|over| self.waiting.remove(&over))
                        .map(|over| over.request),
                );
                if let Some(next) = next {
                    self.turn(next, &perform);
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

    /// Runs each request's work where the asking is waited on, and
    /// nowhere else: what a place with no runtime of tokio's can do.
    struct Inline;

    impl<A, F: Future<Output = A> + 'static> Spawn<A, F> for Inline {
        type Running = Pin<Box<dyn Future<Output = Option<A>>>>;

        fn spawn(&self, work: F) -> Self::Running {
            Box::pin(async move { Some(work.await) })
        }
    }

    /// The turns need no runtime of tokio's: with its work run some
    /// other way, an asking takes its requests in the same order, and
    /// its work needn't be fit to send between threads.
    #[test]
    fn an_asking_whose_work_is_run_another_way_takes_the_same_turns() {
        use futures_util::FutureExt;

        let asked = std::rc::Rc::new(std::cell::RefCell::new(Vec::new()));
        let perform = |request: Request| {
            let asked = std::rc::Rc::clone(&asked);
            async move {
                asked.borrow_mut().push(request.clone());
                request
            }
        };
        let mut asking = Asking::with_spawn(Inline);
        let (first, second) = (put("den"), select("den"));
        assert!(asking.ask(first.clone(), perform).is_empty());
        assert!(asking.ask(second.clone(), perform).is_empty());
        assert!(!asking.is_idle());
        // Nothing is waited for but the work itself, which is ready.
        let answered = asking.answered(perform).now_or_never().flatten().unwrap();
        assert_eq!(answered.came, Some(first.clone()));
        assert_eq!(
            asked.borrow().as_slice(),
            std::slice::from_ref(&first),
            "the second waits"
        );
        let answered = asking.answered(perform).now_or_never().flatten().unwrap();
        assert_eq!(answered.came, Some(second.clone()));
        assert_eq!(*asked.borrow(), [first, second]);
        assert!(asking.is_idle());
        assert_eq!(asking.answered(perform).now_or_never(), Some(None));
    }

    /// Work that panics takes nothing else with it: its request is
    /// answered with nothing, and what waited behind it has its turn.
    #[tokio::test]
    async fn work_that_panics_is_answered_with_nothing_and_gives_its_lane_up() {
        let perform = |request: Request| async move {
            assert!(request != put("den"), "the work of den's change panics");
            request
        };
        let mut asking = Asking::new();
        assert!(asking.ask(put("den"), perform).is_empty());
        assert!(asking.ask(select("den"), perform).is_empty());
        let first = asking.answered(perform).await.unwrap();
        assert_eq!((first.request, first.came), (put("den"), None));
        let second = asking.answered(perform).await.unwrap();
        assert_eq!(second.came, Some(select("den")));
        assert!(asking.is_idle());
    }

    /// A daemon that notes each request as it is asked and answers with
    /// the request itself: at once, but for den's start, which waits to
    /// be let go.
    fn daemon(
        asked: &Arc<Mutex<Vec<Request>>>,
        gate: &Arc<Notify>,
    ) -> impl Fn(Request) -> Pin<Box<dyn Future<Output = Request> + Send>> {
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
        for request in [start.clone(), put("den"), select("den"), other.clone()] {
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
        assert_eq!(ended, [select("den")]);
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

    fn rename(from: &str, to: &str) -> Request {
        Request::Rename {
            from: from.to_string(),
            to: to.to_string(),
            toml: String::new(),
        }
    }

    /// A rename is of two profiles: it waits for what was asked of the
    /// name the profile has, and what is asked of the name it gets
    /// waits for it, though nothing else was ever asked of that name. A
    /// change to the new name asked while the rename waits would
    /// otherwise reach the daemon first, and be written over by the
    /// rename's older text.
    #[tokio::test]
    async fn a_rename_waits_on_both_names_and_holds_both_until_it_is_answered() {
        let asked = Arc::new(Mutex::new(Vec::new()));
        let gate = Arc::new(Notify::new());
        let perform = daemon(&asked, &gate);
        let start = Request::Start("den".to_string());
        let moved = rename("den", "couch");
        let mut asking = Asking::new();
        // The start holds den's lane until it is let go.
        for request in [start.clone(), moved.clone(), put("couch"), put("loft")] {
            assert!(asking.ask(request, &perform).is_empty());
        }
        // Only what the rename has no part in is asked beside the start.
        assert_eq!(*asked.lock().unwrap(), [start.clone(), put("loft")]);
        assert_eq!(
            asking.answered(&perform).await.unwrap().came,
            Some(put("loft"))
        );

        gate.notify_one();
        assert_eq!(
            asking.answered(&perform).await.unwrap().came,
            Some(start.clone())
        );
        // The rename, and only then the change to the new name.
        assert_eq!(
            *asked.lock().unwrap(),
            [start.clone(), put("loft"), moved.clone()]
        );
        assert_eq!(
            asking.answered(&perform).await.unwrap().came,
            Some(moved.clone())
        );
        assert_eq!(
            asking.answered(&perform).await.unwrap().came,
            Some(put("couch"))
        );
        assert_eq!(asking.answered(&perform).await, None);
        assert_eq!(
            *asked.lock().unwrap(),
            [start, put("loft"), moved, put("couch")]
        );
    }

    /// Two renames that cross, each to the name the other is from, are
    /// done in the order asked: each is put on both lanes as it is
    /// asked, so neither can hold one lane while the other holds the
    /// other.
    #[tokio::test]
    async fn renames_that_cross_are_done_in_the_order_asked() {
        let asked = Arc::new(Mutex::new(Vec::new()));
        let gate = Arc::new(Notify::new());
        let perform = daemon(&asked, &gate);
        let start = Request::Start("den".to_string());
        let (there, back) = (rename("den", "couch"), rename("couch", "den"));
        let mut asking = Asking::new();
        for request in [start.clone(), there.clone(), back.clone()] {
            assert!(asking.ask(request, &perform).is_empty());
        }
        assert_eq!(*asked.lock().unwrap(), std::slice::from_ref(&start));
        gate.notify_one();
        for request in [start.clone(), there.clone(), back.clone()] {
            assert_eq!(asking.answered(&perform).await.unwrap().came, Some(request));
        }
        assert_eq!(asking.answered(&perform).await, None);
        assert_eq!(*asked.lock().unwrap(), [start, there, back]);
    }

    /// A stop goes past a rename as past anything, and a rename isn't
    /// ended by it or passed over for a change asked after it: it is of
    /// the profile, whatever runs, and on two lanes.
    #[tokio::test]
    async fn a_stop_goes_past_a_rename_and_ends_nothing_of_it() {
        let asked = Arc::new(Mutex::new(Vec::new()));
        let gate = Arc::new(Notify::new());
        let perform = daemon(&asked, &gate);
        let start = Request::Start("den".to_string());
        let stop = Request::Stop("den".to_string());
        let moved = rename("den", "couch");
        let mut asking = Asking::new();
        for request in [start.clone(), moved.clone(), put("den")] {
            assert!(asking.ask(request, &perform).is_empty());
        }
        assert!(asking.ask(stop.clone(), &perform).is_empty());
        assert_eq!(*asked.lock().unwrap(), [start.clone(), stop.clone()]);
        assert_eq!(
            asking.answered(&perform).await.unwrap().came,
            Some(stop.clone())
        );
        gate.notify_one();
        let answered = asking.answered(&perform).await.unwrap();
        assert_eq!(
            (answered.came, answered.stopped),
            (Some(start.clone()), true)
        );
        let answered = asking.answered(&perform).await.unwrap();
        assert_eq!(answered.came, Some(moved.clone()));
        assert!(answered.passed.is_empty());
        assert_eq!(
            asking.answered(&perform).await.unwrap().came,
            Some(put("den"))
        );
        assert_eq!(*asked.lock().unwrap(), [start, stop, moved, put("den")]);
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
            Request::Identify("address:0a:1b:2c:3d:4e:14".to_string()),
            Request::Reload,
        ];
        for request in requests.clone() {
            assert!(asking.ask(request, &perform).is_empty());
        }
        assert_eq!(*asked.lock().unwrap(), requests);
    }
}
