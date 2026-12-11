//! Starting the `ctrlassist-gui` binary where it must refuse to: nothing
//! here gets as far as a window.

use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

/// Runs the built `ctrlassist-gui` with no socket named and
/// `XDG_RUNTIME_DIR` as `runtime_directory`, to its end. Had it gone on
/// to start, it would find neither a session bus nor a display: nothing
/// here reaches the desktop the tests run on.
fn gui(
    runtime_directory: Option<&str>,
    change: impl FnOnce(&mut Command),
) -> (Option<i32>, String) {
    let mut command = Command::new(env!("CARGO_BIN_EXE_ctrlassist-gui"));
    command
        .env("DBUS_SESSION_BUS_ADDRESS", "unix:path=/nonexistent/bus")
        .env_remove("WAYLAND_DISPLAY")
        .env_remove("DISPLAY")
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    match runtime_directory {
        Some(value) => command.env("XDG_RUNTIME_DIR", value),
        None => command.env_remove("XDG_RUNTIME_DIR"),
    };
    change(&mut command);
    let mut child = command.spawn().expect("the window's binary is built");
    let deadline = Instant::now() + Duration::from_secs(30);
    while child
        .try_wait()
        .expect("the child can be waited on")
        .is_none()
    {
        let late = Instant::now() > deadline;
        if late {
            let _ = child.kill();
        }
        assert!(!late, "ctrlassist-gui never ended");
        std::thread::sleep(Duration::from_millis(50));
    }
    let output = child
        .wait_with_output()
        .expect("the child's output is read");
    (
        output.status.code(),
        String::from_utf8_lossy(&output.stderr).into_owned(),
    )
}

/// With no runtime directory there is no socket of the user's own, and
/// no shared directory stands in for one: the window refuses to start
/// unless told its socket, saying the directory is missing and naming
/// the flag.
#[test]
fn without_a_runtime_directory_the_window_refuses_unless_told_its_socket() {
    for value in [None, Some(""), Some("run/user/1000")] {
        let (code, said) = gui(value, |_| {});
        assert_eq!(code, Some(1), "{value:?}: {said}");
        assert!(
            said.contains(
                "Error: XDG_RUNTIME_DIR isn't set to an absolute path, so there is no default socket: pass --socket"
            ),
            "{value:?}: {said}"
        );
    }
}

/// Told its socket, the window still keeps its preferences in the
/// user's configuration directory, and with no home to find that under
/// it refuses.
#[test]
fn without_a_home_the_window_has_nowhere_to_keep_its_preferences() {
    let (code, said) = gui(Some("/nonexistent/runtime"), |command| {
        command.env_remove("HOME").env_remove("XDG_CONFIG_HOME");
    });
    assert_eq!(code, Some(1), "{said}");
    assert!(
        said.contains(
            "Error: neither XDG_CONFIG_HOME nor HOME is set to an absolute path, so there is no default configuration directory, where the window keeps its preferences"
        ),
        "{said}"
    );
}
