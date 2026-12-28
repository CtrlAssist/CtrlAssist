//! The web interface's page, as a browser runs it.
//!
//! For now it is the proof that the SDK's own client runs in a browser:
//! a `DaemonClient` carried by the bridge over a WebSocket to where the
//! page came from, with what it holds of the daemon written out as
//! text, in the interface model's words, again at each change. The
//! settings window's own Slint takes this place once its driver builds
//! for a browser.

#[cfg(target_family = "wasm")]
mod page {
    use std::fmt::Write as _;

    use ctrlassist::{DaemonClient, StateWatcher, StateWatcherConfig, interface};
    use wasm_bindgen::prelude::*;

    #[wasm_bindgen(start)]
    fn start() {
        wasm_bindgen_futures::spawn_local(follow());
    }

    /// Follows the daemon for as long as the page is open.
    async fn follow() {
        let Some(window) = web_sys::window() else {
            return;
        };
        let host = window.location().host().unwrap_or_default();
        let states = ctrlassist_bridge::web::connect(format!("ws://{host}/bridge"));
        let client = DaemonClient::with_states(states);
        let mut watcher = StateWatcher::new(&client, None, StateWatcherConfig::default());
        loop {
            show(&held(&client));
            if watcher.next().await.is_none() {
                return;
            }
        }
    }

    /// What the client holds now, as text.
    fn held(client: &DaemonClient) -> String {
        let health = interface::health(
            interface::Presence::read(client.is_presence_known(), client.is_available()),
            client.service_info().map(|info| info.version).as_deref(),
        );
        let snapshot = client.snapshot();
        let mut text = format!("Daemon: {health:?}\n");
        // Writing to a string doesn't fail.
        let _ = writeln!(text, "\nProfiles");
        for name in interface::listed_profiles(&snapshot.profiles, &snapshot.setups, []) {
            let setup = snapshot.setups.iter().find(|setup| setup.name == name);
            let profile = snapshot
                .profiles
                .iter()
                .find(|profile| profile.name == name);
            let line = match (setup, profile) {
                (Some(setup), _) => interface::setup_line(setup),
                (None, Some(profile)) => interface::profile_line(interface::profile_status(
                    profile,
                    &snapshot.setups,
                    &snapshot.pads,
                )),
                (None, None) => String::new(),
            };
            let _ = writeln!(text, "  {name}: {line}");
        }
        let _ = writeln!(text, "\nPads");
        for pad in interface::listed_pads(&snapshot.pads) {
            let _ = writeln!(text, "  {}", interface::pad_value(pad));
        }
        for pad in interface::listed_virtual_pads(&snapshot.setups, &snapshot.identities) {
            let _ = writeln!(text, "  {} (virtual, of {})", pad.name, pad.setup.name);
        }
        text
    }

    fn show(text: &str) {
        let held = web_sys::window()
            .and_then(|window| window.document())
            .and_then(|document| document.get_element_by_id("held"));
        if let Some(held) = held {
            held.set_text_content(Some(text));
        }
    }
}
