//! The running profiles: a row for each of the daemon's setups, as the
//! Profiles pane's STATUS group shows it. What the group does with them
//! is tested with that pane.

use ctrlassist::{Phase, Setup, SetupNode, SetupSink, SetupSource};
use ctrlassist_gui::setups;
use slint::Model as _;

fn setup(name: &str, phase: Phase) -> Setup {
    Setup {
        name: name.to_string(),
        start: 1,
        phase,
        reason: (phase == Phase::Failed).then(|| "a virtual pad refused a write".to_string()),
        sources: vec![
            SetupSource {
                name: "assist".to_string(),
                pad: Some("address:1a:2b:3c:4d:5e:da".to_string()),
                present: phase != Phase::Held,
                no_card: false,
            },
            SetupSource {
                name: "primary".to_string(),
                pad: Some("address:0a:1b:2c:3d:4e:14".to_string()),
                present: true,
                no_card: false,
            },
        ],
        sinks: vec![SetupSink {
            battery: None,
            name: "virtual".to_string(),
            identity: "dualsense".to_string(),
            bluetooth: false,
            node: Some("/dev/input/event261".to_string()),
            speakers: Vec::new(),
            microphones: Vec::new(),
            haptics: Vec::new(),
        }],
        nodes: vec![SetupNode {
            name: "mux".to_string(),
            choices: vec!["primary".to_string(), "assist".to_string()],
            selected: 0,
        }],
        behind: None,
    }
}

#[test]
fn rows_say_what_each_setup_is_in_and_its_selections() {
    let all = [
        setup("couch", Phase::Running),
        setup("attic", Phase::Held),
        setup("den", Phase::Failed),
    ];
    let rows = setups::rows(&all);
    let names: Vec<&str> = rows.iter().map(|row| row.name.as_str()).collect();
    assert_eq!(names, ["attic", "couch", "den"]);

    let couch = &rows[1];
    let node = couch.nodes.row_data(0).unwrap();
    assert_eq!(node.selected, 0);
    assert_eq!(node.choices.row_count(), 2);

    // Each says what its setup is in, for the sidebar's rows.
    let phases: Vec<&str> = rows.iter().map(|row| row.phase.as_str()).collect();
    assert_eq!(phases, ["held", "running", "failed"]);
}
