//! The `ctrlassist` binary against a daemon on a temporary socket.

#![expect(clippy::unwrap_used, reason = "tests fail loudly")]

mod fake;

use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};
use std::time::Instant;

use fake::{FakeDaemon, HOSTILE};

use ctrlassist_daemon::{Daemon, Paths};
use ctrlassist_protocol::VERSION;
use tempfile::TempDir;

fn socket() -> (TempDir, PathBuf) {
    let dir = tempfile::Builder::new()
        .prefix("ca")
        .tempdir_in("/tmp")
        .unwrap();
    let socket = dir.path().join("zenoh.sock");
    (dir, socket)
}

async fn start(socket: &Path) -> Daemon {
    let (input, reports) = Daemon::input_thread().unwrap();
    let paths = Paths {
        socket: socket.to_path_buf(),
        state: socket.with_file_name("state"),
        config: socket.with_file_name("config"),
        hider: socket.with_file_name("hider.sock"),
        test_pads: true,
        steam: Vec::new(),
        audio: Err("none in a test".to_string()),
    };
    Daemon::start(&paths, input, reports).await.unwrap()
}

/// Runs the built `ctrlassist` binary.
fn ctrlassist(socket: &Path, arguments: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_ctrlassist"))
        .arg("--socket")
        .arg(socket)
        .args(arguments)
        .output()
        .unwrap()
}

fn text(bytes: &[u8]) -> String {
    String::from_utf8_lossy(bytes).into_owned()
}

/// Runs the built `ctrlassist` binary as [`ctrlassist`] does, failing the
/// test rather than hanging it if the command doesn't end.
fn ctrlassist_ending(socket: &Path, arguments: &[&str]) -> Output {
    let mut child = Command::new(env!("CARGO_BIN_EXE_ctrlassist"))
        .arg("--socket")
        .arg(socket)
        .args(arguments)
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    let deadline = Instant::now() + std::time::Duration::from_secs(30);
    while child.try_wait().unwrap().is_none() {
        let late = Instant::now() > deadline;
        if late {
            let _ = child.kill();
        }
        assert!(!late, "`ctrlassist {}` never ended", arguments.join(" "));
        std::thread::sleep(std::time::Duration::from_millis(50));
    }
    child.wait_with_output().unwrap()
}

#[tokio::test(flavor = "multi_thread")]
async fn status_reports_a_running_daemon_and_its_version() {
    let (_dir, socket) = socket();
    let daemon = start(&socket).await;

    let plain = ctrlassist(&socket, &["status"]);
    assert!(plain.status.success(), "{}", text(&plain.stderr));
    let said = text(&plain.stdout);
    assert!(
        said.contains(&format!("daemon alive at {}", socket.display())),
        "{said}"
    );
    assert!(
        said.contains(&format!(
            "daemon version: {VERSION} (this command: {VERSION})"
        )),
        "{said}"
    );

    let json = ctrlassist(&socket, &["status", "--json"]);
    assert!(json.status.success(), "{}", text(&json.stderr));
    let found: serde_json::Value = serde_json::from_slice(&json.stdout).unwrap();
    assert_eq!(found["alive"], true);
    assert!(found["reason"].is_null());
    assert_eq!(found["version"], VERSION);
    assert_eq!(found["compatible"], true);
    assert_eq!(
        found["audio"],
        serde_json::json!({"state": "off", "reason": "none in a test"})
    );
    assert_eq!(found["socket"], socket.to_str().unwrap());

    daemon.stop().await;
}

/// `status` lists the clients that say they are there: none in so many
/// words, then each kind with its version and how many where several
/// are alike, and each one of them as JSON.
#[tokio::test(flavor = "multi_thread")]
async fn status_lists_the_clients_connected_to_the_daemon() {
    let (_dir, socket) = socket();
    let daemon = start(&socket).await;
    let alone = text(&ctrlassist(&socket, &["status"]).stdout);
    assert!(alone.contains("clients: none"), "{alone}");
    let json = ctrlassist(&socket, &["status", "--json"]);
    let found: serde_json::Value = serde_json::from_slice(&json.stdout).unwrap();
    assert_eq!(found["clients"], serde_json::json!([]));

    // A window and two terminal interfaces say they are there.
    let clients = [
        ctrlassist::ClientKind::Gui,
        ctrlassist::ClientKind::Tui,
        ctrlassist::ClientKind::Tui,
    ];
    let mut there = Vec::new();
    for kind in clients {
        let client = ctrlassist::DaemonClient::connect(&socket).unwrap();
        there.push((client.announce(kind), client));
    }
    let wanted = format!("clients: gui {VERSION}, tui {VERSION} (2)");
    let deadline = Instant::now() + std::time::Duration::from_secs(20);
    loop {
        let said = text(&ctrlassist(&socket, &["status"]).stdout);
        if said.contains(&wanted) {
            break;
        }
        assert!(Instant::now() < deadline, "{said}");
        tokio::time::sleep(std::time::Duration::from_millis(50)).await;
    }
    let json = ctrlassist(&socket, &["status", "--json"]);
    let found: serde_json::Value = serde_json::from_slice(&json.stdout).unwrap();
    let kinds: Vec<&str> = found["clients"]
        .as_array()
        .unwrap()
        .iter()
        .map(|client| {
            assert_eq!(client["version"], VERSION);
            assert!(client["instance"].is_string());
            client["kind"].as_str().unwrap()
        })
        .collect();
    assert_eq!(kinds, ["gui", "tui", "tui"]);

    daemon.stop().await;
}

/// Checks that `diagnostics` prints the bundle of a running daemon:
/// nothing wrong with the daemon, its version and state, its report of
/// its host beside this command's own, and no client listed, a command
/// announcing nothing.
#[tokio::test(flavor = "multi_thread")]
async fn diagnostics_prints_the_bundle_of_a_running_daemon() {
    let (_dir, socket) = socket();
    let daemon = start(&socket).await;
    let printed = ctrlassist_ending(&socket, &["diagnostics"]);
    assert!(printed.status.success(), "{}", text(&printed.stderr));
    let bundle: serde_json::Value = serde_json::from_slice(&printed.stdout).unwrap();
    assert_eq!(bundle["schema_version"], 2);
    assert_eq!(bundle["made_by"]["client"], "cli");
    assert_eq!(bundle["made_by"]["version"], VERSION);
    assert!(bundle["daemon_problem"].is_null(), "{bundle}");
    assert_eq!(
        bundle["parts"]["daemon"],
        serde_json::json!({ "version": VERSION, "state": "running" })
    );
    assert_eq!(bundle["parts"]["clients"], serde_json::json!([]));
    assert_eq!(bundle["daemon"]["version"], VERSION);
    assert!(bundle["hosts"]["daemon"]["kernel"].is_string(), "{bundle}");
    assert_eq!(
        bundle["hosts"]["daemon"]["kernel"],
        bundle["hosts"]["client"]["kernel"]
    );
    assert!(bundle["hosts"]["daemon"]["nodes"].is_array());
    daemon.stop().await;
}

/// Checks that `diagnostics` prints a bundle with no daemon, and
/// succeeds: the bundle says the daemon is unreachable and holds this
/// command's side alone. No daemon is started for it, and the socket's
/// path, which names the user's runtime directory, isn't in the text.
#[test]
fn diagnostics_prints_a_bundle_with_no_daemon_and_starts_none() {
    let (dir, socket) = socket();
    let printed = ctrlassist_ending(&socket, &["diagnostics"]);
    assert!(printed.status.success(), "{}", text(&printed.stderr));
    let said = text(&printed.stdout);
    let bundle: serde_json::Value = serde_json::from_str(&said).unwrap();
    assert_eq!(bundle["daemon_problem"], "unreachable");
    assert_eq!(
        bundle["parts"]["daemon"],
        serde_json::json!({ "version": null, "state": "absent" })
    );
    assert_eq!(bundle["parts"]["hider"]["state"], "unknown");
    assert!(bundle["parts"]["clients"].is_null());
    assert!(bundle["daemon"].is_null());
    assert!(bundle["hosts"]["daemon"].is_null());
    assert!(bundle["hosts"]["client"]["kernel"].is_string(), "{bundle}");
    assert!(!socket.exists(), "no daemon was started");
    assert!(
        !said.contains(&*dir.path().to_string_lossy()),
        "the socket's path is in the bundle: {said}"
    );
}

/// Checks the word `diagnostics` has for each way there is nothing of
/// a daemon to report, or less than all of it: a socket that opens with
/// no daemon's token behind it is `no-token`; a daemon that holds its
/// token and answers nothing is `unreachable`; and one that answers but
/// can't report its host is no problem, with its host left out.
#[tokio::test(flavor = "multi_thread")]
async fn diagnostics_says_why_it_has_nothing_of_a_daemon() {
    let bundle_of = |socket: &Path| -> serde_json::Value {
        let printed = ctrlassist_ending(socket, &["diagnostics"]);
        assert!(printed.status.success(), "{}", text(&printed.stderr));
        serde_json::from_slice(&printed.stdout).unwrap()
    };
    for (answers, alive, problem) in [
        (true, false, serde_json::json!("no-token")),
        (false, true, serde_json::json!("unreachable")),
        (true, true, serde_json::Value::Null),
    ] {
        let (_dir, socket) = socket();
        let daemon = FakeDaemon::start(&socket, answers, alive).await;
        let bundle = bundle_of(&socket);
        assert_eq!(bundle["daemon_problem"], problem, "{answers} {alive}");
        assert!(bundle["hosts"]["daemon"].is_null(), "{bundle}");
        assert!(bundle["hosts"]["client"]["kernel"].is_string(), "{bundle}");
        daemon.stop().await;
    }
}

/// Checks that `diagnostics` prints a bundle with no socket to ask on,
/// as without a runtime directory: the daemon is unreachable, and this
/// command's side is there all the same.
#[test]
fn diagnostics_prints_a_bundle_without_a_runtime_directory() {
    for value in NO_RUNTIME_DIRECTORY {
        let printed = ctrlassist_in(runtime_directory(value), &["diagnostics"]);
        assert!(
            printed.status.success(),
            "{value:?}: {}",
            text(&printed.stderr)
        );
        let bundle: serde_json::Value = serde_json::from_slice(&printed.stdout).unwrap();
        assert_eq!(bundle["daemon_problem"], "unreachable", "{value:?}");
        assert_eq!(bundle["made_by"]["client"], "cli");
        assert!(bundle["hosts"]["client"]["kernel"].is_string(), "{bundle}");
    }
}

#[test]
fn status_reports_no_daemon_as_a_failure_that_says_so() {
    let (_dir, socket) = socket();
    let plain = ctrlassist(&socket, &["status"]);
    assert_eq!(plain.status.code(), Some(1));
    assert!(text(&plain.stderr).contains(&format!(
        "no daemon is running on {}: the socket doesn't open",
        socket.display()
    )));
    assert!(plain.stdout.is_empty());

    // As JSON: the object, exit status 1, and nothing on stderr.
    let json = ctrlassist(&socket, &["status", "--json"]);
    assert_eq!(json.status.code(), Some(1));
    let found: serde_json::Value = serde_json::from_slice(&json.stdout).unwrap();
    assert_eq!(found["alive"], false);
    assert_eq!(found["reason"], "unreachable");
    assert!(found["error"].is_null());
    assert!(found["version"].is_null() && found["compatible"].is_null());
    assert!(json.stderr.is_empty(), "{}", text(&json.stderr));
}

/// A socket path that isn't UTF-8 can't be asked, which is said either
/// way: as JSON it is still the object and exit status 1.
#[test]
fn status_reports_a_socket_path_that_is_not_utf8_as_json_too() {
    use std::os::unix::ffi::OsStrExt;

    let socket = Path::new(std::ffi::OsStr::from_bytes(b"/tmp/ca-\xff/zenoh.sock"));
    let plain = ctrlassist(socket, &["status"]);
    assert_eq!(plain.status.code(), Some(1));
    assert!(text(&plain.stderr).contains("isn't valid UTF-8"));
    assert!(plain.stdout.is_empty());

    let json = ctrlassist(socket, &["status", "--json"]);
    assert_eq!(json.status.code(), Some(1), "{}", text(&json.stderr));
    let found: serde_json::Value = serde_json::from_slice(&json.stdout).unwrap();
    assert_eq!(found["alive"], false);
    assert_eq!(found["reason"], "unreachable");
    assert_eq!(found["socket"], socket.to_string_lossy().into_owned());
    let error = found["error"].as_str().unwrap();
    assert!(error.contains("isn't valid UTF-8"), "{error}");
    assert!(json.stderr.is_empty(), "{}", text(&json.stderr));
}

#[test]
fn the_daemon_as_a_service_verb_runs_until_told_to_stop_and_stops_cleanly() {
    let (_dir, socket) = socket();
    // Every path the daemon would otherwise take from the user is given
    // beside the socket, as `start` gives them, and `--test-pads` has it
    // leave Steam's files alone: it reads no profile of the user's and
    // asks nothing of an installed hiding service.
    let daemon = Command::new(env!("CARGO_BIN_EXE_ctrlassist"))
        .arg("--socket")
        .arg(&socket)
        .args(["service", "daemon", "--test-pads", "--state-dir"])
        .arg(socket.with_file_name("state"))
        .arg("--config-dir")
        .arg(socket.with_file_name("config"))
        .arg("--hider-socket")
        .arg(socket.with_file_name("hider.sock"))
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    // It is up once `status` finds it; each try is a whole connection.
    let mut found = ctrlassist(&socket, &["status", "--json"]);
    for _ in 0..200 {
        if found.status.success() {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(25));
        found = ctrlassist(&socket, &["status", "--json"]);
    }
    assert!(found.status.success(), "the daemon never came up");
    // The profile it always keeps is where it was told to keep them.
    let kept = socket.with_file_name("config").join("profiles");
    assert!(kept.join("default.toml").is_file());

    // Asked to stop as systemd asks, it exits with status 0.
    let pid = daemon.id().to_string();
    assert!(
        Command::new("kill")
            .args(["-TERM", &pid])
            .status()
            .unwrap()
            .success()
    );
    let output = daemon.wait_with_output().unwrap();
    assert!(output.status.success(), "{}", text(&output.stderr));
    assert!(!ctrlassist(&socket, &["status", "--json"]).status.success());
}

#[test]
fn the_web_service_as_a_service_verb_serves_its_page_until_told_to_stop() {
    use std::io::{Read as _, Write as _};

    let (dir, socket) = socket();
    let page = dir.path().join("page");
    std::fs::create_dir(&page).unwrap();
    std::fs::write(page.join("index.html"), "<p>the page</p>").unwrap();
    // A port nothing has, found by having the system choose one and
    // letting it go: no daemon is on the socket, which the service
    // doesn't need to serve its files.
    let port = std::net::TcpListener::bind(("127.0.0.1", 0))
        .unwrap()
        .local_addr()
        .unwrap()
        .port();
    let service = Command::new(env!("CARGO_BIN_EXE_ctrlassist"))
        .arg("--socket")
        .arg(&socket)
        .args(["service", "web", "--port", &port.to_string(), "--page"])
        .arg(&page)
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    // It is up once the port takes a connection.
    let mut stream = std::net::TcpStream::connect(("127.0.0.1", port));
    for _ in 0..200 {
        if stream.is_ok() {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(25));
        stream = std::net::TcpStream::connect(("127.0.0.1", port));
    }
    let mut stream = stream.expect("the web service never came up");
    write!(
        stream,
        "GET / HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\nConnection: close\r\n\r\n"
    )
    .unwrap();
    let mut answer = String::new();
    stream.read_to_string(&mut answer).unwrap();
    assert!(answer.starts_with("HTTP/1.1 200"), "{answer}");
    assert!(answer.ends_with("<p>the page</p>"), "{answer}");

    // Asked to stop as systemd asks, it exits with status 0.
    let pid = service.id().to_string();
    assert!(
        Command::new("kill")
            .args(["-TERM", &pid])
            .status()
            .unwrap()
            .success()
    );
    let output = service.wait_with_output().unwrap();
    assert!(output.status.success(), "{}", text(&output.stderr));
    assert!(std::net::TcpStream::connect(("127.0.0.1", port)).is_err());
}

/// The web service says it is there for as long as it runs, with no
/// page open: `status` lists it among the daemon's clients.
#[tokio::test(flavor = "multi_thread")]
async fn the_web_service_is_listed_among_the_daemon_s_clients_while_it_runs() {
    let (dir, socket) = socket();
    let daemon = start(&socket).await;
    let page = dir.path().join("page");
    std::fs::create_dir(&page).unwrap();
    std::fs::write(page.join("index.html"), "<p>the page</p>").unwrap();
    let mut service = Command::new(env!("CARGO_BIN_EXE_ctrlassist"))
        .arg("--socket")
        .arg(&socket)
        .args(["service", "web", "--port", "0", "--page"])
        .arg(&page)
        .stderr(Stdio::null())
        .spawn()
        .unwrap();
    let listed = |wanted: &str| {
        let wanted = wanted.to_string();
        let socket = socket.clone();
        async move {
            let deadline = Instant::now() + std::time::Duration::from_secs(20);
            loop {
                let said = text(&ctrlassist(&socket, &["status"]).stdout);
                if said.contains(&wanted) {
                    break;
                }
                assert!(Instant::now() < deadline, "{said}");
                tokio::time::sleep(std::time::Duration::from_millis(50)).await;
            }
        }
    };
    listed(&format!("clients: web {VERSION}")).await;

    // Stopped, it is gone from the list.
    let pid = service.id().to_string();
    assert!(
        Command::new("kill")
            .args(["-TERM", &pid])
            .status()
            .unwrap()
            .success()
    );
    assert!(service.wait().unwrap().success());
    listed("clients: none").await;
    daemon.stop().await;
}

/// With no page installed and none named, the service says where it
/// looked and serves nothing.
#[test]
fn the_web_service_says_when_there_is_no_page_to_serve() {
    let (dir, socket) = socket();
    let empty = dir.path().join("empty");
    std::fs::create_dir(&empty).unwrap();
    let refused = ctrlassist_ending(
        &socket,
        &[
            "service",
            "web",
            "--port",
            "0",
            "--page",
            empty.to_str().unwrap(),
        ],
    );
    assert!(!refused.status.success());
    let said = text(&refused.stderr);
    assert!(said.contains("holds no page"), "{said}");
}

#[test]
fn the_command_explains_itself() {
    let help = Command::new(env!("CARGO_BIN_EXE_ctrlassist"))
        .arg("--help")
        .output()
        .unwrap();
    let said = text(&help.stdout);
    assert!(help.status.success());
    for verb in [
        "status",
        "pads",
        "identities",
        "identify",
        "forget",
        "profile",
        "start",
        "stop",
        "setups",
        "select",
        "reload",
        "service",
        "--socket",
    ] {
        assert!(said.contains(verb), "{said}");
    }
    let version = Command::new(env!("CARGO_BIN_EXE_ctrlassist"))
        .arg("--version")
        .output()
        .unwrap();
    assert_eq!(
        text(&version.stdout).trim(),
        format!("ctrlassist {VERSION}")
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn pads_lists_a_connected_pad_and_forget_drops_it_once_it_has_left() {
    const TEST: &str = "pads_lists_a_connected_pad_and_forget_drops_it_once_it_has_left";
    if !ctrlassist_test::can_make_pads(TEST) {
        return;
    }
    let (_dir, socket) = socket();
    let fake = ctrlassist_test::FakePad::new("CLI \u{1b}[31mPad", 0x1209, 0x7b01).unwrap();
    let daemon = start(&socket).await;
    let id = "model:1209:7b01:CLI \u{1b}[31mPad";

    let json = ctrlassist(&socket, &["pads", "--json"]);
    assert!(json.status.success(), "{}", text(&json.stderr));
    let pads: Vec<serde_json::Value> = serde_json::from_slice(&json.stdout).unwrap();
    let ours = pads.iter().find(|pad| pad["id"] == id).unwrap();
    assert_eq!(ours["connected"], true);
    assert_eq!(ours["rumble"], false);
    assert_eq!(ours["vendor"], 0x1209);

    // As a table, a pad's own text can't drive the terminal.
    let plain = ctrlassist(&socket, &["pads"]);
    assert!(plain.status.success(), "{}", text(&plain.stderr));
    let said = text(&plain.stdout);
    let mut lines = said.lines();
    let heading = lines.next().unwrap();
    assert!(
        heading.starts_with("ID") && heading.ends_with("BATTERY"),
        "{said}"
    );
    let row = lines.find(|line| line.contains("1209:7b01")).unwrap();
    assert!(row.starts_with("model:1209:7b01:CLI ?[31mPad  "), "{row}");
    // Its last two cells, however wide another pad's words make them: one
    // made through uinput has no battery, and its last column is empty.
    let cells: Vec<&str> = row.split_whitespace().collect();
    assert_eq!(cells[cells.len() - 2..], ["yes", "no"], "{row}");
    assert!(!said.contains('\u{1b}'), "{said:?}");

    // What can't be done says why, as an error.
    let connected = ctrlassist(&socket, &["forget", "model:1209:7b01"]);
    assert_eq!(connected.status.code(), Some(1));
    assert!(text(&connected.stderr).contains("pad-connected"));
    let silent = ctrlassist(&socket, &["identify", "model:1209:7b01"]);
    assert_eq!(silent.status.code(), Some(1));
    assert!(text(&silent.stderr).contains("pad-without-rumble"));
    let unlit = ctrlassist(
        &socket,
        &["identify", "model:1209:7b01", "--only", "light,sound"],
    );
    assert_eq!(unlit.status.code(), Some(1));
    assert!(text(&unlit.stderr).contains("nothing-to-identify-by"));
    let unknown = ctrlassist(&socket, &["identify", "no-such-pad", "--millis", "50"]);
    assert!(text(&unknown.stderr).contains("no known pad is called no-such-pad"));

    drop(fake);
    let mut forgotten = ctrlassist(&socket, &["forget", "model:1209:7b01"]);
    for _ in 0..200 {
        if forgotten.status.success() {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(25));
        forgotten = ctrlassist(&socket, &["forget", "model:1209:7b01"]);
    }
    assert!(forgotten.status.success(), "{}", text(&forgotten.stderr));
    let json = ctrlassist(&socket, &["pads", "--json"]);
    let pads: Vec<serde_json::Value> = serde_json::from_slice(&json.stdout).unwrap();
    assert!(pads.iter().all(|pad| pad["id"] != id));
    daemon.stop().await;
}

#[tokio::test(flavor = "multi_thread")]
async fn identities_lists_what_a_virtual_pad_can_be() {
    let (_dir, socket) = socket();
    let daemon = start(&socket).await;
    let plain = ctrlassist(&socket, &["identities"]);
    assert!(plain.status.success(), "{}", text(&plain.stderr));
    let said = text(&plain.stdout);
    let lines: Vec<&str> = said.lines().collect();
    assert_eq!(lines.len(), 5, "{said}");
    // As wide as the longest id.
    assert!(lines[0].starts_with("ID                NAME"), "{said}");
    assert!(lines[1].starts_with("dualsense         "), "{said}");
    assert!(lines[1].contains("054c:0ce6  "), "{said}");
    assert!(
        lines[2].starts_with("generic           CtrlAssist Virtual Pad"),
        "{said}"
    );
    assert!(
        lines[3].starts_with("steam-controller  Steam Controller"),
        "{said}"
    );
    assert!(lines[3].contains("28de:1302"), "{said}");
    assert!(lines[4].contains("045e:0b12"), "{said}");

    let json = ctrlassist(&socket, &["identities", "--json"]);
    let identities: Vec<serde_json::Value> = serde_json::from_slice(&json.stdout).unwrap();
    assert_eq!(identities[0]["id"], "dualsense");
    assert_eq!(identities[1]["id"], "generic");
    assert_eq!(identities[2]["id"], "steam-controller");
    assert_eq!(identities[3]["id"], "xbox");
    daemon.stop().await;
}

#[test]
fn a_command_that_needs_the_daemon_says_when_there_is_none() {
    let (_dir, socket) = socket();
    for arguments in [
        &["pads"][..],
        &["identities"],
        &["identify", "x"],
        &["forget", "x"],
        &["profile", "list"],
        &["profile", "delete", "x"],
        &["start", "x"],
        &["stop", "x"],
        &["setups"],
    ] {
        let output = ctrlassist(&socket, arguments);
        assert_eq!(output.status.code(), Some(1), "{arguments:?}");
        assert!(
            text(&output.stderr).contains(&format!("no daemon is running on {}", socket.display())),
            "{arguments:?}: {}",
            text(&output.stderr)
        );
        assert!(output.stdout.is_empty());
    }
}

/// A daemon that has withdrawn its token, as one that is stopping has,
/// may still answer: a command takes it for no daemon at once, rather
/// than waiting for state that never comes.
#[tokio::test(flavor = "multi_thread")]
async fn a_daemon_that_is_stopping_is_no_daemon_to_a_command() {
    let (_dir, socket) = socket();
    let daemon = FakeDaemon::start(&socket, true, false).await;
    for arguments in [
        &["pads"][..],
        &["identities"],
        &["setups"],
        &["profile", "list"],
        &["profile", "show", "x"],
        &["identify", "x"],
        &["start", "x"],
    ] {
        let output = ctrlassist_ending(&socket, arguments);
        assert_eq!(output.status.code(), Some(1), "{arguments:?}");
        assert!(
            text(&output.stderr).contains(&format!("no daemon is running on {}", socket.display())),
            "{arguments:?}: {}",
            text(&output.stderr)
        );
        assert!(output.stdout.is_empty(), "{arguments:?}");
    }
    daemon.stop().await;
}

/// A socket that opens with no daemon's token behind it, as a stopping
/// daemon's does, is told from one that doesn't open: `status` says
/// which in words, and `status --json` as its `reason`.
#[tokio::test(flavor = "multi_thread")]
async fn status_tells_a_socket_with_no_token_from_one_that_does_not_open() {
    let (_dir, socket) = socket();
    let daemon = FakeDaemon::start(&socket, true, false).await;

    let plain = ctrlassist_ending(&socket, &["status"]);
    assert_eq!(plain.status.code(), Some(1));
    assert!(
        text(&plain.stderr).contains(&format!(
            "no daemon is running on {}: the socket opens, but no daemon has announced itself there",
            socket.display()
        )),
        "{}",
        text(&plain.stderr)
    );
    assert!(plain.stdout.is_empty());

    let json = ctrlassist_ending(&socket, &["status", "--json"]);
    assert_eq!(json.status.code(), Some(1));
    let found: serde_json::Value = serde_json::from_slice(&json.stdout).unwrap();
    assert_eq!(found["alive"], false);
    assert_eq!(found["reason"], "no-token");
    assert!(found["version"].is_null() && found["error"].is_null());
    assert!(json.stderr.is_empty(), "{}", text(&json.stderr));

    daemon.stop().await;
}

/// A socket that refuses the caller doesn't open either, and nothing
/// more is known of what listens there: it is `unreachable` too.
#[test]
fn status_reports_a_socket_that_refuses_the_caller_as_unreachable() {
    use std::os::unix::fs::PermissionsExt;

    let (_dir, socket) = socket();
    let _listener = std::os::unix::net::UnixListener::bind(&socket).unwrap();
    std::fs::set_permissions(&socket, std::fs::Permissions::from_mode(0o000)).unwrap();
    // Permissions don't bind root, who is refused nothing here.
    if std::os::unix::net::UnixStream::connect(&socket).is_ok() {
        return;
    }

    let json = ctrlassist_ending(&socket, &["status", "--json"]);
    assert_eq!(json.status.code(), Some(1));
    let found: serde_json::Value = serde_json::from_slice(&json.stdout).unwrap();
    assert_eq!(found["alive"], false);
    assert_eq!(found["reason"], "unreachable");
    assert!(json.stderr.is_empty(), "{}", text(&json.stderr));
}

/// A daemon whose token is up but that doesn't say its version isn't
/// healthy, and `status --json` says so in its one object.
#[tokio::test(flavor = "multi_thread")]
async fn status_reports_a_daemon_that_does_not_answer_as_a_failure() {
    let (_dir, socket) = socket();
    let daemon = FakeDaemon::start(&socket, false, true).await;

    let plain = ctrlassist_ending(&socket, &["status"]);
    assert_eq!(plain.status.code(), Some(1));
    assert!(
        text(&plain.stdout).contains(&format!("daemon alive at {}", socket.display())),
        "{}",
        text(&plain.stdout)
    );
    assert!(
        text(&plain.stderr).contains("the daemon didn't say its version"),
        "{}",
        text(&plain.stderr)
    );

    let json = ctrlassist_ending(&socket, &["status", "--json"]);
    assert_eq!(json.status.code(), Some(1));
    let found: serde_json::Value = serde_json::from_slice(&json.stdout).unwrap();
    assert_eq!(found["alive"], true);
    assert!(found["reason"].is_null());
    assert!(found["version"].is_null() && found["compatible"].is_null());
    assert!(
        found["error"]
            .as_str()
            .unwrap()
            .contains("didn't say its version"),
        "{found}"
    );
    assert!(json.stderr.is_empty(), "{}", text(&json.stderr));
    daemon.stop().await;
}

/// What the daemon says of a profile quotes the profile's own text,
/// which reaches the terminal with its control characters made
/// printable, whether as output or as an error.
#[tokio::test(flavor = "multi_thread")]
async fn text_from_a_profile_cannot_drive_the_terminal() {
    let (dir, socket) = socket();
    let daemon = FakeDaemon::start(&socket, true, true).await;
    let file = dir.path().join("couch.toml");
    std::fs::write(&file, "mode = \"priority\"\n").unwrap();
    let file = file.to_str().unwrap();
    let printable = HOSTILE.replace('\u{1b}', "?");

    let reloaded = ctrlassist_ending(&socket, &["reload"]);
    assert!(reloaded.status.success(), "{}", text(&reloaded.stderr));
    let said = text(&reloaded.stdout);
    assert!(
        said.contains(&format!(
            "odd{printable}: wrong, so it can't be run: node.mux.inputs[0]: no source or node is called \"{printable}\""
        )),
        "{said:?}"
    );
    assert!(!said.contains('\u{1b}'), "{said:?}");

    for arguments in [
        &["profile", "validate", file][..],
        &["profile", "put", file],
    ] {
        let refused = ctrlassist_ending(&socket, arguments);
        assert_eq!(refused.status.code(), Some(1), "{arguments:?}");
        let said = text(&refused.stderr);
        assert!(
            said.contains(&format!("no source or node is called \"{printable}\"")),
            "{arguments:?}: {said:?}"
        );
        assert!(!said.contains('\u{1b}'), "{arguments:?}: {said:?}");
    }
    daemon.stop().await;
}

#[tokio::test(flavor = "multi_thread")]
async fn a_profile_file_is_checked_put_shown_listed_and_deleted() {
    let (dir, socket) = socket();
    let daemon = start(&socket).await;
    let right =
        "mode = \"priority\"\nprimary = \"0a:1b:2c:3d:4e:14\"\nassist = \"model:054c:09cc\"\n";
    let file = dir.path().join("couch.toml");
    std::fs::write(&file, right).unwrap();
    let wrong = dir.path().join("wrong.toml");
    std::fs::write(&wrong, "mode = \"priority\"\npad = \"model:054c:09cc\"\n").unwrap();
    let path = |file: &Path| file.to_str().unwrap().to_string();

    // The default profile is kept from the start, its pads to choose.
    let fresh = ctrlassist(&socket, &["profile", "list"]);
    assert_eq!(
        text(&fresh.stdout),
        "NAME     PROBLEM\ndefault  not set up: choose primary, assist\n"
    );

    // Checking says where a profile is wrong, as a failure, and keeps
    // nothing either way.
    let checked = ctrlassist(&socket, &["profile", "validate", &path(&file)]);
    assert!(checked.status.success(), "{}", text(&checked.stderr));
    assert!(checked.stdout.is_empty());
    let refused = ctrlassist(&socket, &["profile", "validate", &path(&wrong)]);
    assert_eq!(refused.status.code(), Some(1));
    assert!(
        text(&refused.stderr).contains(&format!("{}: pad: ", wrong.display())),
        "{}",
        text(&refused.stderr)
    );
    let refused = ctrlassist(&socket, &["profile", "put", &path(&wrong)]);
    assert_eq!(refused.status.code(), Some(1));
    assert!(text(&refused.stderr).contains("invalid-profile"));
    let missing = ctrlassist(&socket, &["profile", "put", "/nowhere/x.toml"]);
    assert!(text(&missing.stderr).contains("reading /nowhere/x.toml"));
    let fresh = ctrlassist(&socket, &["profile", "list", "--json"]);
    let profiles: Vec<serde_json::Value> = serde_json::from_slice(&fresh.stdout).unwrap();
    assert_eq!(profiles.len(), 1);
    assert_eq!(
        profiles[0]["unset"],
        serde_json::json!(["primary", "assist"])
    );

    // Put under the file's name, and under one given.
    let put = ctrlassist(&socket, &["profile", "put", &path(&file)]);
    assert!(put.status.success(), "{}", text(&put.stderr));
    let put = ctrlassist(&socket, &["profile", "put", &path(&file), "--name", "desk"]);
    assert!(put.status.success(), "{}", text(&put.stderr));
    let shown = ctrlassist(&socket, &["profile", "show", "couch"]);
    assert_eq!(text(&shown.stdout), right);
    let listed = ctrlassist(&socket, &["profile", "list"]);
    assert_eq!(
        text(&listed.stdout),
        "NAME     PROBLEM\ncouch\ndefault  not set up: choose primary, assist\ndesk\n"
    );
    let json = ctrlassist(&socket, &["profile", "list", "--json"]);
    let profiles: Vec<serde_json::Value> = serde_json::from_slice(&json.stdout).unwrap();
    assert_eq!(profiles[2]["name"], "desk");
    assert_eq!(profiles[2]["toml"], right);

    let deleted = ctrlassist(&socket, &["profile", "delete", "desk"]);
    assert!(deleted.status.success(), "{}", text(&deleted.stderr));
    let again = ctrlassist(&socket, &["profile", "delete", "desk"]);
    assert!(text(&again.stderr).contains("unknown-profile"));
    let gone = ctrlassist(&socket, &["profile", "show", "desk"]);
    assert_eq!(gone.status.code(), Some(1));
    assert!(text(&gone.stderr).contains("no profile is called desk"));
    daemon.stop().await;
}

#[tokio::test(flavor = "multi_thread")]
async fn a_profile_is_started_listed_and_stopped() {
    const TEST: &str = "a_profile_is_started_listed_and_stopped";
    if !ctrlassist_test::can_make_pads(TEST) {
        return;
    }
    let (dir, socket) = socket();
    let _primary = ctrlassist_test::FakePad::new("CLI Primary", 0x1209, 0x7e01).unwrap();
    let daemon = start(&socket).await;
    let file = dir.path().join("couch.toml");
    std::fs::write(
        &file,
        "mode = \"priority\"\nprimary = \"model:1209:7e01\"\nassist = \"model:1209:7e02\"\n",
    )
    .unwrap();
    let put = ctrlassist(&socket, &["profile", "put", file.to_str().unwrap()]);
    assert!(put.status.success(), "{}", text(&put.stderr));
    let none = ctrlassist(&socket, &["setups"]);
    assert_eq!(text(&none.stdout), "no setups exist\n");

    let started = ctrlassist(&socket, &["start", "couch"]);
    assert!(started.status.success(), "{}", text(&started.stderr));
    let twice = ctrlassist(&socket, &["start", "couch"]);
    assert_eq!(twice.status.code(), Some(1));
    assert!(text(&twice.stderr).contains("setup-exists"));

    // Its assist isn't connected, so it is held, and says what it waits
    // for.
    let listed = ctrlassist(&socket, &["setups"]);
    let said = text(&listed.stdout);
    let lines: Vec<&str> = said.lines().collect();
    assert_eq!(lines.len(), 5, "{said}");
    assert!(lines[0].starts_with("SETUP  PHASE  PART"), "{said}");
    assert!(lines[1].starts_with("couch  held"), "{said}");
    assert!(
        lines[2].ends_with("pad assist           (waiting for a pad that fits)"),
        "{said}"
    );
    assert!(
        lines[3].ends_with("pad primary          model:1209:7e01:CLI Primary"),
        "{said}"
    );
    assert!(
        lines[4].contains("virtual pad virtual")
            && lines[4].contains("generic at /dev/input/event"),
        "{said}"
    );
    let json = ctrlassist(&socket, &["setups", "--json"]);
    let setups: Vec<serde_json::Value> = serde_json::from_slice(&json.stdout).unwrap();
    assert_eq!(setups[0]["name"], "couch");
    assert_eq!(setups[0]["phase"], "held");

    // Keeping a profile has the setup running it take the change up,
    // and says what that cost. A profile of the same pads and virtual
    // pad is taken as the setup runs: the virtual
    // pad is the one it was, and the setup has the new profile's node.
    let node_of = |setups: &[serde_json::Value]| setups[0]["sinks"][0]["node"].clone();
    let before = node_of(&setups);
    std::fs::write(
        &file,
        "mode = \"toggle\"\nprimary = \"model:1209:7e01\"\nassist = \"model:1209:7e02\"\n",
    )
    .unwrap();
    let put = ctrlassist(&socket, &["profile", "put", file.to_str().unwrap()]);
    assert!(put.status.success(), "{}", text(&put.stderr));
    assert!(
        text(&put.stdout).starts_with("couch: applied without"),
        "{}",
        text(&put.stdout)
    );
    // What the toggle selects follows the put's reply.
    let mut taken = Vec::new();
    for _ in 0..200 {
        let json = ctrlassist(&socket, &["setups", "--json"]);
        taken = serde_json::from_slice::<Vec<serde_json::Value>>(&json.stdout).unwrap();
        if taken[0]["nodes"][0]["name"] == "mux" {
            break;
        }
        tokio::task::yield_now().await;
    }
    assert_eq!(taken[0]["nodes"][0]["choices"][1], "assist", "{taken:?}");
    assert_eq!(node_of(&taken), before, "the virtual pad never went");

    // Another identity is another virtual pad, which is a restart.
    std::fs::write(
        &file,
        "mode = \"toggle\"\nprimary = \"model:1209:7e01\"\nassist = \"model:1209:7e02\"\nidentity = \"xbox\"\n",
    )
    .unwrap();
    let put = ctrlassist(&socket, &["profile", "put", file.to_str().unwrap()]);
    assert!(put.status.success(), "{}", text(&put.stderr));
    assert!(
        text(&put.stdout).starts_with("couch: restarted"),
        "{}",
        text(&put.stdout)
    );
    let json = ctrlassist(&socket, &["setups", "--json"]);
    let restarted: Vec<serde_json::Value> = serde_json::from_slice(&json.stdout).unwrap();
    assert_eq!(restarted[0]["sinks"][0]["identity"], "xbox");

    let stopped = ctrlassist(&socket, &["stop", "couch"]);
    assert!(stopped.status.success(), "{}", text(&stopped.stderr));
    let again = ctrlassist(&socket, &["stop", "couch"]);
    assert!(text(&again.stderr).contains("unknown-setup"));
    let none = ctrlassist(&socket, &["setups", "--json"]);
    assert_eq!(text(&none.stdout), "[]\n");
    daemon.stop().await;
}

#[tokio::test(flavor = "multi_thread")]
async fn a_node_that_selects_is_listed_and_told_what_to_select() {
    const TEST: &str = "a_node_that_selects_is_listed_and_told_what_to_select";
    if !ctrlassist_test::can_make_pads(TEST) {
        return;
    }
    let (dir, socket) = socket();
    let _primary = ctrlassist_test::FakePad::new("CLI Turns", 0x1209, 0x7e11).unwrap();
    // A toggle hands over only to a pad that is there.
    let _assist = ctrlassist_test::FakePad::new("CLI Turns Assist", 0x1209, 0x7e12).unwrap();
    let daemon = start(&socket).await;
    let file = dir.path().join("turns.toml");
    std::fs::write(
        &file,
        "mode = \"toggle\"\nprimary = \"model:1209:7e11\"\nassist = \"model:1209:7e12\"\n",
    )
    .unwrap();
    let put = ctrlassist(&socket, &["profile", "put", file.to_str().unwrap()]);
    assert!(put.status.success(), "{}", text(&put.stderr));
    let started = ctrlassist(&socket, &["start", "turns"]);
    assert!(started.status.success(), "{}", text(&started.stderr));

    // Which choice a node has is in brackets, once the node has said.
    let listed = |wanted: &str| {
        let mut said = String::new();
        for _ in 0..200 {
            said = text(&ctrlassist(&socket, &["setups"]).stdout);
            if said.contains(wanted) {
                return;
            }
            std::thread::sleep(std::time::Duration::from_millis(25));
        }
        unreachable!("never listed {wanted}:\n{said}");
    };
    listed("node mux             [primary] assist");
    let selected = ctrlassist(&socket, &["select", "turns", "mux", "assist"]);
    assert!(selected.status.success(), "{}", text(&selected.stderr));
    listed("node mux             primary [assist]");
    let next = ctrlassist(&socket, &["select", "turns", "mux"]);
    assert!(next.status.success(), "{}", text(&next.stderr));
    listed("node mux             [primary] assist");

    let refused = ctrlassist(&socket, &["select", "turns", "mux", "nobody"]);
    assert_eq!(refused.status.code(), Some(1));
    assert!(text(&refused.stderr).contains("isn't one of mux's choices"));
    daemon.stop().await;
}

/// What the shell is offered for the word being typed, as fish asks for
/// it: each candidate, with what is said about it.
fn completions(runtime_dir: &Path, words: &[&str]) -> Vec<(String, String)> {
    let output = Command::new(env!("CARGO_BIN_EXE_ctrlassist"))
        .env("COMPLETE", "fish")
        .env("XDG_RUNTIME_DIR", runtime_dir)
        .args(["--", "ctrlassist"])
        .args(words)
        .output()
        .unwrap();
    assert!(output.status.success(), "{}", text(&output.stderr));
    text(&output.stdout)
        .lines()
        .map(|line| {
            let (value, about) = line.split_once('\t').unwrap_or((line, ""));
            (value.to_string(), about.to_string())
        })
        .collect()
}

#[tokio::test(flavor = "multi_thread")]
async fn the_shell_completes_names_from_the_daemon() {
    const TEST: &str = "the_shell_completes_names_from_the_daemon";
    if !ctrlassist_test::can_make_pads(TEST) {
        return;
    }
    // Completion can't be told a socket, so the daemon is where a user's
    // would be, under a runtime directory of the test's own.
    let (dir, _) = socket();
    let socket = dir.path().join("ctrlassist").join("zenoh.sock");
    let _pad = ctrlassist_test::FakePad::new("CLI Tab Pad", 0x1209, 0x7e21).unwrap();
    let daemon = start(&socket).await;
    let file = dir.path().join("couch.toml");
    std::fs::write(
        &file,
        "mode = \"priority\"\nprimary = \"model:1209:7e21\"\nassist = \"model:1209:7e22\"\n",
    )
    .unwrap();
    for arguments in [
        &["profile", "put", file.to_str().unwrap()][..],
        &["start", "couch"],
    ] {
        let done = ctrlassist(&socket, arguments);
        assert!(done.status.success(), "{}", text(&done.stderr));
    }
    let offered = |words: &[&str]| completions(dir.path(), words);
    let named = |offered: &[(String, String)], value: &str| -> Option<String> {
        offered
            .iter()
            .find(|(candidate, _)| candidate == value)
            .map(|(_, about)| about.clone())
    };

    // A profile by name; a setup by name, with its phase; a pad by id,
    // with its name.
    assert_eq!(
        named(&offered(&["profile", "show", ""]), "couch"),
        Some(String::new())
    );
    assert_eq!(
        named(&offered(&["start", "co"]), "couch"),
        Some(String::new())
    );
    assert_eq!(
        named(&offered(&["stop", ""]), "couch"),
        Some("held".to_string())
    );
    assert_eq!(
        named(&offered(&["identify", ""]), "model:1209:7e21:CLI Tab Pad"),
        Some("CLI Tab Pad".to_string())
    );
    // The command's own words complete without the daemon's help.
    assert!(named(&offered(&["pro"]), "profile").is_some());
    daemon.stop().await;

    // With no daemon, nothing is offered for a name, and nothing fails.
    assert_eq!(named(&offered(&["stop", ""]), "couch"), None);
}

#[test]
fn the_command_prints_what_registers_its_completions_with_a_shell() {
    for shell in ["bash", "zsh", "fish"] {
        let output = Command::new(env!("CARGO_BIN_EXE_ctrlassist"))
            .env("COMPLETE", shell)
            .output()
            .unwrap();
        assert!(output.status.success(), "{shell}");
        assert!(text(&output.stdout).contains("ctrlassist"), "{shell}");
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn reload_says_what_the_daemon_found_changed_in_its_files() {
    let (_dir, socket) = socket();
    let daemon = start(&socket).await;
    let nothing = ctrlassist(&socket, &["reload"]);
    assert!(nothing.status.success(), "{}", text(&nothing.stderr));
    assert_eq!(text(&nothing.stdout), "nothing changed\n");

    // Written by hand, where the daemon keeps its profiles.
    let profiles = socket.with_file_name("config").join("profiles");
    std::fs::create_dir_all(&profiles).unwrap();
    std::fs::write(
        profiles.join("couch.toml"),
        "mode = \"priority\"\nprimary = \"0a:1b:2c:3d:4e:14\"\nassist = \"model:054c:09cc\"\n",
    )
    .unwrap();
    std::fs::write(
        profiles.join("den.toml"),
        "mode = \"priority\"\npad = \"model:054c:09cc\"\n",
    )
    .unwrap();
    let found = ctrlassist(&socket, &["reload"]);
    assert!(found.status.success(), "{}", text(&found.stderr));
    let said = text(&found.stdout);
    let lines: Vec<&str> = said.lines().collect();
    assert_eq!(
        lines[..2],
        ["couch: read again", "den: read again"],
        "{said}"
    );
    assert!(
        lines
            .get(2)
            .is_some_and(|line| line.starts_with("den: wrong, so it can't be run: pad: ")),
        "{said}"
    );
    let listed = ctrlassist(&socket, &["profile", "list"]);
    assert!(
        text(&listed.stdout).contains("couch"),
        "{}",
        text(&listed.stdout)
    );

    std::fs::remove_file(profiles.join("den.toml")).unwrap();
    let gone = ctrlassist(&socket, &["reload"]);
    assert_eq!(text(&gone.stdout), "den: gone\n");
    daemon.stop().await;
}

/// Runs the built `ctrlassist` binary with no socket named, in an
/// environment changed by `environment`, failing the test rather than
/// hanging it if the command doesn't end. A tray that started would find
/// no session bus: nothing here reaches the desktop the tests run on.
fn ctrlassist_in(environment: impl FnOnce(&mut Command), arguments: &[&str]) -> Output {
    let mut command = Command::new(env!("CARGO_BIN_EXE_ctrlassist"));
    command
        .env("DBUS_SESSION_BUS_ADDRESS", "unix:path=/nonexistent/bus")
        .args(arguments)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    environment(&mut command);
    let mut child = command.spawn().unwrap();
    let deadline = Instant::now() + std::time::Duration::from_secs(30);
    while child.try_wait().unwrap().is_none() {
        let late = Instant::now() > deadline;
        if late {
            let _ = child.kill();
        }
        assert!(!late, "`ctrlassist {}` never ended", arguments.join(" "));
        std::thread::sleep(std::time::Duration::from_millis(50));
    }
    child.wait_with_output().unwrap()
}

/// The values of `XDG_RUNTIME_DIR` that name no runtime directory: not
/// set, empty, and a path that isn't absolute.
const NO_RUNTIME_DIRECTORY: [Option<&str>; 3] = [None, Some(""), Some("run/user/1000")];

fn runtime_directory(value: Option<&str>) -> impl FnOnce(&mut Command) {
    move |command| {
        match value {
            Some(value) => command.env("XDG_RUNTIME_DIR", value),
            None => command.env_remove("XDG_RUNTIME_DIR"),
        };
    }
}

/// With no runtime directory there is no socket of the user's own, and
/// no shared directory stands in for one: the daemon and the tray refuse
/// to start and a verb refuses to ask, each saying the directory is
/// missing and naming the flag to pass.
#[test]
fn without_a_runtime_directory_nothing_runs_unless_told_its_socket() {
    let (dir, _) = socket();
    let at = |name: &str| dir.path().join(name).to_str().unwrap().to_owned();
    let (state, config, hider, tray) =
        (at("state"), at("config"), at("hider.sock"), at("tray.toml"));
    let commands: [&[&str]; 6] = [
        &[
            "service",
            "daemon",
            "--test-pads",
            "--state-dir",
            &state,
            "--config-dir",
            &config,
            "--hider-socket",
            &hider,
        ],
        &["service", "tray", "--config", &tray],
        &["pads"],
        &["status"],
        &["profile", "list"],
        // Before it takes the terminal: what it says is on a screen
        // left as it was.
        &["tui"],
    ];
    for value in NO_RUNTIME_DIRECTORY {
        for arguments in commands {
            let output = ctrlassist_in(runtime_directory(value), arguments);
            let said = text(&output.stderr);
            assert_eq!(
                output.status.code(),
                Some(1),
                "{arguments:?} with {value:?}: {said}"
            );
            assert_eq!(
                said,
                "Error: XDG_RUNTIME_DIR isn't set to an absolute path, so there is no default socket: pass --socket\n",
                "{arguments:?} with {value:?}"
            );
            assert!(output.stdout.is_empty(), "{arguments:?} with {value:?}");
        }
    }
    // Nothing was made for the daemon or the tray on the way.
    assert_eq!(std::fs::read_dir(dir.path()).unwrap().count(), 0);
}

/// `status --json` answers with its object whatever it found, the lack
/// of a socket to ask on included, which leaves the daemon unreachable.
#[test]
fn status_as_json_says_there_is_no_socket_without_a_runtime_directory() {
    for value in NO_RUNTIME_DIRECTORY {
        let output = ctrlassist_in(runtime_directory(value), &["status", "--json"]);
        assert_eq!(output.status.code(), Some(1), "{value:?}");
        assert!(output.stderr.is_empty(), "{}", text(&output.stderr));
        let found: serde_json::Value = serde_json::from_slice(&output.stdout).unwrap();
        assert_eq!(
            found,
            serde_json::json!({
                "alive": false,
                "reason": "unreachable",
                "socket": null,
                "version": null,
                "compatible": null,
                "audio": null,
                "clients": null,
                "error": "XDG_RUNTIME_DIR isn't set to an absolute path, so there is no default socket: pass --socket",
            }),
            "{value:?}"
        );
    }
}

/// A reader gone before `status --json` says it has no socket to ask on
/// is no failure, as for any verb's output: it ends quietly, with status
/// 0 and nothing said.
#[test]
fn status_as_json_without_a_socket_ends_quietly_when_its_reader_has_gone() {
    let (reader, writer) = std::io::pipe().unwrap();
    drop(reader);
    let output = ctrlassist_in(
        |command| {
            command.stdout(writer);
            runtime_directory(None)(command);
        },
        &["status", "--json"],
    );
    assert_eq!(output.status.code(), Some(0), "{}", text(&output.stderr));
    assert!(output.stderr.is_empty(), "{}", text(&output.stderr));
}

/// Completion can't be told a socket, so without a runtime directory it
/// offers no names from a daemon, and neither fails nor holds the prompt.
#[test]
fn the_shell_is_offered_no_names_without_a_runtime_directory() {
    for value in NO_RUNTIME_DIRECTORY {
        for words in [&["start", ""][..], &["identify", ""], &["stop", ""]] {
            let mut arguments = vec!["--", "ctrlassist"];
            arguments.extend(words);
            let output = ctrlassist_in(
                |command| {
                    command.env("COMPLETE", "fish");
                    runtime_directory(value)(command);
                },
                &arguments,
            );
            assert!(output.status.success(), "{}", text(&output.stderr));
            assert!(output.stderr.is_empty(), "{}", text(&output.stderr));
            // The flags a word may be are offered all the same.
            let offered = text(&output.stdout);
            let names: Vec<&str> = offered
                .lines()
                .filter(|line| !line.starts_with("--"))
                .collect();
            assert!(names.is_empty(), "{words:?} with {value:?}: {names:?}");
        }
    }
}

/// A daemon and a tray told their socket still need the user's own
/// directories for what they keep, unless told those too: with no home
/// to find them under, each refuses, naming the flag.
#[test]
fn without_a_home_the_daemon_and_the_tray_must_be_told_where_to_keep_their_files() {
    let (dir, socket) = socket();
    let socket = socket.to_str().unwrap();
    let at = |name: &str| dir.path().join(name).to_str().unwrap().to_owned();
    let (state, hider) = (at("state"), at("hider.sock"));
    let homeless = |command: &mut Command| {
        command
            .env_remove("HOME")
            .env_remove("XDG_STATE_HOME")
            .env_remove("XDG_CONFIG_HOME");
    };
    let cases: [(&[&str], &str); 3] = [
        (
            &[
                "--socket",
                socket,
                "service",
                "daemon",
                "--test-pads",
                "--hider-socket",
                &hider,
            ],
            "Error: neither XDG_STATE_HOME nor HOME is set to an absolute path, so there is no default state directory: pass --state-dir\n",
        ),
        (
            &[
                "--socket",
                socket,
                "service",
                "daemon",
                "--test-pads",
                "--hider-socket",
                &hider,
                "--state-dir",
                &state,
            ],
            "Error: neither XDG_CONFIG_HOME nor HOME is set to an absolute path, so there is no default configuration directory: pass --config-dir\n",
        ),
        (
            &["--socket", socket, "service", "tray"],
            "Error: neither XDG_CONFIG_HOME nor HOME is set to an absolute path, so there is no default configuration directory: pass --config\n",
        ),
    ];
    for (arguments, refusal) in cases {
        let output = ctrlassist_in(homeless, arguments);
        assert_eq!(output.status.code(), Some(1), "{arguments:?}");
        assert_eq!(text(&output.stderr), refusal, "{arguments:?}");
    }
    assert_eq!(std::fs::read_dir(dir.path()).unwrap().count(), 0);
}
