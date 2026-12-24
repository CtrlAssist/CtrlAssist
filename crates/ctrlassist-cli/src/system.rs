//! `ctrlassist system`: device access put on the system, and taken away.

use std::io::{self, Write};

use anyhow::Result;
use ctrlassist_cli::System;
use ctrlassist_daemon::system::{self, Changed};

pub(crate) fn run(command: &System) -> Result<()> {
    let mut out = io::stdout().lock();
    match command {
        System::Install => said(
            &mut out,
            &system::install()?,
            ("Wrote", "Everything was in place already."),
            "The person at the machine can now make virtual pads. Start your profile again.",
        ),
        System::Remove => said(
            &mut out,
            &system::remove()?,
            ("Removed", "There was nothing to remove."),
            "Access already given may last until the next restart.",
        ),
    }
}

/// Says what was `changed`, `(did, nothing)` being the words for a file
/// and for none, and `then` once it is all in effect.
fn said(
    out: &mut impl Write,
    changed: &Changed,
    (did, nothing): (&str, &str),
    then: &str,
) -> Result<()> {
    for file in &changed.files {
        writeln!(out, "{did} {}", file.display())?;
    }
    if changed.files.is_empty() {
        writeln!(out, "{nothing}")?;
    }
    for waiting in &changed.waiting {
        writeln!(out, "Not yet: {waiting}")?;
    }
    if !changed.waiting.is_empty() {
        writeln!(out, "Restart the machine for the rest to take effect.")?;
    } else if !changed.files.is_empty() {
        writeln!(out, "{then}")?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn text(files: &[&str], waiting: &[&str]) -> String {
        let changed = Changed {
            files: files.iter().map(Into::into).collect(),
            waiting: waiting.iter().map(ToString::to_string).collect(),
        };
        let mut out = Vec::new();
        said(&mut out, &changed, ("Wrote", "Nothing."), "Done.").unwrap();
        String::from_utf8(out).unwrap()
    }

    #[test]
    fn what_changed_is_said_and_what_waits_for_a_restart() {
        assert_eq!(
            text(&["/etc/a", "/etc/b"], &[]),
            "Wrote /etc/a\nWrote /etc/b\nDone.\n"
        );
        assert_eq!(text(&[], &[]), "Nothing.\n");
        assert_eq!(
            text(&["/etc/a"], &["no udev"]),
            "Wrote /etc/a\nNot yet: no udev\nRestart the machine for the rest to take effect.\n"
        );
    }
}
