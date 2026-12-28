//! Logging for every service: the journal when one runs as a service,
//! the terminal when a person runs it.

use tracing_log::LogTracer;
use tracing_subscriber::{EnvFilter, fmt, layer::SubscriberExt};

/// Initialize tracing, with the `log` records of dependencies that don't
/// use tracing carried over to it.
///
/// `identifier` is the journal's `SYSLOG_IDENTIFIER`: the daemon shares
/// the `ctrlassist` binary with the clients, so the process name can't
/// tell its entries apart, and `journalctl -t` filters by this.
///
/// `directives` are filter strings such as `"zbus=warn"`: the service's
/// own choices over what every service logs, errors from any crate and
/// `info` from the workspace's. `RUST_LOG` overrides all of it when set.
///
/// Where the entries go depends on whether stderr is a terminal:
/// - not a terminal, with the journal reachable: the journal alone, with
///   structured fields and no second timestamp;
/// - not a terminal, no journal: stderr without timestamps;
/// - a terminal: stderr with timestamps, and the journal too if there.
///
/// # Install order (load-bearing)
///
/// `LogTracer` is installed *before* `set_global_default` because
/// `tracing-subscriber`'s `SubscriberInitExt::init()` / `set_default()`
/// auto-install a `LogTracer` of their own when the `tracing-log`
/// feature is enabled, and only one `LogTracer` can win globally. We use
/// `tracing::subscriber::set_global_default` instead, which doesn't
/// touch `LogTracer`, leaving ours intact.
///
/// # Errors
///
/// Fails if a directive doesn't parse or a logger is already installed.
pub fn init(identifier: &str, directives: &[&str]) -> anyhow::Result<()> {
    LogTracer::init()?;

    let env_filter = if std::env::var_os("RUST_LOG").is_some() {
        EnvFilter::from_default_env()
    } else {
        default_filter(directives)?
    };

    let interactive = std::io::IsTerminal::is_terminal(&std::io::stderr());
    let journald_layer = tracing_journald::layer()
        .ok()
        .map(|layer| layer.with_syslog_identifier(identifier.to_owned()));

    let subscriber = tracing_subscriber::registry().with(env_filter);
    match (interactive, journald_layer) {
        (true, journald) => {
            tracing::subscriber::set_global_default(subscriber.with(fmt::layer()).with(journald))?;
        }
        (false, Some(journald)) => {
            tracing::subscriber::set_global_default(subscriber.with(journald))?;
        }
        (false, None) => {
            tracing::subscriber::set_global_default(subscriber.with(fmt::layer().without_time()))?;
        }
    }
    Ok(())
}

/// What every service logs with `RUST_LOG` unset, before its own
/// directives: errors from any crate, and `info` from the workspace's.
/// A directive's target matches by prefix, so `ctrlassist` covers every
/// `ctrlassist_*` crate and the client library: a warning from either
/// reaches the journal whichever service it runs in.
const SHARED_DEFAULTS: [&str; 2] = ["error", "ctrlassist=info"];

/// The filter for a service started with `RUST_LOG` unset:
/// [`SHARED_DEFAULTS`], then the service's `directives`. The more
/// specific target wins wherever two directives cover an event, so a
/// service's directive for one crate overrides the shared level for it.
fn default_filter(directives: &[&str]) -> anyhow::Result<EnvFilter> {
    let directives = SHARED_DEFAULTS
        .iter()
        .chain(directives)
        .copied()
        .collect::<Vec<_>>()
        .join(",");
    Ok(EnvFilter::builder().parse(directives)?)
}

#[cfg(test)]
mod tests {
    use std::sync::{Arc, Mutex};

    use tracing::{Event, Level, Subscriber};
    use tracing_subscriber::layer::{Context, Layer, SubscriberExt};

    use super::default_filter;

    /// Records the target and level of each event the filter lets by.
    struct Passed(Arc<Mutex<Vec<(String, Level)>>>);

    impl<S: Subscriber> Layer<S> for Passed {
        fn on_event(&self, event: &Event<'_>, _: Context<'_, S>) {
            let metadata = event.metadata();
            self.0
                .lock()
                .unwrap()
                .push((metadata.target().to_owned(), *metadata.level()));
        }
    }

    /// The targets and levels of the events that pass the filter a
    /// service giving `directives` gets, out of one of each kind.
    fn passed(directives: &[&str]) -> Vec<(String, Level)> {
        let passed = Arc::new(Mutex::new(Vec::new()));
        let subscriber = tracing_subscriber::registry()
            .with(default_filter(directives).unwrap())
            .with(Passed(passed.clone()));
        tracing::subscriber::with_default(subscriber, || {
            tracing::warn!(target: "ctrlassist::lifetime", "the client library's warning");
            tracing::warn!(target: "ctrlassist_protocol::serve", "the protocol crate's warning");
            tracing::info!(target: "ctrlassist_daemon::service", "a workspace crate's info");
            tracing::debug!(target: "ctrlassist_protocol::serve", "a workspace crate's debug");
            tracing::debug!(target: "ctrlassist_tray", "the tray's debug");
            tracing::error!(target: "zenoh::net", "another crate's error");
            tracing::warn!(target: "zenoh::net", "another crate's warning");
            tracing::warn!(target: "zbus::connection", "zbus's warning");
            tracing::info!(target: "zbus::connection", "zbus's info");
        });
        let passed = passed.lock().unwrap();
        passed.clone()
    }

    fn named(passed: &[(String, Level)]) -> Vec<(&str, Level)> {
        passed
            .iter()
            .map(|(target, level)| (target.as_str(), *level))
            .collect()
    }

    /// A service that names no crate of the workspace still logs their
    /// warnings and infos: the client library and the protocol crate run
    /// inside the tray and the window. Other crates stay at errors unless
    /// the service says otherwise.
    #[test]
    fn the_default_filter_takes_info_from_every_workspace_crate() {
        assert_eq!(
            named(&passed(&["zbus=warn"])),
            [
                ("ctrlassist::lifetime", Level::WARN),
                ("ctrlassist_protocol::serve", Level::WARN),
                ("ctrlassist_daemon::service", Level::INFO),
                ("zenoh::net", Level::ERROR),
                ("zbus::connection", Level::WARN),
            ]
        );
    }

    /// A service's directive for one workspace crate goes over the shared
    /// level for that crate alone.
    #[test]
    fn a_services_directive_overrides_the_shared_level_for_its_target() {
        assert_eq!(
            named(&passed(&["ctrlassist_tray=debug"])),
            [
                ("ctrlassist::lifetime", Level::WARN),
                ("ctrlassist_protocol::serve", Level::WARN),
                ("ctrlassist_daemon::service", Level::INFO),
                ("ctrlassist_tray", Level::DEBUG),
                ("zenoh::net", Level::ERROR),
            ]
        );
    }
}
