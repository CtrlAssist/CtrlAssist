//! ctrlassist-gui: the settings window, in Slint.
//!
//! The UI itself is compiled in `ctrlassist-gui`; this crate drives it:
//! the Pads, Profiles, Settings and About panes from the daemon's and
//! the tray's state, steered by keys alone, with couch mode for a TV
//! across the room.

//!
//! The same driver runs in a browser, as the web service's page:
//! its `platform` module has what differs between the two.

pub mod about;
#[cfg(not(target_family = "wasm"))]
mod accent;
mod battery;
mod couch;
#[cfg(not(target_family = "wasm"))]
mod dbus;
#[cfg(not(target_family = "wasm"))]
mod file_manager;
#[cfg(not(target_family = "wasm"))]
mod fonts;
mod icons;
pub mod keys;
pub mod live;
#[cfg(not(target_family = "wasm"))]
mod login;
mod models;
pub mod nav;
pub mod pads;
mod platform;
pub mod profiles;
pub mod settings;
pub mod setups;
pub mod state;
pub mod status;
mod toast;

use std::cell::Cell;
use std::rc::Rc;

use ctrlassist::{DaemonClient, TrayClient};
use slint::{ComponentHandle, SharedString};
use tracing::debug;

pub use ctrlassist_gui_ui::*;
#[cfg(not(target_family = "wasm"))]
pub use platform::bind_catalog;
pub use platform::run;

/// Marshal a UI-touching closure onto the Slint event loop. Clones the
/// weak ref internally so callers can pass it by reference; if the
/// `AppWindow` has been dropped by the time the closure runs, it is
/// silently skipped.
pub(crate) fn on_ui<F>(weak: &slint::Weak<AppWindow>, f: F)
where
    F: FnOnce(AppWindow) + Send + 'static,
{
    let weak = weak.clone();
    slint::invoke_from_event_loop(move || {
        if let Some(app) = weak.upgrade() {
            f(app);
        }
    })
    .ok();
}

/// Loads the window's icons from the desktop's theme, for a window made
/// elsewhere than [`run`]: the screenshot tool's, and the tests'.
pub fn load_icons(app: &AppWindow) {
    icons::load(app);
}

/// The app ID: the Wayland app id, the window's name on the session
/// bus, and the name of the desktop entry that launches it.
pub const APP_ID: &str = ctrlassist_protocol::APP_ID;

/// What the person has kept of how the window is to be, and how it is
/// to be opened by it.
pub(crate) struct Kept {
    /// The preferences as they were read.
    pub(crate) prefs: couch::Prefs,
    /// What keeps each change of them.
    pub(crate) writer: platform::PrefsWriter,
    /// Whether the window opens in couch mode.
    pub(crate) couch_active: bool,
    /// What was said in place of the kept mode, for a test of it.
    pub(crate) couch_override: Option<String>,
    /// What the session says of itself.
    pub(crate) session_signals: platform::SessionSignals,
}

/// What wiring the window leaves for where it runs to go on with.
#[cfg_attr(
    target_family = "wasm",
    expect(
        dead_code,
        reason = "a page keeps it whole: it waits for nothing at its end, and no mouse steers its history"
    )
)]
pub(crate) struct Wired {
    /// The history's back and forward, for a mouse's side buttons.
    pub(crate) nav: nav::NavHandles,
    /// Where requests about profiles go, to wait on at the end.
    pub(crate) profiles: profiles::Writer,
    /// The preferences as they are now.
    pub(crate) prefs: Rc<Cell<couch::Prefs>>,
    /// What keeps each change of them, to wait on at the end.
    pub(crate) writer: Rc<platform::PrefsWriter>,
    /// The scale the window has from outside, as it was last seen.
    pub(crate) compositor_scale: Rc<Cell<f32>>,
}

/// Wires the window to the daemon and the tray, and to the person's
/// preferences: everything that is the same wherever it runs.
pub(crate) fn wire(app: &AppWindow, daemon: &DaemonClient, tray: &TrayClient, kept: Kept) -> Wired {
    let Kept {
        prefs: kept,
        writer,
        couch_active,
        couch_override,
        session_signals,
    } = kept;
    let nav = nav::wire(app);
    icons::load(app);
    state::wire_reload(app, daemon, tray);
    settings::wire(app, tray);
    about::wire(app, daemon);
    pads::wire(app, daemon, &nav);
    live::wire(app, daemon);
    setups::bind_links(app, &nav);
    let profile_writer = profiles::wire(app, daemon, &nav);
    platform::spawn(state::follow(daemon.clone(), tray.clone(), app.as_weak()));

    keys::bind_key_router(app);
    // Escape on the sidebar with nothing to go back to, in couch mode:
    // the window closes and the process ends, as Bigscreen's apps do.
    app.global::<Nav>().on_close(platform::close);

    // Couch mode's window side. The `Couch` global carries the decision
    // and the preference to the panes; the Settings pane's edits come
    // back through its callbacks and are saved and applied at once.
    // The scale is relative: every compositor scale event is multiplied
    // by the preference and re-dispatched, and the window's first size
    // puts it on for the scale the window was created with, which
    // bypasses the hook. The raw value is kept for later changes, and
    // read from the live window once there is one.
    let compositor_scale = Rc::new(Cell::new(1.0f32));
    // The file is hand-editable: its scale is held to the Settings
    // control's bounds.
    let couch_prefs = {
        let couch = app.global::<Couch>();
        kept.couch
            .sanitized(couch.get_scale_min_percent(), couch.get_scale_max_percent())
    };
    debug!(scale = couch_prefs.scale, "couch scale");
    let kept = couch::Prefs {
        couch: couch_prefs,
        ..kept
    };
    let prefs = Rc::new(Cell::new(kept));
    let writer = Rc::new(writer);
    let (kept_prefs, kept_writer) = (Rc::clone(&prefs), Rc::clone(&writer));
    {
        let couch = app.global::<Couch>();
        couch.set_active(couch_active);
        couch.set_mode(couch_prefs.mode.as_str().into());
        couch.set_scale_percent((couch_prefs.scale * 100.0).round() as i32);

        let app_weak = app.as_weak();
        let prefs_for_mode = prefs.clone();
        let writer_for_mode = writer.clone();
        let scale_for_mode = compositor_scale.clone();
        let signals = session_signals;
        let env_override = couch_override;
        couch.on_mode_changed(move |text: SharedString| {
            let Some(mode) = couch::CouchMode::parse(text.as_str()) else {
                return;
            };
            let mut current = prefs_for_mode.get();
            current.couch.mode = mode;
            prefs_for_mode.set(current);
            writer_for_mode.send(current);
            if let Some(app) = app_weak.upgrade() {
                let active = couch::active(mode, env_override.as_deref(), &signals);
                let couch = app.global::<Couch>();
                couch.set_mode(mode.as_str().into());
                couch.set_active(active);
                apply_scale(
                    &app,
                    crate::compositor_scale(&app, &scale_for_mode),
                    active.then_some(current.couch.scale),
                );
            }
        });

        let app_weak = app.as_weak();
        let scale_for_pref = compositor_scale.clone();
        let writer_for_pref = writer;
        couch.on_scale_changed(move |percent| {
            let mut current = prefs.get();
            current.couch.scale = percent as f32 / 100.0;
            prefs.set(current);
            writer_for_pref.send(current);
            if let Some(app) = app_weak.upgrade() {
                let couch = app.global::<Couch>();
                couch.set_scale_percent(percent);
                apply_scale(
                    &app,
                    crate::compositor_scale(&app, &scale_for_pref),
                    couch.get_active().then_some(current.couch.scale),
                );
            }
        });
    }
    Wired {
        nav,
        profiles: profile_writer,
        prefs: kept_prefs,
        writer: kept_writer,
        compositor_scale,
    }
}

/// The scale the window has from outside, a compositor's or a
/// browser's: what winit reports once the window exists (Slint creates
/// it when the event loop starts), else the last scale event seen.
pub(crate) fn compositor_scale(app: &AppWindow, last: &Cell<f32>) -> f32 {
    use slint::winit_030::WinitWindowAccessor;
    if let Some(scale) = app.window().with_winit_window(|w| w.scale_factor() as f32) {
        last.set(scale);
    }
    last.get()
}

/// Couch mode's part in what the window is told of its scale and its
/// size, for the hook that sees winit's events: its scale goes on top
/// of the one the window has from outside.
pub(crate) fn keep_couch_scale(
    app: &AppWindow,
    last: &Cell<f32>,
    event: &slint::winit_030::winit::event::WindowEvent,
) -> slint::winit_030::EventResult {
    use slint::winit_030::EventResult;
    use slint::winit_030::winit::event::WindowEvent;
    match event {
        WindowEvent::ScaleFactorChanged { scale_factor, .. }
            if outside_scale_changed(app, last, *scale_factor as f32) =>
        {
            EventResult::PreventDefault
        }
        WindowEvent::Resized(_) => {
            resized(app, last);
            EventResult::Propagate
        }
        _ => EventResult::Propagate,
    }
}

/// Takes a change of the scale the window has from outside, and
/// returns whether it is to be kept from Slint, which would set the
/// outside's alone: in couch mode, whose own goes on top of it here.
fn outside_scale_changed(app: &AppWindow, last: &Cell<f32>, scale: f32) -> bool {
    last.set(scale);
    let couch = app.global::<Couch>();
    if !couch.get_active() {
        return false;
    }
    let factor = couch.get_scale_percent() as f32 / 100.0;
    apply_scale(app, scale, Some(factor));
    true
}

/// Puts couch mode's scale back on top where a new size finds it gone.
///
/// Slint creates the window when the loop starts and sets its scale
/// straight from winit, past the hook, so the first size is where couch
/// mode's scale goes on top; a compositor that then sends a scale event
/// of its own (Wayland) is taken as a change as well. A later resize
/// finds the scale in place.
fn resized(app: &AppWindow, last: &Cell<f32>) {
    let couch = app.global::<Couch>();
    if !couch.get_active() {
        return;
    }
    // The window is Slint's, whose scale is the one already applied:
    // the outside's own comes from the winit window underneath.
    let outside = compositor_scale(app, last);
    let factor = couch.get_scale_percent() as f32 / 100.0;
    let wanted = couch::window_scale(outside, Some(factor));
    if couch::scale_is_stale(app.window().scale_factor(), wanted) {
        apply_scale(app, outside, Some(factor));
    }
}

/// Set the window's scale to the compositor's times couch mode's
/// factor, or back to the compositor's own when the factor is `None`.
pub(crate) fn apply_scale(app: &AppWindow, compositor: f32, factor: Option<f32>) {
    let scale_factor = couch::window_scale(compositor, factor);
    app.window()
        .dispatch_event(slint::platform::WindowEvent::ScaleFactorChanged { scale_factor });
    // The room it has is the same, and holds more or less of it.
    platform::fit(app);
}

#[cfg(all(test, not(target_family = "wasm")))]
mod tests {
    use std::time::Duration;

    use slint::winit_030::EventResult;
    use slint::winit_030::winit::dpi::PhysicalSize;
    use slint::winit_030::winit::event::WindowEvent;

    use super::*;

    /// A window wired as it is wherever it runs, with no daemon to be
    /// had and its preferences kept in a folder of the test's.
    fn wired(prefs: couch::Prefs, couch_active: bool) -> (tempfile::TempDir, AppWindow, Wired) {
        i_slint_backend_testing::init_no_event_loop();
        wired_on_its_backend(prefs, couch_active)
    }

    /// [`wired`], on whichever of the testing backends was chosen.
    fn wired_on_its_backend(
        prefs: couch::Prefs,
        couch_active: bool,
    ) -> (tempfile::TempDir, AppWindow, Wired) {
        let dir = tempfile::tempdir().expect("a folder for the test");
        let daemon = DaemonClient::connect(&dir.path().join("none.sock"))
            .expect("a socket's path can be named");
        let tray = TrayClient::with_daemon(&daemon);
        let app = AppWindow::new().expect("the window is made");
        let writer = platform::PrefsWriter::spawn(dir.path().join("gui.toml"), prefs);
        let wired = wire(
            &app,
            &daemon,
            &tray,
            Kept {
                prefs,
                writer,
                couch_active,
                couch_override: None,
                session_signals: platform::SessionSignals::default(),
            },
        );
        (dir, app, wired)
    }

    fn scale(app: &AppWindow) -> f32 {
        app.window().scale_factor()
    }

    fn near(a: f32, b: f32) -> bool {
        (a - b).abs() < 1e-3
    }

    /// What the panes ask of the daemon and the tray comes back to the
    /// window from tasks beside it, which only its loop puts on it: the
    /// other tests run none. With no daemon to be had, each asking is
    /// refused, and says so.
    #[test]
    fn with_its_loop_running_what_is_asked_comes_back_to_the_window() {
        use std::cell::RefCell;
        use std::time::Instant;

        i_slint_backend_testing::init_integration_test_with_system_time();
        let runtime = tokio::runtime::Builder::new_multi_thread()
            .enable_all()
            .build()
            .expect("a runtime for the window's tasks");
        let _on = runtime.enter();
        let (_dir, app, _wired) = wired_on_its_backend(couch::Prefs::default(), false);

        // Stood in for the clipboard, so that the test writes on none:
        // what the About pane would copy is kept here.
        let copied: Rc<RefCell<Vec<(String, String)>>> = Rc::default();
        let kept = Rc::clone(&copied);
        app.global::<Clipboard>().on_copy(move |text, label| {
            kept.borrow_mut()
                .push((text.to_string(), label.to_string()));
        });

        app.invoke_copy_diagnostic_clicked();
        app.global::<Pads>().invoke_identify("usb:1".into());
        app.global::<Pads>().invoke_forget("usb:2".into());
        app.global::<Tray>().invoke_send_test_notification();
        app.global::<Daemon>().invoke_reload_config();
        app.global::<Tray>()
            .invoke_set_notification("refused".into(), false);
        // Not a switch: nothing is asked.
        app.global::<Tray>()
            .invoke_set_notification("sideways".into(), false);
        app.global::<Live>().invoke_watch("usb:1".into());

        // Looked at between the loop's own turns, until each has come
        // back; a loop that never brings them is ended, and fails below.
        let (weak, seen) = (app.as_weak(), Rc::clone(&copied));
        let since = Instant::now();
        let done = move |app: &AppWindow| {
            let errors = app.global::<Errors>();
            !seen.borrow().is_empty()
                && !errors.get_pads().title.is_empty()
                && !errors.get_reload().title.is_empty()
                && !app.global::<Toast>().get_message().is_empty()
        };
        let watch = slint::Timer::default();
        watch.start(
            slint::TimerMode::Repeated,
            Duration::from_millis(10),
            move || {
                let app = weak.upgrade().expect("the window outlives its loop");
                if done(&app) || since.elapsed() > Duration::from_secs(60) {
                    slint::quit_event_loop().expect("the loop is running");
                }
            },
        );
        slint::run_event_loop().expect("the testing backend runs a loop");

        let copied = copied.borrow();
        let (bundle, label) = copied.first().expect("the bundle was made and copied");
        assert_eq!(label, "diagnostic info");
        assert!(bundle.contains("\"made_by\""), "{bundle}");
        let errors = app.global::<Errors>();
        assert_eq!(errors.get_pads().kind, "pads");
        assert_eq!(errors.get_reload().kind, "reload");
        assert!(!app.global::<Toast>().get_message().is_empty());
        // A pad asked for is followed, and the daemon's state was shown.
        assert_eq!(app.global::<Live>().get_pad(), "usb:1");
        assert!(!app.get_daemon_available());
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn couch_mode_set_in_the_window_is_applied_and_kept() {
        let (dir, app, wired) = wired(couch::Prefs::default(), false);
        let couch = app.global::<Couch>();
        assert!(!couch.get_active());
        assert_eq!(couch.get_mode(), "auto");
        assert_eq!(couch.get_scale_percent(), 140);
        assert!(near(scale(&app), 1.0));

        // Turned on, its scale goes on at once; a word that is no mode
        // changes nothing.
        couch.invoke_mode_changed("on".into());
        couch.invoke_mode_changed("sideways".into());
        assert!(couch.get_active());
        assert_eq!(couch.get_mode(), "on");
        assert!(near(scale(&app), 1.4), "{}", scale(&app));
        couch.invoke_scale_changed(150);
        assert_eq!(couch.get_scale_percent(), 150);
        assert!(near(scale(&app), 1.5), "{}", scale(&app));

        assert!(wired.writer.flush(Duration::from_secs(30)).await);
        let kept = couch::load(&dir.path().join("gui.toml"));
        assert_eq!(kept.couch.mode, couch::CouchMode::On);
        assert!(near(kept.couch.scale, 1.5));
        assert_eq!(wired.prefs.get(), kept);

        // Turned off, the window is at the outside's scale again, and
        // a scale set meanwhile is kept for the next time.
        couch.invoke_mode_changed("off".into());
        assert!(!couch.get_active());
        assert!(near(scale(&app), 1.0), "{}", scale(&app));
        couch.invoke_scale_changed(200);
        assert!(near(scale(&app), 1.0), "{}", scale(&app));
        assert!(near(wired.prefs.get().couch.scale, 2.0));
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn a_kept_scale_outside_the_control_s_bounds_is_held_to_them() {
        let kept = couch::Prefs::from(couch::CouchPrefs {
            mode: couch::CouchMode::On,
            scale: 99.0,
        });
        let (_dir, app, wired) = wired(kept, true);
        let couch = app.global::<Couch>();
        assert!(couch.get_active());
        assert_eq!(couch.get_scale_percent(), couch.get_scale_max_percent());
        assert!(near(wired.prefs.get().couch.scale, 2.5));
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn couch_mode_s_scale_stays_on_top_of_the_outside_s() {
        let (_dir, app, wired) = wired(
            couch::Prefs::from(couch::CouchPrefs {
                mode: couch::CouchMode::On,
                scale: 1.5,
            }),
            true,
        );
        let last = &wired.compositor_scale;
        let size = WindowEvent::Resized(PhysicalSize::new(1280, 720));
        // The first size finds the scale Slint set past the hook, and
        // puts couch mode's on top; the next finds it in place.
        assert!(near(scale(&app), 1.0));
        assert_eq!(keep_couch_scale(&app, last, &size), EventResult::Propagate);
        assert!(near(scale(&app), 1.5), "{}", scale(&app));
        assert_eq!(keep_couch_scale(&app, last, &size), EventResult::Propagate);
        assert!(near(scale(&app), 1.5), "{}", scale(&app));
        // The outside's scale changes: couch mode's is on top of the
        // new one, and Slint is kept from setting the outside's alone.
        assert!(outside_scale_changed(&app, last, 2.0));
        assert!(near(scale(&app), 3.0), "{}", scale(&app));
        assert!(near(last.get(), 2.0));
        // Any other event is Slint's.
        let other = WindowEvent::Focused(true);
        assert_eq!(keep_couch_scale(&app, last, &other), EventResult::Propagate);

        // Out of couch mode the outside's scale is left to Slint, and a
        // new size changes nothing.
        app.global::<Couch>().invoke_mode_changed("off".into());
        assert!(!outside_scale_changed(&app, last, 1.25));
        assert!(near(last.get(), 1.25));
        let before = scale(&app);
        assert_eq!(keep_couch_scale(&app, last, &size), EventResult::Propagate);
        assert!(near(scale(&app), before));
    }
}
