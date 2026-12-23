//! The tray started at login, where the window is what sees to it: in a
//! Flatpak and from an AppImage, neither of which has a unit installed to
//! do it. For a Flatpak the desktop's Background portal writes an
//! autostart entry for one command, the tray, which asks the session bus
//! for the daemon as it starts. For an AppImage, which no portal answers,
//! the entry is written here.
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
use tokio::sync::watch;
use tracing::{info, warn};

use crate::couch::{Prefs, PrefsWriter};
use crate::toast::show_toast;
use crate::{AppWindow, Login};

/// What the desktop runs at login: the tray, by the name the Flatpak has
/// it under.
const COMMAND: [&str; 3] = ["ctrlassist", "service", "tray"];

/// What came of asking the desktop: whether it then starts the tray at
/// login, or why it couldn't be asked.
type Asked = Result<bool, String>;

/// Whether the window is in a Flatpak, by the file Flatpak puts at
/// `root` in every sandbox.
fn is_flatpak(root: &Path) -> bool {
    root.join(".flatpak-info").exists()
}

/// Asks the desktop to start the tray at login, or to stop doing so.
/// The portal answers only an app in a sandbox, so no test reaches this:
/// it is run from a bundle.
async fn ask(start: bool) -> Asked {
    let reason = gettext("Start the CtrlAssist tray when you log in");
    let sent = Background::request()
        .reason(reason.as_str())
        .auto_start(start)
        .command(COMMAND)
        .dbus_activatable(false)
        .send()
        .await;
    let answer = sent
        .and_then(|request| request.response())
        .map_err(|error| error.to_string())?;
    Ok(answer.auto_start())
}

/// Writes or removes the AppImage's autostart entry.
async fn ask_appimage(start: bool) -> Asked {
    ctrlassist_daemon::appimage::start_at_login(start)
        .map(|()| start)
        .map_err(|error| format!("{error:#}"))
}

/// What to tell the person of a desktop that was asked for `start` and
/// didn't take it, and nothing of one that did.
fn not_taken(start: bool, asked: &Asked) -> Option<String> {
    match asked {
        Ok(set) if *set == start => {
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
            Some(gettext("Your desktop didn't take that: {0}").replace("{0}", error))
        }
    }
}

/// Asks the desktop, through `ask`, for what `wants` holds, now and at
/// each change, until the switch that sends the changes is gone: one
/// request at a time and the latest setting last, since two requests
/// out together could reach the desktop in either order and leave it
/// with the one the switch no longer shows. The first is the window's
/// own, as it opens: an entry removed elsewhere is put back while the
/// switch is on, and one left behind is removed while it is off. Only
/// what the person set is told them, through `say`, when it isn't taken.
async fn keep_asked<A, F>(mut wants: watch::Receiver<bool>, ask: A, say: impl Fn(&str))
where
    A: Fn(bool) -> F,
    F: Future<Output = Asked>,
{
    let mut by_the_person = false;
    loop {
        let start = *wants.borrow_and_update();
        let said = not_taken(start, &ask(start).await);
        if let Some(said) = said.filter(|_| by_the_person) {
            say(&said);
        }
        if wants.changed().await.is_err() {
            break;
        }
        by_the_person = true;
    }
}

/// Shows the switch where it is offered, asks the desktop for what the
/// kept setting says, and binds the switch: a change is kept, shown and
/// asked for, and a desktop that doesn't take it is said in a toast.
/// `from_appimage` is whether the tray the session starts is that of the
/// AppImage the window is run from. Elsewhere a package's units start the
/// tray, and the switch isn't offered.
pub(crate) fn wire(
    app: &AppWindow,
    prefs: &Rc<Cell<Prefs>>,
    writer: &Rc<PrefsWriter>,
    from_appimage: bool,
) {
    if from_appimage && ctrlassist_daemon::appimage::can_start_at_login() {
        wire_with(app, prefs, writer, true, ask_appimage);
    } else {
        wire_with(app, prefs, writer, is_flatpak(Path::new("/")), ask);
    }
}

/// [`wire`], told whether the switch is `offered` and how to `ask` the
/// desktop.
fn wire_with<A, F>(
    app: &AppWindow,
    prefs: &Rc<Cell<Prefs>>,
    writer: &Rc<PrefsWriter>,
    offered: bool,
    ask: A,
) where
    A: Fn(bool) -> F + Send + 'static,
    F: Future<Output = Asked> + Send + 'static,
{
    let global = app.global::<Login>();
    global.set_offered(offered);
    if !offered {
        return;
    }
    let start = prefs.get().start_at_login;
    global.set_start(start);
    let (wanted, wants) = watch::channel(start);
    let weak = app.as_weak();
    tokio::spawn(keep_asked(wants, ask, move |said| {
        show_toast(weak.clone(), said);
    }));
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
    use std::collections::VecDeque;
    use std::sync::{Arc, Mutex};
    use std::time::Duration;

    use tokio::sync::{Semaphore, mpsc};

    use super::*;

    /// A Flatpak is told by its file.
    #[test]
    fn a_flatpak_is_known_by_its_file() {
        let root = tempfile::tempdir().unwrap();
        assert!(!is_flatpak(root.path()));
        std::fs::write(root.path().join(".flatpak-info"), "[Application]\n").unwrap();
        assert!(is_flatpak(root.path()));
    }

    /// A desktop that did as asked is said nothing of; one that answered
    /// otherwise, or couldn't be asked, is, with its reason where it
    /// gave one.
    #[test]
    fn only_a_desktop_that_didnt_take_it_is_told_of() {
        assert_eq!(not_taken(true, &Ok(true)), None);
        assert_eq!(not_taken(false, &Ok(false)), None);
        assert!(not_taken(true, &Ok(false)).is_some());
        let said = not_taken(false, &Err("no portal".to_string())).unwrap();
        assert!(said.contains("no portal"), "{said}");
    }

    /// A desktop to ask: it says on `calls` what it was asked for, waits
    /// to be let answer, and answers the next of `answers`, or that it
    /// did as asked.
    struct Desktop {
        calls: mpsc::UnboundedSender<bool>,
        let_answer: Arc<Semaphore>,
        answers: Arc<Mutex<VecDeque<Asked>>>,
    }

    impl Desktop {
        fn new(answers: Vec<Asked>) -> (Self, mpsc::UnboundedReceiver<bool>, Arc<Semaphore>) {
            let (calls, called) = mpsc::unbounded_channel();
            let let_answer = Arc::new(Semaphore::new(0));
            let desktop = Self {
                calls,
                let_answer: Arc::clone(&let_answer),
                answers: Arc::new(Mutex::new(answers.into())),
            };
            (desktop, called, let_answer)
        }

        fn ask(&self, start: bool) -> impl Future<Output = Asked> + Send + use<> {
            let (calls, let_answer, answers) = (
                self.calls.clone(),
                Arc::clone(&self.let_answer),
                Arc::clone(&self.answers),
            );
            async move {
                calls.send(start).unwrap();
                let_answer.acquire().await.unwrap().forget();
                let next = answers.lock().unwrap().pop_front();
                next.unwrap_or(Ok(start))
            }
        }
    }

    /// The desktop is asked as the window opens, and nothing is said of
    /// that; then for each change, one request at a time, with whatever
    /// was set while one was out left for the latest; and what the person
    /// set and the desktop didn't take is told them.
    #[tokio::test]
    async fn the_desktop_is_asked_in_order_the_latest_last_and_only_a_change_is_told_of() {
        let (desktop, mut called, let_answer) = Desktop::new(vec![
            Err("no portal at the open".to_string()),
            Err("no portal at the change".to_string()),
        ]);
        let (wanted, wants) = watch::channel(true);
        let (says, mut said) = mpsc::unbounded_channel::<String>();
        let asking = tokio::spawn(keep_asked(
            wants,
            move |start| desktop.ask(start),
            move |text| says.send(text.to_string()).unwrap(),
        ));

        // As the window opens: asked, refused, and nothing said.
        assert_eq!(called.recv().await, Some(true));
        let_answer.add_permits(1);
        // A change: asked for, and while that request is out the switch
        // is set three times more.
        wanted.send(false).unwrap();
        assert_eq!(called.recv().await, Some(false));
        wanted.send(true).unwrap();
        wanted.send(false).unwrap();
        wanted.send(true).unwrap();
        let_answer.add_permits(1);
        // The change's refusal is told, with its reason, and the open's
        // never was.
        let told = said.recv().await.unwrap();
        assert!(told.contains("no portal at the change"), "{told}");
        // Then the latest setting alone, which the desktop takes.
        assert_eq!(called.recv().await, Some(true));
        let_answer.add_permits(1);
        // The switch gone, the asking ends, with nothing more asked or
        // said.
        drop(wanted);
        asking.await.unwrap();
        assert_eq!(called.recv().await, None);
        assert_eq!(said.recv().await, None);
    }

    /// A window that isn't run from an AppImage has no entry to write,
    /// and says so where one is asked for.
    #[tokio::test]
    async fn outside_an_appimage_no_entry_is_written() {
        let why = ask_appimage(true).await.unwrap_err();
        assert!(why.contains("AppImage"), "{why}");
    }

    /// Run from neither, the window offers no switch.
    #[tokio::test]
    async fn a_packages_window_offers_no_switch() {
        let dir = tempfile::tempdir().unwrap();
        let app = window();
        let prefs = Rc::new(Cell::new(Prefs::default()));
        let writer = Rc::new(PrefsWriter::spawn(
            dir.path().join("gui.toml"),
            Prefs::default(),
        ));
        for from_appimage in [false, true] {
            wire(&app, &prefs, &writer, from_appimage);
            assert!(!app.global::<Login>().get_offered());
        }
    }

    fn window() -> AppWindow {
        i_slint_backend_testing::init_no_event_loop();
        AppWindow::new().expect("AppWindow::new")
    }

    /// Outside a Flatpak the switch isn't shown, the desktop isn't asked
    /// and the kept setting is left alone.
    #[tokio::test]
    async fn outside_a_flatpak_the_switch_isnt_shown_and_nothing_is_asked() {
        let dir = tempfile::tempdir().unwrap();
        let (desktop, mut called, _let_answer) = Desktop::new(Vec::new());
        let app = window();
        let prefs = Rc::new(Cell::new(Prefs::default()));
        let writer = Rc::new(PrefsWriter::spawn(
            dir.path().join("gui.toml"),
            Prefs::default(),
        ));
        wire_with(&app, &prefs, &writer, false, move |start| {
            desktop.ask(start)
        });
        assert!(!app.global::<Login>().get_offered());
        // No handler was bound: the callback changes nothing.
        app.global::<Login>().invoke_start_changed(false);
        assert!(prefs.get().start_at_login);
        // Its only sender went with the closure that was never kept.
        assert_eq!(called.recv().await, None);
    }

    /// In a Flatpak the switch shows the kept setting, which the desktop
    /// is asked for as the window opens; a change is kept, written,
    /// shown, and asked for.
    #[tokio::test]
    async fn in_a_flatpak_the_switch_shows_keeps_and_asks_for_the_setting() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("gui.toml");
        let (desktop, mut called, let_answer) = Desktop::new(Vec::new());
        let_answer.add_permits(2);
        let app = window();
        let prefs = Rc::new(Cell::new(Prefs::default()));
        let writer = Rc::new(PrefsWriter::spawn(path.clone(), Prefs::default()));
        wire_with(&app, &prefs, &writer, true, move |start| desktop.ask(start));
        let login = app.global::<Login>();
        assert!(login.get_offered());
        assert!(login.get_start());
        assert_eq!(called.recv().await, Some(true));

        login.invoke_start_changed(false);
        assert!(!login.get_start());
        assert!(!prefs.get().start_at_login);
        assert_eq!(called.recv().await, Some(false));
        assert!(writer.flush(Duration::from_secs(5)).await);
        assert!(!crate::couch::load(&path).start_at_login);
    }
}
