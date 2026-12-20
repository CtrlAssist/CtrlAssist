//! The tray started at login, where the window is what sees to it: in a
//! Flatpak, which has no unit to do it. The desktop's Background portal
//! writes an autostart entry for one command, the tray, which asks the
//! session bus for the daemon as it starts.
//!
//! The portal can't be asked whether the entry is there: a request sets
//! what it asks for. So the setting is the window's own, in its
//! preferences, and the portal is asked for what it says each time it
//! changes and each time the window opens.

use std::cell::Cell;
use std::path::Path;
use std::rc::Rc;

use ashpd::desktop::background::Background;
use gettextrs::gettext;
use slint::ComponentHandle;
use tracing::{info, warn};

use crate::couch::{Prefs, PrefsWriter};
use crate::toast::show_toast;
use crate::{AppWindow, Login};

/// What the desktop runs at login: the tray, by the name the Flatpak has
/// it under.
const COMMAND: [&str; 3] = ["ctrlassist", "service", "tray"];

/// Whether the window is in a Flatpak, by the file Flatpak puts at
/// `root` in every sandbox. Elsewhere a package's units start the tray,
/// and the switch isn't offered.
fn offered_at(root: &Path) -> bool {
    root.join(".flatpak-info").exists()
}

/// Asks the desktop to start the tray at login, or to stop doing so,
/// and returns what it then does.
async fn ask(start: bool) -> ashpd::Result<bool> {
    let reason = gettext("Start the CtrlAssist tray when you log in");
    let answer = Background::request()
        .reason(reason.as_str())
        .auto_start(start)
        .command(COMMAND)
        .dbus_activatable(false)
        .send()
        .await?
        .response()?;
    Ok(answer.auto_start())
}

/// Shows the switch where it is offered, asks the desktop for what the
/// kept setting says, and binds the switch: a change is kept, shown and
/// asked for, and a desktop that doesn't take it is said in a toast.
pub(crate) fn wire(app: &AppWindow, prefs: &Rc<Cell<Prefs>>, writer: &Rc<PrefsWriter>) {
    let global = app.global::<Login>();
    let offered = offered_at(Path::new("/"));
    global.set_offered(offered);
    if !offered {
        return;
    }
    let start = prefs.get().start_at_login;
    global.set_start(start);
    // One task asks, one request at a time and the latest setting last:
    // two requests out together could reach the desktop in either order,
    // and leave it with the one the switch no longer shows. The first is
    // the window's own, as it opens: an entry removed elsewhere is put
    // back while the switch is on, and one left behind is removed while
    // it is off. Only what the person set is said in a toast.
    let (wanted, mut wants) = tokio::sync::watch::channel(start);
    let weak = app.as_weak();
    tokio::spawn(async move {
        let mut by_the_person = false;
        loop {
            let start = *wants.borrow_and_update();
            let said = match ask(start).await {
                Ok(set) if set == start => {
                    info!(start, "the desktop took the start at login");
                    None
                }
                Ok(set) => {
                    warn!(
                        start,
                        set, "the desktop answered the start at login otherwise"
                    );
                    Some(gettext("Your desktop didn't take that"))
                }
                Err(error) => {
                    warn!(%error, start, "the desktop didn't take the start at login");
                    Some(
                        gettext("Your desktop didn't take that: {0}")
                            .replace("{0}", &error.to_string()),
                    )
                }
            };
            if let Some(said) = said.filter(|_| by_the_person) {
                show_toast(weak.clone(), &said);
            }
            // The switch lives as long as the window.
            if wants.changed().await.is_err() {
                break;
            }
            by_the_person = true;
        }
    });
    let (weak, prefs, writer) = (app.as_weak(), Rc::clone(prefs), Rc::clone(writer));
    global.on_start_changed(move |start| {
        let mut current = prefs.get();
        current.start_at_login = start;
        prefs.set(current);
        writer.send(current);
        if let Some(app) = weak.upgrade() {
            app.global::<Login>().set_start(start);
        }
        // Only a closed channel refuses, and the task runs as long as
        // the runtime.
        let _ = wanted.send(start);
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The switch is offered where Flatpak's file is, and nowhere else.
    #[test]
    fn the_switch_is_offered_only_in_a_flatpak() {
        let root = tempfile::tempdir().unwrap();
        assert!(!offered_at(root.path()));
        std::fs::write(root.path().join(".flatpak-info"), "[Application]\n").unwrap();
        assert!(offered_at(root.path()));
    }
}
