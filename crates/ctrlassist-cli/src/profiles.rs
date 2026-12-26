//! `profile`: the profiles the daemon keeps, read from its published
//! state, and written only through it.

use std::io::{self, Write};
use std::path::Path;

use anyhow::{Context, Result, anyhow, bail};
use ctrlassist_cli::Profile;

use crate::pads::{connect, follow, hydrated, printable, table};

fn read(file: &Path) -> Result<String> {
    std::fs::read_to_string(file).with_context(|| format!("reading {}", file.display()))
}

pub(crate) async fn run(socket: &Path, command: Profile) -> Result<()> {
    match command {
        Profile::List { json } => {
            let profiles = hydrated(socket).await?.list_profiles()?;
            if json {
                writeln!(io::stdout(), "{}", serde_json::to_string(&profiles)?)?;
            } else if profiles.is_empty() {
                writeln!(io::stdout(), "no profiles are kept")?;
            } else {
                let rows: Vec<[String; 2]> = profiles
                    .iter()
                    .map(|profile| {
                        // Wrong, or its pads still to choose, or neither.
                        let problem = match (&profile.problem, profile.unset.as_slice()) {
                            (Some(problem), _) => printable(&problem.to_string()),
                            (None, []) => String::new(),
                            (None, unset) => format!("not set up: choose {}", unset.join(", ")),
                        };
                        [profile.name.clone(), problem]
                    })
                    .collect();
                table(["NAME", "PROBLEM"], &rows)?;
            }
        }
        Profile::Show { name } => {
            let Some(profile) = hydrated(socket).await?.profile(&name)? else {
                bail!("no profile is called {name}");
            };
            write!(io::stdout(), "{}", profile.toml)?;
        }
        Profile::Validate { file } => {
            let toml = read(&file)?;
            // It changes nothing, so it starts no daemon to ask.
            let (client, _watcher) = follow(socket, false).await?;
            if let Some(problem) = client.validate_profile(&toml).await? {
                bail!("{}: {}", file.display(), printable(&problem.to_string()));
            }
        }
        Profile::Put { file, name } => {
            let toml = read(&file)?;
            let name = match name {
                Some(name) => name,
                None => file
                    .file_stem()
                    .and_then(|stem| stem.to_str())
                    .map(str::to_string)
                    .ok_or_else(|| {
                        anyhow!(
                            "{} has no name to take; give one with --name",
                            file.display()
                        )
                    })?,
            };
            let (client, _watcher) = connect(socket).await?;
            let kept = client.put_profile(&name, &toml).await?;
            // What came of it for a setup running the profile, which
            // the daemon has take the change up; nothing for one kept
            // that nothing runs.
            let said = kept_line(&kept);
            if let Some(said) = said {
                writeln!(io::stdout(), "{}: {said}", printable(&name))?;
            }
        }
        Profile::Delete { name } => {
            let (client, _watcher) = connect(socket).await?;
            client.delete_profile(&name).await?;
        }
    }
    Ok(())
}

/// What keeping a profile did to a setup running it, which the daemon
/// has take the change up; nothing for one kept that nothing runs.
fn kept_line(kept: &ctrlassist::PutReport) -> Option<String> {
    match (&kept.taken, &kept.untaken) {
        (_, Some(why)) => Some(format!(
            "kept, and its setup runs what it had: {}",
            printable(&why.message)
        )),
        (Some(taken), None) if taken.disruptive => {
            Some("restarted: games saw the virtual pads disconnect and connect".to_string())
        }
        (Some(_), None) => Some("applied without a game noticing".to_string()),
        (None, None) => None,
    }
}

#[cfg(test)]
mod tests {
    use ctrlassist::{PutReport, UpdateReport};
    use ctrlassist_protocol::error::{ErrorCode, WireError};

    use super::*;

    #[test]
    fn keeping_a_profile_says_what_it_did_to_a_setup_running_it() {
        let taken = |disruptive| PutReport {
            taken: Some(UpdateReport {
                disruptive,
                start: 2,
            }),
            ..PutReport::default()
        };
        assert_eq!(kept_line(&PutReport::default()), None);
        assert_eq!(
            kept_line(&taken(false)).as_deref(),
            Some("applied without a game noticing")
        );
        assert!(kept_line(&taken(true)).unwrap().starts_with("restarted: "));
        let untaken = PutReport {
            untaken: Some(WireError {
                code: ErrorCode::PadInUse,
                message: "the pad is part of the setup solo".to_string(),
            }),
            ..PutReport::default()
        };
        assert_eq!(
            kept_line(&untaken).as_deref(),
            Some("kept, and its setup runs what it had: the pad is part of the setup solo")
        );
    }
}
