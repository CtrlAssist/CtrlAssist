//! `diagnostics`: the bundle for a bug report, which the settings
//! window's About pane copies, printed.

use std::io::{self, Write};
use std::path::Path;

use anyhow::Result;
use ctrlassist::DaemonClient;
use ctrlassist_diagnostic::{Inputs, MadeBy};

/// Prints the diagnostic bundle. It is printed whatever is found: with
/// no daemon on `socket`, or no socket to ask on, the bundle says so and
/// holds this side alone, since a daemon that isn't running may be what
/// is being reported. No daemon is started for it.
pub(crate) async fn diagnostics(socket: Option<&Path>) -> Result<()> {
    // A socket whose path zenoh can't name has no daemon to be reached
    // by, which is what the bundle then says.
    let client = socket.and_then(|socket| DaemonClient::connect(socket).ok());
    let inputs = Inputs::collect(client.as_ref(), MadeBy::Cli).await;
    writeln!(io::stdout(), "{}", ctrlassist_diagnostic::bundle(&inputs))?;
    Ok(())
}
