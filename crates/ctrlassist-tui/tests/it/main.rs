//! The terminal interface against a live daemon: keys in at one end,
//! and at the other what the daemon keeps and runs.

#![expect(
    clippy::unwrap_used,
    reason = "integration tests fail loudly by design; clippy's allow-*-in-tests keys don't reach helper fns under tests/"
)]

use std::convert::Infallible;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use crossterm::event::{Event, KeyCode, KeyEvent, KeyModifiers};
use ctrlassist::{DaemonClient, Phase};
use ctrlassist_daemon::{Daemon, Paths};
use ctrlassist_test::{FakePad, RumblePad, can_make_pads};
use futures_util::stream;
use ratatui::Terminal;
use ratatui::backend::{Backend, ClearType, TestBackend, WindowSize};
use ratatui::buffer::Cell;
use ratatui::layout::{Position, Size};
use tempfile::TempDir;
use tokio::sync::mpsc;
use tokio::task::JoinHandle;

/// How long a case waits for the daemon to show what a key asked for.
const CONVERGE: Duration = Duration::from_secs(20);

/// A socket path short enough for the kernel's limit.
fn socket() -> (TempDir, PathBuf) {
    let dir = tempfile::Builder::new()
        .prefix("ca")
        .tempdir_in("/tmp")
        .unwrap();
    let socket = dir.path().join("zenoh.sock");
    (dir, socket)
}

async fn eventually(what: &str, mut check: impl FnMut() -> bool) {
    let deadline = tokio::time::Instant::now() + CONVERGE;
    while !check() {
        assert!(tokio::time::Instant::now() < deadline, "{what}");
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
}

async fn start_daemon(socket: &Path) -> Daemon {
    let (input, reports) = Daemon::input_thread().unwrap();
    let paths = Paths {
        socket: socket.to_path_buf(),
        state: socket.with_file_name("state"),
        config: socket.with_file_name("config"),
        hider: socket.with_file_name("hider.sock"),
        test_pads: true,
        // Steam's, if a test puts one there; never the user's own.
        steam: vec![socket.with_file_name("config.vdf")],
        audio: Err("none in a test".to_string()),
    };
    Daemon::start(&paths, input, reports).await.unwrap()
}

/// A client whose mirror holds all the daemon has published.
async fn hydrated(socket: &Path) -> DaemonClient {
    let client = DaemonClient::connect(socket).unwrap();
    eventually("the client never hydrated", || client.is_hydrated()).await;
    client
}

/// A terminal the test can look at while the interface draws on it.
#[derive(Clone)]
struct Shared(Arc<Mutex<TestBackend>>);

impl Shared {
    fn screen(&self) -> Vec<String> {
        let backend = self.0.lock().unwrap();
        let buffer = backend.buffer();
        (0..buffer.area.height)
            .map(|y| {
                (0..buffer.area.width)
                    .map(|x| buffer[(x, y)].symbol())
                    .collect()
            })
            .collect()
    }
}

impl Backend for Shared {
    type Error = Infallible;

    fn draw<'a, I>(&mut self, content: I) -> Result<(), Infallible>
    where
        I: Iterator<Item = (u16, u16, &'a Cell)>,
    {
        self.0.lock().unwrap().draw(content)
    }

    fn hide_cursor(&mut self) -> Result<(), Infallible> {
        self.0.lock().unwrap().hide_cursor()
    }

    fn show_cursor(&mut self) -> Result<(), Infallible> {
        self.0.lock().unwrap().show_cursor()
    }

    fn get_cursor_position(&mut self) -> Result<Position, Infallible> {
        self.0.lock().unwrap().get_cursor_position()
    }

    fn set_cursor_position<P: Into<Position>>(&mut self, position: P) -> Result<(), Infallible> {
        self.0.lock().unwrap().set_cursor_position(position)
    }

    fn clear(&mut self) -> Result<(), Infallible> {
        self.0.lock().unwrap().clear()
    }

    fn clear_region(&mut self, clear_type: ClearType) -> Result<(), Infallible> {
        self.0.lock().unwrap().clear_region(clear_type)
    }

    fn size(&self) -> Result<Size, Infallible> {
        self.0.lock().unwrap().size()
    }

    fn window_size(&mut self) -> Result<WindowSize, Infallible> {
        self.0.lock().unwrap().window_size()
    }

    fn flush(&mut self) -> Result<(), Infallible> {
        self.0.lock().unwrap().flush()
    }
}

/// The interface running on a terminal of its own, with the keys to it.
struct Driven {
    keys: mpsc::UnboundedSender<Event>,
    terminal: Shared,
    run: JoinHandle<()>,
}

impl Driven {
    /// Opens the interface on the daemon at `socket`.
    async fn open(socket: &Path) -> Self {
        Self::on(DaemonClient::connect(socket).unwrap())
    }

    /// Opens the interface on `daemon`.
    fn on(daemon: DaemonClient) -> Self {
        let (keys, typed) = mpsc::unbounded_channel();
        let typed = Box::pin(stream::unfold(typed, |mut typed| async {
            typed.recv().await.map(|event| (Ok(event), typed))
        }));
        let terminal = Shared(Arc::new(Mutex::new(TestBackend::new(100, 30))));
        let mut drawn_on = Terminal::new(terminal.clone()).unwrap();
        let run = tokio::spawn(async move {
            ctrlassist_tui::follow(&mut drawn_on, daemon, typed)
                .await
                .unwrap();
        });
        Self {
            keys,
            terminal,
            run,
        }
    }

    fn press(&self, code: KeyCode) {
        self.keys
            .send(Event::Key(KeyEvent::new(code, KeyModifiers::NONE)))
            .unwrap();
    }

    fn type_text(&self, text: &str) {
        for typed in text.chars() {
            self.press(KeyCode::Char(typed));
        }
    }

    /// Waits until some line of the screen has `text`.
    async fn shows(&self, text: &str) {
        let deadline = tokio::time::Instant::now() + CONVERGE;
        while !self
            .terminal
            .screen()
            .iter()
            .any(|line| line.contains(text))
        {
            assert!(
                tokio::time::Instant::now() < deadline,
                "never drew {text:?}:\n{}",
                self.terminal.screen().join("\n")
            );
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
    }

    /// Leaves with `q`.
    async fn leave(self) {
        self.press(KeyCode::Char('q'));
        tokio::time::timeout(CONVERGE, self.run)
            .await
            .expect("the interface never left")
            .unwrap();
    }
}

/// Opened with no daemon, it says it is looking for one until its
/// client's connection has found nobody on the socket, and that the daemon
/// isn't running only from then: no event comes with that answer, so it
/// draws again for it. A daemon that starts after is shown as it comes.
#[tokio::test(flavor = "multi_thread")]
async fn with_no_daemon_it_looks_first_and_says_it_isnt_running_once_known() {
    let (_dir, socket) = socket();
    let client = DaemonClient::connect(&socket).unwrap();
    let tui = Driven::on(client.clone());
    tokio::time::timeout(CONVERGE, async {
        loop {
            // The screen before the client: a screen drawn as away was
            // drawn once the presence was known, and known stays known.
            let screen = tui.terminal.screen().join("\n");
            let known = client.is_presence_known();
            let away = screen.contains("daemon ○ not running");
            assert!(known || !away, "away before nobody was found:\n{screen}");
            if away {
                assert!(screen.contains("The daemon isn't running."), "{screen}");
                return;
            }
            if screen.contains("daemon ○") {
                assert!(screen.contains("Looking for the daemon…"), "{screen}");
            }
            tokio::task::yield_now().await;
        }
    })
    .await
    .expect("it never said the daemon isn't running");

    let daemon = start_daemon(&socket).await;
    tui.shows("daemon ●").await;
    tui.shows("default").await;
    tui.leave().await;
    daemon.stop().await;
}

#[tokio::test(flavor = "multi_thread")]
async fn a_profile_is_made_changed_and_deleted_from_the_keys() {
    let (_dir, socket) = socket();
    let daemon = start_daemon(&socket).await;
    let client = hydrated(&socket).await;
    let tui = Driven::open(&socket).await;
    // It opens on the profiles, the one the daemon always keeps there.
    tui.shows("default").await;
    tui.shows("daemon ●").await;

    // A new profile, named, is kept as not set up, and the cursor is
    // on it.
    tui.type_text("nden");
    tui.shows("│den▏").await;
    tui.press(KeyCode::Enter);
    tui.shows("│› ○ den").await;
    tui.shows(" den ○ Not set up ").await;
    assert!(
        client
            .profile("den")
            .unwrap()
            .is_some_and(|profile| !profile.unset.is_empty())
    );
    // Starting it says why not, and asks for nothing.
    tui.press(KeyCode::Char('s'));
    tui.shows("✗ den can't start yet: choose").await;

    // Its mode is picked from the served choices, and kept at once:
    // the first field under the start row, and the second choice. The
    // fields are served apart from the daemon's state, and the rows are
    // counted, so they are waited for first.
    tui.shows("Mode         Priority").await;
    tui.press(KeyCode::Right);
    tui.press(KeyCode::Down);
    tui.shows("│› Mode         Priority").await;
    tui.press(KeyCode::Enter);
    tui.shows("Two pads as one. Sticks and triggers blend.")
        .await;
    tui.press(KeyCode::Down);
    tui.press(KeyCode::Enter);
    // Shown as picked at once, and kept by the daemon after.
    tui.shows("│› Mode         Average").await;
    eventually("the pick was never kept", || {
        client
            .profile("den")
            .unwrap()
            .is_some_and(|profile| profile.toml.contains("mode = \"average\""))
    })
    .await;

    // Deleted from its last row, after a yes.
    for _ in 0..40 {
        tui.press(KeyCode::Down);
    }
    tui.shows("│› Delete…").await;
    tui.press(KeyCode::Enter);
    tui.shows("Delete the profile den?").await;
    tui.press(KeyCode::Char('y'));
    tui.shows("deleted den").await;
    eventually("the profile was never deleted", || {
        client.profile("den").unwrap().is_none()
    })
    .await;

    tui.leave().await;
    daemon.stop().await;
}

/// A pad picked for a part of a profile is identified once the profile
/// is kept: it buzzes, so the pick can be checked against the pad in
/// hand.
#[tokio::test(flavor = "multi_thread")]
async fn a_pad_picked_for_a_part_is_identified() {
    const TEST: &str = "a_pad_picked_for_a_part_is_identified";
    if !can_make_pads(TEST) {
        return;
    }
    let picked = RumblePad::new("Tui Picked", 0x1209, 0x9503).unwrap();
    let (_dir, socket) = socket();
    let daemon = start_daemon(&socket).await;
    let client = hydrated(&socket).await;
    // Named to be the first listed, where the cursor starts.
    client
        .put_profile("couch", "mode = \"priority\"\n")
        .await
        .unwrap();
    eventually("the daemon never listed the fake", || {
        client
            .list_pads()
            .is_ok_and(|pads| pads.iter().any(|pad| pad.name == "Tui Picked"))
    })
    .await;
    let tui = Driven::open(&socket).await;
    // The default profile is listed first, and under the cursor.
    tui.shows("│  ○ couch").await;
    tui.press(KeyCode::Down);
    tui.shows("│› ○ couch").await;
    // The detail's rows are counted below, so its settings are waited
    // for: the daemon serves them apart from its state, and the cursor
    // moved before they come stays on the row it was moved to, then a
    // row below them.
    tui.shows("Primary      — choose —").await;

    // Its primary, the field under its mode, takes the fake: the list
    // has this machine's own pads too, so the cursor is walked to it.
    tui.press(KeyCode::Right);
    tui.press(KeyCode::Down);
    tui.press(KeyCode::Down);
    tui.shows("│› Primary").await;
    tui.press(KeyCode::Enter);
    tui.shows("Tui Picked").await;
    // The list's row under the cursor: the one marked in a box of its
    // own, clear of the panes' edges, which mark their rows the same.
    let under_cursor = || {
        tui.terminal.screen().into_iter().find_map(|line| {
            let at = line.rfind("│› ")?;
            line[..at].ends_with(' ').then(|| line[at..].to_string())
        })
    };
    eventually("the list of pads never opened", || under_cursor().is_some()).await;
    loop {
        let on = under_cursor().expect("the list stays open until a pick");
        if on.contains("Tui Picked") {
            break;
        }
        tui.press(KeyCode::Down);
        eventually("the fake was never under the cursor", || {
            under_cursor().is_some_and(|now| now != on)
        })
        .await;
    }
    assert!(picked.motors().is_empty());
    tui.press(KeyCode::Enter);
    tui.shows("Primary      Tui Picked").await;
    eventually("the pad picked never buzzed", || {
        picked.motors().iter().any(|motors| *motors != (0, 0))
    })
    .await;

    tui.leave().await;
    daemon.stop().await;
}

#[tokio::test(flavor = "multi_thread")]
async fn a_profile_is_started_and_stopped_from_the_keys() {
    const TEST: &str = "a_profile_is_started_and_stopped_from_the_keys";
    if !can_make_pads(TEST) {
        return;
    }
    let _primary = FakePad::new("Tui Primary", 0x1209, 0x9501).unwrap();
    let _assist = FakePad::new("Tui Assist", 0x1209, 0x9502).unwrap();
    let (_dir, socket) = socket();
    let daemon = start_daemon(&socket).await;
    let client = hydrated(&socket).await;
    // Named to be the first listed, where the cursor starts.
    client
        .put_profile(
            "couch",
            "mode = \"priority\"\nprimary = \"model:1209:9501\"\nassist = \"model:1209:9502\"\n",
        )
        .await
        .unwrap();
    let tui = Driven::open(&socket).await;
    // The default profile is listed first, and under the cursor.
    tui.shows("│    couch").await;
    tui.press(KeyCode::Down);
    tui.shows("│›   couch").await;

    tui.press(KeyCode::Char('s'));
    tui.shows("│› ▶ couch").await;
    tui.shows(" couch ▶ Running ").await;
    tui.shows("primary      Tui Primary").await;
    assert!(
        client
            .setup("couch")
            .unwrap()
            .is_some_and(|setup| setup.phase == Phase::Running)
    );
    // Its pads are listed as its own on the other page, with its
    // virtual pad.
    tui.press(KeyCode::Tab);
    tui.shows("◆ couch / virtual").await;
    tui.press(KeyCode::Tab);

    // Stopping asks first.
    tui.press(KeyCode::Char('s'));
    tui.shows("Stop couch?").await;
    tui.press(KeyCode::Char('y'));
    tui.shows("│›   couch").await;
    eventually("the setup never stopped", || {
        client.setup("couch").unwrap().is_none()
    })
    .await;

    tui.leave().await;
    daemon.stop().await;
}
