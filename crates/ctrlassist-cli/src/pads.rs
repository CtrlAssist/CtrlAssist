//! `pads`, `identities`, `identify` and `forget`: what the daemon knows
//! of pads, read from its published state, and the two things to ask of
//! one.

use std::io::{self, Write};
use std::path::Path;
use std::time::Duration;

use anyhow::{Context, Result, bail};
use ctrlassist::{DaemonClient, Error, IdentifyBy, StateEvent, StateWatcher, StateWatcherConfig};
use ctrlassist_cli::By;
pub(crate) use ctrlassist_cli::printable;

/// Connects to the daemon on `socket` for a verb that acts, waits until
/// the client has taken it up, and checks it can be talked to. Where no
/// daemon is listening, the session bus is asked to start one.
pub(crate) async fn connect(socket: &Path) -> Result<(DaemonClient, StateWatcher)> {
    follow(socket, true).await
}

/// As [`connect`]; `start` is whether to ask the session bus for a
/// daemon where none is listening. A verb that only reads doesn't: it
/// says there is none, so that asking whether a daemon is up never
/// brings one up.
pub(crate) async fn follow(socket: &Path, start: bool) -> Result<(DaemonClient, StateWatcher)> {
    // From an AppImage, what the bus would start the daemon by.
    if start {
        ctrlassist_daemon::appimage::prepare(socket).await;
    }
    // A session that doesn't keep dialing: a command that runs once says
    // at once when nothing is listening.
    let open = || async {
        zenoh::open(ctrlassist_protocol::bootstrap::client_config(socket)?)
            .await
            .map_err(|_| anyhow::anyhow!("no daemon is running on {}", socket.display()))
    };
    let session = match open().await {
        Ok(session) => session,
        // The bus answers once the daemon's socket listens.
        Err(_)
            if start
                && ctrlassist_daemon::bus::ask(ctrlassist_protocol::DAEMON_BUS_NAME, socket)
                    .await =>
        {
            open().await?
        }
        Err(none) => return Err(none),
    };
    let client = DaemonClient::with_session(session)
        .await
        .context("following the daemon's state")?;
    // The watcher before anything is asked, so the daemon going away
    // after that can't be missed.
    let mut config = StateWatcherConfig::default();
    config.fallback_poll_interval = Duration::ZERO;
    let mut watcher = StateWatcher::new(&client, None, config);
    match client.check_release().await {
        Ok(()) => {}
        Err(Error::Unavailable { .. }) => bail!("no daemon is running on {}", socket.display()),
        Err(Error::Stopping { .. }) => bail!("the daemon on {} is stopping", socket.display()),
        Err(error) => return Err(error.into()),
    }
    // Answered, on a session in client mode, after the daemon's token
    // reached the client if it held one: a daemon declares it before it
    // answers anything, and withdraws it only as it goes, so one that
    // answered without it is going away, and is no daemon to a command.
    if !client.token_present() {
        bail!("no daemon is running on {}", socket.display());
    }
    // It has, and the client takes it up, or sees it going.
    while !client.is_available() {
        match watcher.next().await {
            Some(StateEvent::DaemonDisappeared) | None => {
                bail!("the daemon on {} went away", socket.display())
            }
            Some(_) => {}
        }
    }
    Ok((client, watcher))
}

/// As [`connect`] for a verb that only reads, which starts no daemon,
/// then waits until the daemon's published state has arrived, so that
/// what is read next is all of it.
pub(crate) async fn hydrated(socket: &Path) -> Result<DaemonClient> {
    let (client, mut watcher) = follow(socket, false).await?;
    while !client.is_hydrated() {
        match watcher.next().await {
            Some(StateEvent::DaemonDisappeared) | None => {
                bail!("the daemon on {} went away", socket.display())
            }
            Some(_) => {}
        }
    }
    Ok(client)
}

fn yes_no(value: bool) -> &'static str {
    if value { "yes" } else { "no" }
}

/// Whether `pad` is connected, as the CONNECTED column says it: one that
/// is, and that this user may not open, says `no access` rather than `yes`.
fn connected_word(pad: &ctrlassist::Pad) -> &'static str {
    match (pad.connected, pad.closed) {
        (true, true) => "no access",
        (connected, _) => yes_no(connected),
    }
}

/// Whether `pad` can be rumbled now, as the RUMBLE column says it: a
/// Steam Controller its kernel driver gives none is rumbled by a running
/// profile, through its raw node, and says so rather than `no`.
fn rumble_word(pad: &ctrlassist::Pad) -> &'static str {
    match pad.rumble {
        Some(false) if pad.is_steam_controller() => "in a profile",
        rumble => rumble.map_or("unknown", yes_no),
    }
}

/// Writes rows as columns, each as wide as its widest cell.
pub(crate) fn table<const N: usize>(headings: [&str; N], rows: &[[String; N]]) -> io::Result<()> {
    let mut widths = headings.map(|heading| heading.chars().count());
    for row in rows {
        for (width, cell) in widths.iter_mut().zip(row) {
            *width = (*width).max(cell.chars().count());
        }
    }
    let mut out = io::stdout().lock();
    let mut line = |cells: [&str; N]| {
        let mut text = String::new();
        for (index, (cell, width)) in cells.iter().zip(widths).enumerate() {
            if index + 1 == N {
                text.push_str(cell);
            } else {
                text.push_str(&format!("{cell:<width$}  "));
            }
        }
        writeln!(out, "{}", text.trim_end())
    };
    line(headings)?;
    for row in rows {
        line(std::array::from_fn(|index| row[index].as_str()))?;
    }
    Ok(())
}

pub(crate) async fn pads(socket: &Path, json: bool) -> Result<()> {
    let pads = hydrated(socket).await?.list_pads()?;
    if json {
        writeln!(io::stdout(), "{}", serde_json::to_string(&pads)?)?;
        return Ok(());
    }
    if pads.is_empty() {
        writeln!(io::stdout(), "no pads are known")?;
        return Ok(());
    }
    let rows: Vec<[String; 6]> = pads
        .iter()
        .map(|pad| {
            [
                printable(&pad.id),
                printable(&pad.name),
                format!("{:04x}:{:04x}", pad.vendor, pad.product),
                connected_word(pad).to_string(),
                rumble_word(pad).to_string(),
                // Nothing for a pad with none.
                pad.battery
                    .map_or_else(String::new, |battery| battery.to_string()),
            ]
        })
        .collect();
    table(
        ["ID", "NAME", "MODEL", "CONNECTED", "RUMBLE", "BATTERY"],
        &rows,
    )?;
    Ok(())
}

pub(crate) async fn identities(socket: &Path, json: bool) -> Result<()> {
    let identities = hydrated(socket).await?.list_identities()?;
    if json {
        writeln!(io::stdout(), "{}", serde_json::to_string(&identities)?)?;
        return Ok(());
    }
    let rows: Vec<[String; 4]> = identities
        .iter()
        .map(|identity| {
            [
                identity.id.clone(),
                identity.name.clone(),
                format!("{:04x}:{:04x}", identity.vendor, identity.product),
                yes_no(identity.available).to_string(),
            ]
        })
        .collect();
    table(["ID", "NAME", "MODEL", "AVAILABLE"], &rows)?;
    Ok(())
}

/// What `--only` asks for: everything where it wasn't given.
fn asked(only: &[By]) -> IdentifyBy {
    if only.is_empty() {
        return IdentifyBy::ALL;
    }
    IdentifyBy {
        buzz: only.contains(&By::Buzz),
        light: only.contains(&By::Light),
        sound: only.contains(&By::Sound),
    }
}

pub(crate) async fn identify(socket: &Path, pad: &str, millis: u32, only: &[By]) -> Result<()> {
    let (client, _watcher) = connect(socket).await?;
    client
        .identify_pad_by(pad, Duration::from_millis(u64::from(millis)), asked(only))
        .await?;
    Ok(())
}

pub(crate) async fn forget(socket: &Path, pad: &str) -> Result<()> {
    let (client, _watcher) = connect(socket).await?;
    client.forget_pad(pad).await?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_asks_for_what_it_names_and_nothing_given_asks_for_all() {
        assert_eq!(asked(&[]), IdentifyBy::ALL);
        let light = asked(&[By::Light]);
        assert!(light.light && !light.buzz && !light.sound);
        let two = asked(&[By::Sound, By::Buzz]);
        assert!(two.buzz && two.sound && !two.light);
    }

    #[test]
    fn a_free_steam_controller_without_rumble_says_when_it_has_it() {
        let pad = |vendor, product, rumble| ctrlassist::Pad {
            battery: None,
            id: "address:FX12345678".to_string(),
            name: "Pad".to_string(),
            vendor,
            product,
            connected: true,
            hidden: false,
            closed: false,
            setup: None,
            rumble,
            identify: true,
            bus: None,
        };
        assert_eq!(
            rumble_word(&pad(0x28de, 0x1302, Some(false))),
            "in a profile"
        );
        assert_eq!(rumble_word(&pad(0x28de, 0x1302, Some(true))), "yes");
        assert_eq!(rumble_word(&pad(0x054c, 0x0ce6, Some(false))), "no");
        assert_eq!(rumble_word(&pad(0x054c, 0x0ce6, None)), "unknown");
    }

    #[test]
    fn a_connected_pad_this_user_may_not_open_says_so() {
        let pad = |connected, closed| ctrlassist::Pad {
            battery: None,
            id: "address:FX12345678".to_string(),
            name: "Pad".to_string(),
            vendor: 0x054c,
            product: 0x0ce6,
            connected,
            hidden: false,
            closed,
            setup: None,
            rumble: None,
            identify: true,
            bus: None,
        };
        assert_eq!(connected_word(&pad(true, false)), "yes");
        assert_eq!(connected_word(&pad(true, true)), "no access");
        assert_eq!(connected_word(&pad(false, false)), "no");
    }
}
