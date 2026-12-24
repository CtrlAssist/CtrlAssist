//! `status`: the daemon's liveliness and release, its audio, and the
//! clients connected to it.

use std::io::{self, Write};
use std::path::Path;
use std::time::Duration;

use anyhow::{Result, anyhow, bail};
use ctrlassist::{Audio, Client};
use ctrlassist_protocol::caller::Caller;
use ctrlassist_protocol::endpoint::daemon;
use ctrlassist_protocol::{VERSION, bootstrap, compatible, keys};
use serde_json::json;
use zenoh::Session;

use crate::pads::{hydrated, printable};

/// How long zenoh waits for the liveliness answer before the daemon is
/// taken as absent. The daemon, as the router, answers at once with the
/// tokens it holds and then says it has no more, which ends the wait;
/// this bounds only a link that stalls.
const ALIVE_WINDOW: Duration = Duration::from_secs(2);

/// Whether the daemon's liveliness token is present, as the daemon on
/// the other end of `session` says. A daemon that is stopping has
/// withdrawn its token while it may still answer rpcs. Asked on a session
/// in client mode with no liveliness subscription of its own: with one,
/// the daemon leaves out of the answer a token it has already sent.
async fn present(session: &Session) -> Result<bool> {
    let replies = session
        .liveliness()
        .get(keys::daemon_alive())
        .timeout(ALIVE_WINDOW)
        .await
        .map_err(|error| anyhow!("asking for the daemon's liveliness: {error}"))?;
    Ok(matches!(replies.recv_async().await, Ok(reply) if reply.result().is_ok()))
}

/// Why the daemon isn't alive, as `--json` names it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Reason {
    /// The socket didn't open: nothing listens there, or it refused the
    /// caller.
    Unreachable,
    /// The socket opened, and what answers there holds no daemon's
    /// liveliness token, as a daemon that is stopping doesn't.
    NoToken,
}

impl Reason {
    fn as_str(self) -> &'static str {
        match self {
            Self::Unreachable => "unreachable",
            Self::NoToken => "no-token",
        }
    }
}

/// What `status` found.
struct Found {
    /// `None` for a daemon that is alive, and otherwise why it isn't.
    reason: Option<Reason>,
    release: Option<String>,
    /// Why what was found is short of a running daemon's release, when
    /// something failed rather than nothing being there.
    error: Option<String>,
}

/// Asks the daemon on `socket`. A socket nothing listens on is a daemon
/// that isn't running, not an error.
async fn ask(socket: &Path) -> Found {
    let absent = |reason: Reason, error: Option<anyhow::Error>| Found {
        reason: Some(reason),
        release: None,
        error: error.map(|error| format!("{error:#}")),
    };
    let config = match bootstrap::client_config(socket) {
        Ok(config) => config,
        Err(error) => return absent(Reason::Unreachable, Some(error.into())),
    };
    let Ok(session) = zenoh::open(config).await else {
        return absent(Reason::Unreachable, None);
    };
    let found = match present(&session).await {
        Err(error) => absent(Reason::NoToken, Some(error)),
        Ok(false) => absent(Reason::NoToken, None),
        Ok(true) => match Caller::new(session.clone())
            .call::<daemon::Info>(&(), &())
            .await
        {
            Ok(info) => Found {
                reason: None,
                release: Some(info.version),
                error: None,
            },
            Err(error) => Found {
                reason: None,
                release: None,
                error: Some(format!("the daemon didn't say its release: {error}")),
            },
        },
    };
    let _ = session.close().await;
    found
}

/// How the audio of the setups is, as the daemon on `socket` publishes
/// it, and the clients that say they are there; neither where the
/// daemon has gone since it was asked its release, and no audio where
/// it publishes no state.
async fn published(socket: &Path) -> (Option<Audio>, Option<Vec<Client>>) {
    let client = hydrated(socket).await.ok();
    let audio = client
        .as_ref()
        .and_then(|client| client.daemon_state().ok().flatten())
        .map(|state| state.audio);
    (audio, client.map(|client| client.clients()))
}

/// `clients` in a line: each kind with its release, in the list's order,
/// and how many where several are alike.
fn listed(clients: &[Client]) -> String {
    let mut alike: Vec<(&str, &str, usize)> = Vec::new();
    for client in clients {
        match alike
            .iter_mut()
            .find(|(kind, release, _)| (*kind, *release) == (&client.kind, &client.release))
        {
            Some((_, _, count)) => *count += 1,
            None => alike.push((&client.kind, &client.release, 1)),
        }
    }
    if alike.is_empty() {
        return "none".to_string();
    }
    alike
        .iter()
        .map(|(kind, release, count)| match count {
            1 => format!("{kind} {release}"),
            count => format!("{kind} {release} ({count})"),
        })
        .collect::<Vec<_>>()
        .join(", ")
}

/// `audio` in words.
fn said(audio: &Audio) -> String {
    match audio {
        Audio::Idle => "not in use, no running setup having any".to_string(),
        Audio::Off { reason } => format!("off: {}", printable(reason)),
        audio => audio.as_str().to_string(),
    }
}

/// What `status --json` prints when it was given no socket and the user
/// has no runtime directory for the default one to be in: `error` says
/// so, and no socket was asked. The daemon is `unreachable`, as behind a
/// socket that doesn't open: there is no socket to open.
pub(crate) fn no_socket(error: &anyhow::Error) -> Result<()> {
    writeln!(
        io::stdout(),
        "{}",
        json!({
            "alive": false,
            "reason": Reason::Unreachable.as_str(),
            "socket": null,
            "release": null,
            "compatible": null,
            "audio": null,
            "clients": null,
            "error": format!("{error:#}"),
        })
    )?;
    #[expect(
        clippy::exit,
        reason = "`status --json` reports a daemon it has no socket to ask on as exit code 1 after printing its JSON, with no error text"
    )]
    std::process::exit(1);
}

pub(crate) async fn status(socket: &Path, json_out: bool) -> Result<()> {
    let Found {
        reason,
        release,
        error,
    } = ask(socket).await;
    let alive = reason.is_none();
    let is_compatible = release
        .as_deref()
        .map(|release| compatible(VERSION, release));
    let healthy = alive && is_compatible == Some(true);
    // Another release's state isn't one this command can read.
    let (audio, clients) = if healthy {
        published(socket).await
    } else {
        (None, None)
    };
    if json_out {
        writeln!(
            io::stdout(),
            "{}",
            json!({
                "alive": alive,
                "reason": reason.map(Reason::as_str),
                // A path that isn't UTF-8 has no JSON string of its own;
                // `error` then says that it isn't.
                "socket": socket.to_string_lossy(),
                "release": release,
                "compatible": is_compatible,
                "audio": audio,
                "clients": clients,
                "error": error,
            })
        )?;
        if !healthy {
            #[expect(
                clippy::exit,
                reason = "`status --json` reports a missing, silent or incompatible daemon as exit code 1 after printing its JSON, with no error text"
            )]
            std::process::exit(1);
        }
        return Ok(());
    }
    match (reason, &error) {
        (None, _) => {}
        (Some(_), Some(error)) => bail!("{error}"),
        (Some(Reason::Unreachable), None) => bail!(
            "no daemon is running on {}: the socket doesn't open",
            socket.display()
        ),
        (Some(Reason::NoToken), None) => bail!(
            "no daemon is running on {}: the socket opens, but no daemon has announced itself there, as one that is stopping hasn't",
            socket.display()
        ),
    }
    writeln!(io::stdout(), "daemon alive at {}", socket.display())?;
    let Some(release) = &release else {
        bail!(
            "{}",
            error.unwrap_or_else(|| "the daemon didn't say its release".to_string())
        );
    };
    writeln!(
        io::stdout(),
        "daemon release: {release} (this command: {VERSION})"
    )?;
    if is_compatible == Some(false) {
        bail!(
            "the daemon runs release {release}, which this command ({VERSION}) can't talk to; restart it or upgrade so they match"
        );
    }
    if let Some(audio) = &audio {
        writeln!(io::stdout(), "audio: {}", said(audio))?;
    }
    if let Some(clients) = &clients {
        writeln!(io::stdout(), "clients: {}", listed(clients))?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_clients_are_said_by_kind_and_release_and_counted_where_alike() {
        let client = |kind: &str, instance: &str, release: &str| Client {
            kind: kind.into(),
            instance: instance.into(),
            release: release.into(),
        };
        assert_eq!(listed(&[]), "none");
        assert_eq!(
            listed(&[
                client("gui", "a1", "0.6.0"),
                client("tray", "b2", "0.6.0"),
                client("tui", "c3", "0.6.0"),
                client("tui", "d4", "0.5.1"),
                client("tui", "e5", "0.6.0"),
            ]),
            "gui 0.6.0, tray 0.6.0, tui 0.6.0 (2), tui 0.5.1"
        );
    }

    #[test]
    fn the_audio_is_said_in_words_and_why_there_is_none() {
        assert_eq!(said(&Audio::On), "on");
        assert_eq!(
            said(&Audio::Idle),
            "not in use, no running setup having any"
        );
        let off = Audio::Off {
            reason: "PipeWire went away".to_string(),
        };
        assert_eq!(said(&off), "off: PipeWire went away");
    }
}
