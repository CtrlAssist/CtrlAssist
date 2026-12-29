//! `start`, `stop`, `select`, `reload` and `setups`: running a kept
//! profile, changing what runs, and what is running.

use std::io::{self, Write};
use std::path::Path;

use anyhow::Result;
use ctrlassist::{Audio, Setup, SetupSink};

use crate::pads::{connect, hydrated, printable, table};

pub(crate) async fn start(socket: &Path, profile: &str) -> Result<()> {
    let (client, _watcher) = connect(socket).await?;
    client.start_setup(profile).await?;
    Ok(())
}

pub(crate) async fn stop(socket: &Path, setup: &str) -> Result<()> {
    let (client, _watcher) = connect(socket).await?;
    client.stop_setup(setup).await?;
    Ok(())
}

pub(crate) async fn reload(socket: &Path) -> Result<()> {
    let (client, _watcher) = connect(socket).await?;
    let reloaded = client.reload().await?;
    let mut out = io::stdout();
    if reloaded == Default::default() {
        writeln!(out, "nothing changed")?;
    }
    // A problem quotes the profile's own text, which a terminal would
    // obey; names are filtered too, as they come from files' names.
    for name in &reloaded.changed {
        writeln!(out, "{}: read again", printable(name))?;
    }
    for name in &reloaded.removed {
        writeln!(out, "{}: gone", printable(name))?;
    }
    for name in &reloaded.updating {
        writeln!(
            out,
            "{}: its running setup is taking it up",
            printable(name)
        )?;
    }
    for profile in &reloaded.wrong {
        if let Some(problem) = &profile.problem {
            writeln!(
                out,
                "{}: wrong, so it can't be run: {}",
                printable(&profile.name),
                printable(&problem.to_string())
            )?;
        }
    }
    Ok(())
}

pub(crate) async fn select(
    socket: &Path,
    setup: &str,
    node: &str,
    choice: Option<&str>,
) -> Result<()> {
    let (client, _watcher) = connect(socket).await?;
    client.select_choice(setup, node, choice).await?;
    Ok(())
}

/// A virtual pad as its row says it: what it presents itself as, its
/// node once it is made, and the battery it says it has where it says
/// one.
fn made_as(sink: &SetupSink) -> String {
    let node = sink.node.as_deref().unwrap_or("(not made)");
    match sink.battery {
        Some(battery) => format!("{} at {node}, battery {battery}", sink.identity),
        None => format!("{} at {node}", sink.identity),
    }
}

/// Where the audio of one of `setup`'s virtual pads goes, as the parts
/// listed under it: none for what reaches no pad now. A pad with no sound
/// card is said to have none, and everything to be silent while there is
/// no audio at all, for which `status` says why.
fn audio_parts(setup: &Setup, sink: &SetupSink, audio: Option<&Audio>) -> Vec<(String, String)> {
    let silent = matches!(audio, Some(Audio::Off { .. }));
    [
        ("speaker", "to", &sink.speakers),
        ("microphone", "from", &sink.microphones),
        ("haptics", "to", &sink.haptics),
    ]
    .into_iter()
    .filter(|(_, _, pads)| !pads.is_empty())
    .map(|(part, way, pads)| {
        let pads: Vec<String> = pads
            .iter()
            .map(|pad| {
                let mut sources = setup.sources.iter();
                if sources.any(|source| source.name == *pad && source.no_card) {
                    format!("{pad} (no sound card)")
                } else {
                    pad.clone()
                }
            })
            .collect();
        let off = if silent { " (audio is off)" } else { "" };
        (
            format!("{part} of {}", sink.name),
            format!("{way} {}{off}", pads.join(", ")),
        )
    })
    .collect()
}

/// What a setup is in, why if it says, and why it runs another text
/// of its profile than is kept, for as long as it does. The reasons
/// quote a profile's text and a pad's name, which a terminal would
/// obey.
fn phase_of(setup: &Setup) -> String {
    let mut phase = setup.phase.as_str().to_string();
    if let Some(reason) = &setup.reason {
        phase = format!("{phase}: {}", printable(reason));
    }
    if let Some(behind) = &setup.behind {
        phase = format!("{phase}; runs an older version: {}", printable(behind));
    }
    phase
}

pub(crate) async fn setups(socket: &Path, json: bool) -> Result<()> {
    let client = hydrated(socket).await?;
    let setups = client.list_setups()?;
    if json {
        writeln!(io::stdout(), "{}", serde_json::to_string(&setups)?)?;
        return Ok(());
    }
    if setups.is_empty() {
        writeln!(io::stdout(), "no setups exist")?;
        return Ok(());
    }
    let audio = client.daemon_state()?.map(|state| state.audio);
    // One row per pad and per virtual pad, under the setup they are in.
    let mut rows: Vec<[String; 4]> = Vec::new();
    for setup in &setups {
        rows.push([
            setup.name.clone(),
            phase_of(setup),
            String::new(),
            String::new(),
        ]);
        for source in &setup.sources {
            let pad = match (&source.pad, source.present) {
                (Some(pad), true) => printable(pad),
                (Some(pad), false) => format!("{} (missing)", printable(pad)),
                (None, _) => "(waiting for a pad that fits)".to_string(),
            };
            rows.push([
                String::new(),
                String::new(),
                format!("pad {}", source.name),
                pad,
            ]);
        }
        for node in &setup.nodes {
            let choices: Vec<String> = node
                .choices
                .iter()
                .enumerate()
                .map(|(index, choice)| {
                    if index == node.selected {
                        format!("[{choice}]")
                    } else {
                        choice.clone()
                    }
                })
                .collect();
            rows.push([
                String::new(),
                String::new(),
                format!("node {}", node.name),
                choices.join(" "),
            ]);
        }
        for sink in &setup.sinks {
            rows.push([
                String::new(),
                String::new(),
                format!("virtual pad {}", sink.name),
                made_as(sink),
            ]);
            for (part, pads) in audio_parts(setup, sink, audio.as_ref()) {
                rows.push([String::new(), String::new(), part, pads]);
            }
        }
    }
    table(["SETUP", "PHASE", "PART", "IS"], &rows)?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use ctrlassist::{Phase, SetupSource};

    use super::*;

    #[test]
    fn a_virtual_pad_is_said_by_what_it_is_where_it_is_and_its_battery() {
        let sink = |node: Option<&str>, battery| SetupSink {
            battery,
            name: "virtual".to_string(),
            identity: "dualsense".to_string(),
            bluetooth: false,
            node: node.map(str::to_string),
            speakers: Vec::new(),
            microphones: Vec::new(),
            haptics: Vec::new(),
        };
        assert_eq!(made_as(&sink(None, None)), "dualsense at (not made)");
        assert_eq!(
            made_as(&sink(Some("/dev/input/event27"), None)),
            "dualsense at /dev/input/event27"
        );
        let low = ctrlassist::Battery {
            percent: 25,
            state: ctrlassist::BatteryState::Charging,
        };
        assert_eq!(
            made_as(&sink(Some("/dev/input/event27"), Some(low))),
            "dualsense at /dev/input/event27, battery 25%, charging"
        );
    }

    #[test]
    fn a_virtual_pad_s_audio_is_said_by_where_it_reaches() {
        let pads = |names: &[&str]| names.iter().map(ToString::to_string).collect();
        let source = |name: &str, no_card| SetupSource {
            name: name.to_string(),
            pad: Some(format!("address:{name}")),
            present: true,
            no_card,
        };
        let sink = SetupSink {
            battery: None,
            name: "virtual".to_string(),
            identity: "xbox".to_string(),
            bluetooth: false,
            node: None,
            speakers: pads(&["primary", "assist"]),
            microphones: Vec::new(),
            haptics: pads(&["primary"]),
        };
        let setup = Setup {
            name: "couch".to_string(),
            start: 1,
            phase: Phase::Running,
            reason: None,
            sources: vec![source("primary", false), source("assist", true)],
            sinks: vec![sink.clone()],
            nodes: Vec::new(),
            behind: None,
        };
        assert_eq!(phase_of(&setup), "running");
        let owing = Setup {
            reason: Some("a pad left".to_string()),
            behind: Some("the pad is in use".to_string()),
            ..setup.clone()
        };
        assert_eq!(
            phase_of(&owing),
            "running: a pad left; runs an older version: the pad is in use"
        );
        let parts = |audio: Audio| audio_parts(&setup, &sink, Some(&audio));
        let part = |part: &str, pads: &str| (part.to_string(), pads.to_string());
        assert_eq!(
            parts(Audio::On),
            [
                part("speaker of virtual", "to primary, assist (no sound card)"),
                part("haptics of virtual", "to primary"),
            ]
        );
        let off = parts(Audio::Off {
            reason: "PipeWire went away".to_string(),
        });
        assert_eq!(
            off[1],
            part("haptics of virtual", "to primary (audio is off)")
        );
    }
}
