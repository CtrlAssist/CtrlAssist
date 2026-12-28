//! The running profiles: a row for each setup from the daemon's mirror,
//! which the Profiles pane's STATUS group shows, and the banner for what
//! the daemon refuses of a setup. What the group asks a setup to do is
//! sent with what the pane asks of its profile, in `profiles`.

use ctrlassist::{Setup, interface};
use slint::{ComponentHandle, Model as _, ModelRc, SharedString, VecModel};
use tracing::warn;

use crate::{AppWindow, ErrorState, SetupNodeRow, SetupRow, Setups};

/// The rows, in name order.
#[must_use]
pub fn rows(setups: &[Setup]) -> Vec<SetupRow> {
    interface::listed_setups(setups)
        .into_iter()
        .map(|setup| {
            let nodes: Vec<SetupNodeRow> = setup
                .nodes
                .iter()
                .map(|node| SetupNodeRow {
                    name: SharedString::from(node.name.as_str()),
                    choices: ModelRc::new(VecModel::from(
                        interface::control_choices(setup, node)
                            .into_iter()
                            .map(|choice| SharedString::from(choice.name))
                            .collect::<Vec<_>>(),
                    )),
                    selected: i32::try_from(node.selected).unwrap_or(-1),
                })
                .collect();
            SetupRow {
                name: SharedString::from(setup.name.as_str()),
                phase: SharedString::from(setup.phase.as_str()),
                nodes: ModelRc::new(VecModel::from(nodes)),
            }
        })
        .collect()
}

/// Puts the rows on the window.
pub fn show(app: &AppWindow, mut rows: Vec<SetupRow>) {
    let setups = app.global::<Setups>();
    // In place, down to each setup's nodes and a node's choices: see
    // `models`.
    let current = setups.get_rows();
    for row in &mut rows {
        let Some(old) = current.iter().find(|old| old.name == row.name) else {
            continue;
        };
        let mut nodes: Vec<SetupNodeRow> = row.nodes.iter().collect();
        for node in &mut nodes {
            if let Some(old) = old.nodes.iter().find(|old| old.name == node.name) {
                node.choices =
                    crate::models::sync(&old.choices, node.choices.iter().collect(), |a, b| a == b);
            }
        }
        row.nodes = crate::models::sync(&old.nodes, nodes, |a, b| a.name == b.name);
    }
    setups.set_rows(crate::models::sync(&current, rows, |a, b| a.name == b.name));
}

/// The pane's banner for something the daemon refused of a setup, or
/// the empty one that clears it.
pub(crate) fn banner(outcome: Result<(), (String, ctrlassist::Error)>) -> ErrorState {
    match outcome {
        Ok(()) => ErrorState::default(),
        Err((what, error)) => {
            warn!(%error, what, "a request about a setup failed");
            ErrorState {
                kind: SharedString::from("setups"),
                tone: SharedString::from("error"),
                title: SharedString::from(what),
                message: SharedString::from(error.to_string()),
                action_label: SharedString::default(),
            }
        }
    }
}

/// Binds the link from a running profile's row in the sidebar to its
/// profile. It needs no daemon.
pub fn bind_links(app: &AppWindow, nav: &crate::nav::NavHandles) {
    let (weak, go_profile) = (app.as_weak(), nav.go_profile.clone());
    app.global::<Setups>().on_open(move |profile| {
        if let Some(app) = weak.upgrade() {
            go_profile(&app, profile);
        }
    });
}
