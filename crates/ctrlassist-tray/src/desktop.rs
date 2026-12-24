//! The parts of the tray that need a desktop session: the session bus
//! for the tray item and for notifications. Everything they call is
//! tested without one; these are run by hand, on a desktop.

use std::path::PathBuf;
use std::sync::Arc;

use anyhow::{Context, Result, anyhow};
use ctrlassist::{DaemonClient, StateWatcherConfig};
use ctrlassist_runtime::bus::{self, Taken};
use ksni::TrayMethods;
use notify_rust::Notification;
use tokio::sync::{Notify, mpsc};
use tracing::{debug, info, warn};

use crate::notify::{self, NotificationSettings, Notifier};
use crate::tray::PadTray;
use crate::{Handle, act, follow};

/// Whether the notification server on `bus` reads a body as markup, as
/// it says it does. Asked for each toast, since the server can be
/// replaced by another while the tray runs.
async fn body_markup(bus: &zbus::Connection) -> bool {
    let reply = bus
        .call_method(
            Some("org.freedesktop.Notifications"),
            "/org/freedesktop/Notifications",
            Some("org.freedesktop.Notifications"),
            "GetCapabilities",
            &(),
        )
        .await;
    reply
        .ok()
        .and_then(|reply| reply.body().deserialize::<Vec<String>>().ok())
        .is_some_and(|capabilities| capabilities.iter().any(|said| said == "body-markup"))
}

/// Shows each toast on the desktop, through the session bus's
/// notification daemon. One at a time: a burst while no notification
/// daemon answers is a row of short failures, not as many stalls.
fn show_toasts(initial: NotificationSettings) -> Notifier {
    let (notifier, mut toasts) = Notifier::capturing(initial);
    tokio::spawn(async move {
        let mut bus = None;
        while let Some(toast) = toasts.recv().await {
            if bus.is_none() {
                bus = zbus::Connection::session().await.ok();
            }
            let markup = match &bus {
                Some(bus) => body_markup(bus).await,
                None => false,
            };
            let body = if markup {
                notify::as_markup(&toast.body)
            } else {
                toast.body.clone()
            };
            let shown = Notification::new()
                .appname("CtrlAssist")
                .summary(&toast.summary)
                .body(&body)
                .icon(toast.icon)
                .show_async()
                .await;
            if let Err(error) = shown {
                debug!(%error, summary = toast.summary, "a notification couldn't be shown");
            }
        }
    });
    notifier
}

/// What the tray needs to be told.
#[derive(Clone, Debug)]
pub struct TrayOptions {
    /// The daemon's socket.
    pub socket: PathBuf,
    /// The tray's own file, `tray.toml`: its notification switches.
    pub config: PathBuf,
    /// Whether the session bus is asked to start the daemon when none
    /// is running as the tray starts.
    pub autostart: bool,
}

/// Runs the tray until it is interrupted or quit from its menu.
///
/// # Errors
///
/// Fails if the socket's path can't be a zenoh endpoint. A
/// daemon that isn't running is not a failure: the tray waits for it.
pub async fn run(options: TrayOptions) -> Result<()> {
    // The name the bus starts a tray by, for a window that finds none,
    // taken before anything else: a tray that finds it held is a second
    // one, as the one a login starts beside one that outlived the last
    // session, and ends here, a second icon being no use to anyone. The
    // icon isn't under the name: the panel is told the connection's own.
    let name = bus::take(ctrlassist_protocol::TRAY_BUS_NAME, &options.socket).await;
    let daemon = DaemonClient::connect(&options.socket)
        .map_err(|error| anyhow!("connecting to {}: {error}", options.socket.display()))?;
    // With no daemon there, the session bus is asked for one, once, as
    // the tray starts, unless it was told not to: the client's connection
    // finds it as it comes. One that goes later is waited for, as
    // before.
    let (absent, at, autostart) = (daemon.clone(), options.socket.clone(), options.autostart);
    let asked = async move {
        if !autostart {
            return;
        }
        let absent = async {
            absent.wait_presence_known().await;
            !absent.is_available()
        };
        bus::ask_where_absent(ctrlassist_protocol::DAEMON_BUS_NAME, &at, absent).await;
    };
    if matches!(name, Taken::Held) {
        // Not before the daemon is asked for: the tray that is running
        // asked as it started and waits for one that went since, so a
        // login would otherwise leave that tray with no daemon.
        asked.await;
        info!("a tray is running already; this one ends");
        return Ok(());
    }
    tokio::spawn(asked);
    let (actions, clicked) = mpsc::unbounded_channel();
    let notifier = show_toasts(
        notify::load_settings(&options.config).unwrap_or_else(|error| {
            warn!(
                error = format!("{error:#}"),
                "the defaults are used instead"
            );
            NotificationSettings::default()
        }),
    );
    // Before the icon, which it doesn't need: the window reaches the
    // tray's switches on a desktop with no StatusNotifier host too.
    tokio::spawn(notify::serve_while_daemon(
        daemon.clone(),
        options.config.clone(),
        notifier.clone(),
    ));
    // With no StatusNotifier host the spawn still succeeds: the icon
    // registers if a host appears later, and notifications work meanwhile.
    // Only a failure of the session bus itself ends up here.
    let mut tray = PadTray::new(actions);
    // Beside the daemon's socket, in the user's runtime directory: made
    // again at each start, from the theme the desktop has then.
    if let Some(beside) = options.socket.parent() {
        tray.compose_icons(&beside.join("tray-icons"));
    }
    // The profile last used before this start, if it was kept.
    tray.target = notify::load_target(&options.config);
    // Under the connection's own name, which the watcher is told, and no
    // well-known one: a sandbox may not own a name outside its app's,
    // and a panel needs none.
    let handle = match tray
        .disable_dbus_name(true)
        .assume_sni_available(true)
        .spawn()
        .await
    {
        Ok(handle) => Handle::Desktop(handle),
        Err(error) => {
            warn!(%error, "the tray icon can't be shown; nothing to do but wait");
            tokio::signal::ctrl_c()
                .await
                .context("waiting to be stopped")?;
            return Ok(());
        }
    };
    info!(socket = %options.socket.display(), "the tray is up");
    let quit = Arc::new(Notify::new());
    tokio::spawn(follow(
        daemon.clone(),
        handle.clone(),
        notifier.clone(),
        StateWatcherConfig::default(),
    ));
    tokio::spawn(act(
        daemon,
        clicked,
        notifier,
        Arc::clone(&quit),
        Some(options.config.clone()),
        handle.clone(),
    ));
    tokio::select! {
        outcome = tokio::signal::ctrl_c() => outcome.context("waiting to be stopped")?,
        () = quit.notified() => {}
    }
    info!("the tray is stopping");
    // So that a window opened from here on is started a tray of its own.
    if let Taken::Ours(name) = name {
        name.release().await;
    }
    Ok(())
}
