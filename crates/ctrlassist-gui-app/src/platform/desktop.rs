//! The desktop's side of the driver: the settings window, as a program
//! of the user's session.
//!
//! It is a client of the daemon on its socket, has a name on the
//! session bus by which a second launch finds it, keeps its preferences
//! in a file, and takes its icons, its fonts and its accent color from
//! the desktop.

use std::future::Future;
use std::path::Path;

use anyhow::{Context, Result, anyhow};
use clap::Parser;
use ctrlassist::DaemonClient;
use ctrlassist_diagnostic::{Inputs, MadeBy};
use slint::{ComponentHandle, SharedString};
use tracing::{info, warn};

use super::{IconFile, IconForm};
pub(crate) use crate::couch::{PrefsWriter, SessionSignals};
use crate::{
    APP_ID, AppWindow, GETTEXT_DOMAIN, LANG_DIR, accent, couch, dbus, fonts, init_translations,
    keys, login, state,
};

/// What a task's work has to be, to be run here: fit to send between
/// the runtime's threads. A browser, which has one, asks nothing.
pub(crate) trait MaybeSend: Send {}
impl<T: Send> MaybeSend for T {}

/// What is shared with a task's work has to be, to be run here.
pub(crate) trait MaybeSync: Sync {}
impl<T: Sync> MaybeSync for T {}

/// Runs `work` beside the window, on the runtime, until it is done.
pub(crate) fn spawn(work: impl Future<Output = ()> + Send + 'static) {
    tokio::spawn(work);
}

/// A task that is ended when this is dropped.
#[derive(Debug)]
#[must_use = "dropping it ends the task"]
pub(crate) struct Task(tokio::task::JoinHandle<()>);

impl Task {
    /// Runs `work` beside the window for as long as this is kept.
    pub(crate) fn spawn(work: impl Future<Output = ()> + Send + 'static) -> Self {
        Self(tokio::spawn(work))
    }
}

impl Drop for Task {
    fn drop(&mut self) {
        self.0.abort();
    }
}

/// How the interface model's asking has a request's work run: as a
/// task of the runtime's.
pub(crate) type Tasks = ctrlassist::interface::TokioTasks;

/// How a request's work is run.
pub(crate) const fn tasks() -> Tasks {
    ctrlassist::interface::TokioTasks
}

/// One request's work under way.
pub(crate) type Running<A> = ctrlassist::interface::TokioTask<A>;

/// Waits for `long`.
pub(crate) async fn sleep(long: std::time::Duration) {
    tokio::time::sleep(long).await;
}

/// The window's text for `msgid`, in the user's language where a
/// catalog has it.
pub(crate) fn gettext(msgid: &str) -> String {
    gettextrs::gettext(msgid)
}

/// Puts `text` on the Wayland clipboard, and tells `then` whether it
/// was, or why not.
pub(crate) fn copy(text: &str, then: impl FnOnce(Result<(), String>) + 'static) {
    use wl_clipboard_rs::copy::{MimeType, Options, Source};
    let source = Source::Bytes(text.as_bytes().to_vec().into_boxed_slice());
    then(
        Options::new()
            .copy(source, MimeType::Text)
            .map_err(|error| error.to_string()),
    );
}

/// Opens `url` in the user's browser.
pub(crate) fn open_link(url: &str) -> Result<(), String> {
    webbrowser::open(url).map_err(|error| error.to_string())
}

/// The third-party license bundle as this build had it: what
/// `build.rs` copied from the tree, for a build with no installed copy
/// to open.
const NOTICES_HTML: &str = include_str!(concat!(env!("OUT_DIR"), "/THIRD-PARTY-LICENSES.html"));

/// Where the packages install the bundle.
const NOTICES_HTML_FHS: &str = "/usr/share/doc/ctrlassist/THIRD-PARTY-LICENSES.html";

/// An installed copy of the bundle, if there is one: at the usual
/// path, or under the prefix this binary runs from
/// (`<prefix>/bin/ctrlassist-gui`, `<prefix>/share/doc/ctrlassist`),
/// which covers a Nix store path and an install under `/usr/local`.
fn installed_notices_path() -> Option<std::path::PathBuf> {
    let fhs = std::path::PathBuf::from(NOTICES_HTML_FHS);
    if fhs.exists() {
        return Some(fhs);
    }
    let exe = std::env::current_exe().ok()?;
    let prefix = exe.parent()?.parent()?;
    let beside = prefix.join("share/doc/ctrlassist/THIRD-PARTY-LICENSES.html");
    beside.exists().then_some(beside)
}

/// Opens the bundle in the user's browser: the installed copy, or the
/// embedded one written to a file made for it.
pub(crate) fn open_notices() -> Result<(), String> {
    if let Some(installed) = installed_notices_path() {
        return open_link(&installed.to_string_lossy());
    }
    // Made with a random name and exclusively, so nothing can be put in
    // its place first; kept, since the browser reads it after this
    // returns. The system clears its temporary directory in its own
    // time.
    use std::io::Write as _;
    let written = || -> std::io::Result<std::path::PathBuf> {
        let mut file = tempfile::Builder::new()
            .prefix("ctrlassist-third-party-licenses-")
            .suffix(".html")
            .tempfile()?;
        file.write_all(NOTICES_HTML.as_bytes())?;
        let (_, path) = file.keep()?;
        Ok(path)
    };
    let path = written().map_err(|error| error.to_string())?;
    open_link(&path.to_string_lossy())
}

/// Whether a folder of the user's can be shown: by the desktop's file
/// manager.
pub(crate) const SHOWS_FOLDERS: bool = true;

/// Shows `path` in the user's file manager, its folder opened and
/// itself picked out.
pub(crate) fn show_in_folder(path: String) {
    tokio::spawn(async move {
        let revealed = match zbus::Connection::session().await {
            Ok(bus) => crate::file_manager::reveal(&bus, Path::new(&path)).await,
            Err(error) => Err(error.into()),
        };
        if let Err(error) = revealed {
            warn!(%error, path, "couldn't show it in its folder");
        }
    });
}

/// Finds the first of `names` the desktop's icon themes have, in
/// `form` first, and hands it to `then`, or nothing where no theme has
/// any: before this returns, the themes being files.
pub(crate) fn with_icon(
    names: &[&str],
    form: IconForm,
    then: impl FnOnce(Option<IconFile>) + 'static,
) {
    let prefer = match form {
        IconForm::Symbolic => ctrlassist_icons::Variant::Symbolic,
        IconForm::Color => ctrlassist_icons::Variant::Color,
    };
    let Some(path) = ctrlassist_icons::resolve(names, prefer) else {
        warn!(?names, ?prefer, "no icon resolved across theme cascade");
        return then(None);
    };
    let image = slint::Image::load_from_path(&path).unwrap_or_else(|error| {
        warn!(?names, path = %path.display(), ?error, "Slint couldn't load icon");
        slint::Image::default()
    });
    let is_svg = path.extension().is_some_and(|kind| kind == "svg");
    let svg = is_svg
        .then(|| std::fs::read_to_string(&path).ok())
        .flatten();
    then(Some(IconFile { image, svg }));
}

/// Nothing: an icon is found before [`with_icon`] returns, so none
/// comes after the rows that wanted it were made.
pub(crate) const fn icon_came_late() {}

/// The version of the `ctrlassist` on PATH, from `ctrlassist --version`
/// (`ctrlassist 0.5.0`); `None` when there is none, it fails, or says
/// something else.
pub(crate) async fn cli_version() -> Option<String> {
    let output = tokio::process::Command::new("ctrlassist")
        .arg("--version")
        .output()
        .await
        .ok()?;
    if !output.status.success() {
        return None;
    }
    let said = String::from_utf8(output.stdout).ok()?;
    said.split_whitespace().nth(1).map(str::to_string)
}

/// The diagnostic bundle, made here: of this host, and of the daemon
/// through `daemon`.
pub(crate) async fn diagnostic_bundle(daemon: &DaemonClient) -> Result<String, String> {
    let inputs = Inputs::collect(Some(daemon), MadeBy::Gui).await;
    Ok(ctrlassist_diagnostic::bundle(&inputs))
}

/// The file the window keeps the person's preferences in; empty where
/// the user has no configuration directory to keep one in.
pub(crate) fn prefs_file() -> String {
    couch::default_config_path()
        .map(|path| path.display().to_string())
        .unwrap_or_default()
}

/// Nothing: the compositor tells the window its size at each scale.
pub(crate) const fn fit(_app: &AppWindow) {}

/// Closes the window, which ends the process.
pub(crate) fn close() {
    if let Err(e) = slint::quit_event_loop() {
        warn!(error = %e, "close requested with no event loop");
    }
}

/// Binds the window's gettext catalog: for Slint's `@tr()` strings, through
/// the crate that compiles them, and for this crate's `gettext()` calls,
/// which read the process's default domain; and the interface model's. Only English ships: with no
/// catalog for the user's language, every string is its literal in the
/// source.
pub fn bind_catalog() {
    init_translations();
    if let Err(error) = gettextrs::textdomain(GETTEXT_DOMAIN) {
        warn!(%error, "the gettext domain couldn't be selected: the window's own words stay in English");
    }
    // What the interface model says, a status's word among it, is in a
    // domain of the model's own, read from beside the window's.
    if let Err(error) = ctrlassist::interface::bind_catalogs(Path::new(LANG_DIR)) {
        warn!(%error, "the interface model's catalogs couldn't be bound: its words stay in English");
    }
}

#[derive(Parser, Debug)]
#[command(name = "ctrlassist-gui", version, about)]
struct Args {
    /// The daemon's socket (default: $XDG_RUNTIME_DIR/ctrlassist/zenoh.sock;
    /// required when XDG_RUNTIME_DIR is unset).
    #[arg(long)]
    socket: Option<std::path::PathBuf>,

    /// Don't ask the session bus to start the daemon or the tray when
    /// one isn't running; wait for each to come. For running them by
    /// hand beside installed ones, which the bus would start in their
    /// place.
    #[arg(long)]
    no_autostart: bool,
}

/// Process entry point. The `ctrlassist-gui` binary's `main()` is a thin
/// shim that calls this; the integration tests reach the types behind
/// this library crate directly.
pub fn run() -> Result<()> {
    ctrlassist_runtime::logging::init("ctrlassist-gui", &["slint=warn"])?;
    bind_catalog();

    let args = Args::parse();
    // Before anything is claimed or opened: with no runtime directory
    // and no socket named there is no daemon of the user's own to show,
    // and nothing here looks for one where other users could answer.
    let socket = ctrlassist_runtime::dirs::given_or(
        args.socket,
        ctrlassist_protocol::bootstrap::default_socket_path,
        "--socket",
    )?;
    let gui_config_path = couch::default_config_path()
        .map_err(|error| anyhow!("{error}, where the window keeps its preferences"))?;
    info!(socket = %socket.display(), "ctrlassist-gui starting");

    // Slint's event loop owns the main thread once `run()` is called. A
    // tokio runtime backs the work beside it; the guard lets a Slint
    // callback on the main thread spawn onto it.
    let rt = tokio::runtime::Builder::new_multi_thread()
        .enable_all()
        .build()
        .context("couldn't build the tokio runtime")?;
    let _enter = rt.enter();

    // The window's name on the session bus, claimed with its interfaces
    // already in place and before any window exists: a launcher's
    // Activate is queued for the name, and is lost if the name is there
    // before what answers it. A second launch finds the name taken,
    // hands its activation to the window that has it, and ends without
    // a window of its own. With no session bus there is nothing to
    // claim, and the window opens all the same.
    let claimed = rt.block_on(dbus::try_claim_and_serve(Some(gui_config_path.clone())));
    let (gui_dbus, activation) = match claimed {
        Ok((dbus::ClaimResult::Primary(connection), activation)) => {
            (Some(connection), Some(activation))
        }
        Ok((dbus::ClaimResult::Proxied, _)) => {
            info!("ctrlassist-gui is open already: handed over to that window");
            return Ok(());
        }
        // A window holds the name and didn't answer: not a missing bus,
        // and not a reason to open a second window beside it.
        Ok((dbus::ClaimResult::Unanswered(error), _)) => {
            return Err(error.context(
                "a ctrlassist-gui holds the window's name on the session bus and didn't answer",
            ));
        }
        Err(error) => {
            warn!(
                error = format!("{error:#}"),
                "no name on the session bus: a second launch opens a second window"
            );
            (None, None)
        }
    };

    // Couch mode: the GUI's own preference file, read before the window
    // exists since it decides how the window opens.
    let kept = couch::load(&gui_config_path);
    let couch_prefs = kept.couch;
    let couch_override = std::env::var(couch::ENV_OVERRIDE).ok();
    let session_signals = SessionSignals::from_env();
    let couch_active = couch::active(
        couch_prefs.mode,
        couch_override.as_deref(),
        &session_signals,
    );
    info!(
        couch = couch_active,
        mode = couch_prefs.mode.as_str(),
        "couch mode decided"
    );

    // Selected explicitly so `set_xdg_app_id` has a backend to register
    // the id against; it also starts Slint's MCP server when the binary
    // is built with `--features slint/mcp` and `SLINT_MCP_PORT` is set
    // (`just gui-start`; inert otherwise).
    // The hook hands the window the token of the launch that started
    // this process, so the compositor lets it come to the front.
    let cold_spawn_token = activation
        .as_ref()
        .map(|activation| activation.cold_spawn_token.clone());
    slint::BackendSelector::new()
        .with_winit_window_attributes_hook(move |attrs| {
            use slint::winit_030::winit::platform::startup_notify::WindowAttributesExtStartupNotify;
            use slint::winit_030::winit::window::ActivationToken;
            let token = cold_spawn_token
                .as_ref()
                .and_then(|slot| slot.lock().ok().and_then(|mut token| token.take()));
            match token {
                Some(token) => attrs.with_activation_token(ActivationToken::from_raw(token)),
                None => attrs,
            }
        })
        .select()
        .context("couldn't initialize the Slint backend")?;
    // Before the window shows: winit reads the app id as it builds the
    // first window, and the compositor matches the window to the
    // desktop entry by it.
    slint::set_xdg_app_id(APP_ID).context("couldn't set the Wayland app id")?;

    let app = AppWindow::new()?;
    // So that a later Activate, answered on the bus's own task, can
    // raise this window.
    if let Some(activation) = &activation {
        let _ = activation.window.set(app.as_weak());
    }

    // The daemon: a client of it whether or not it is there yet, which
    // follows it from when it is. The tray on the same connection: it serves
    // through the daemon. Each of these starts tasks, on the runtime.
    let daemon =
        DaemonClient::connect(&socket).context("the daemon's socket can't be named to zenoh")?;
    let tray = ctrlassist::TrayClient::with_daemon(&daemon);
    // Said to the daemon's other clients for as long as the window
    // runs.
    let _announcement = daemon.announce(ctrlassist::ClientKind::Gui);
    if !args.no_autostart {
        rt.spawn(state::ask_for_services(
            daemon.clone(),
            tray.clone(),
            socket,
        ));
    }
    // One writer, so a held arrow's run of scale changes lands in order
    // and the exit below can wait for the last one.
    let writer = PrefsWriter::spawn(gui_config_path, kept);
    let wired = crate::wire(
        &app,
        &daemon,
        &tray,
        crate::Kept {
            prefs: kept,
            writer,
            couch_active,
            couch_override,
            session_signals,
        },
    );
    let (nav, profile_writer, writer, last_scale) = (
        wired.nav,
        wired.profiles,
        wired.writer,
        wired.compositor_scale,
    );
    // The desktop's accent color, from the settings portal: with no
    // portal the theme's own stays.
    rt.spawn(accent::watch_accent_color(app.as_weak()));
    fonts::resolve_monospace(app.as_weak());
    login::wire(&app, &wired.prefs, &writer);

    // Mouse back/forward buttons → history navigation, handled at the
    // winit layer so the side buttons work anywhere in the window
    // without a full-window TouchArea swallowing clicks. Gated on
    // `nav-enabled`, matching the Alt+Left/Right FocusScope. The same hook
    // sees the compositor's scale events for couch mode's relative
    // scale.
    {
        use slint::winit_030::winit::event::{ElementState, MouseButton, WindowEvent};
        use slint::winit_030::{EventResult, WinitWindowAccessor};

        let app_weak = app.as_weak();
        let back = nav.back.clone();
        let forward = nav.forward.clone();
        app.window()
            .on_winit_window_event(move |_window, event| match event {
                WindowEvent::MouseInput {
                    state: ElementState::Pressed,
                    button,
                    ..
                } => {
                    if let Some(app) = app_weak.upgrade()
                        && app.get_nav_enabled()
                    {
                        match button {
                            MouseButton::Back => back(&app),
                            MouseButton::Forward => forward(&app),
                            _ => {}
                        }
                    }
                    EventResult::Propagate
                }
                WindowEvent::ScaleFactorChanged { .. } | WindowEvent::Resized(_) => {
                    match app_weak.upgrade() {
                        Some(app) => crate::keep_couch_scale(&app, &last_scale, event),
                        None => EventResult::Propagate,
                    }
                }
                // A key the backend would drop (a gamepad's Share, L2 or
                // Square; a remote's Exit or Info): dispatch the key it
                // means instead.
                WindowEvent::KeyboardInput { event, .. }
                    if !event.repeat && keys::remap_dropped_key(&event.logical_key).is_some() =>
                {
                    if let Some(app) = app_weak.upgrade()
                        && let Some(key) = keys::remap_dropped_key(&event.logical_key)
                    {
                        let text: SharedString = key.into();
                        if event.state == ElementState::Pressed {
                            watch_focus_after(&app);
                            app.window()
                                .dispatch_event(slint::platform::WindowEvent::KeyPressed { text });
                        } else {
                            app.window()
                                .dispatch_event(slint::platform::WindowEvent::KeyReleased { text });
                        }
                    }
                    EventResult::PreventDefault
                }
                // A navigation key with nothing focused reaches no
                // handler; check after the dispatch and restore focus.
                WindowEvent::KeyboardInput { event, .. }
                    if event.state == ElementState::Pressed
                        && !event.repeat
                        && is_navigation_key(&event.logical_key) =>
                {
                    if let Some(app) = app_weak.upgrade() {
                        watch_focus_after(&app);
                    }
                    EventResult::Propagate
                }
                _ => EventResult::Propagate,
            });
    }

    // Open maximized in couch mode, with focus on the active sidebar
    // item so the ring shows from the first frame. The scale goes on
    // once the window exists (the hook's `Resized` arm): there is none
    // before the loop runs, and a scale set now would be replaced by
    // the compositor's at creation.
    if couch_active {
        app.window().set_maximized(true);
    }
    app.show()?;
    if couch_active {
        app.invoke_focus_active_sidebar_item();
    }

    // Slint's event loop blocks the main thread; tokio's workers keep
    // driving tasks. `rt` drops at the end of this function, aborting
    // any that remain.
    app.run()?;

    // The window is gone: its name goes before anything is waited for,
    // so that a launch from now on opens a window of its own rather than
    // handing over to this one, which has none to raise.
    if let Some(connection) = gui_dbus {
        rt.block_on(dbus::release(connection));
    }

    // A preference changed just before the window closed may still be
    // on its way to the disk, and a profile's change, start, copy or
    // delete on its way to the daemon: wait for both writers to reach
    // the last, briefly, the two waits side by side under the one bound.
    let flush = std::time::Duration::from_secs(2);
    let (couch_flushed, profiles_flushed) =
        rt.block_on(async { tokio::join!(writer.flush(flush), profile_writer.flush(flush)) });
    if !couch_flushed {
        warn!("couch preference write didn't finish before exit");
    }
    if !profiles_flushed {
        warn!("a request about a profile wasn't answered before exit");
    }

    info!("ctrlassist-gui shutting down");
    Ok(())
}

/// Note the shell's key count now and, once the key about to be
/// dispatched has run, restore focus if the shell never saw it.
fn watch_focus_after(app: &AppWindow) {
    let seen = keys::key_seen(app);
    let weak = app.as_weak();
    slint::Timer::single_shot(std::time::Duration::ZERO, move || {
        if let Some(app) = weak.upgrade()
            && keys::recover_if_unhandled(&app, seen)
        {
            info!("focus was lost; restored to its column");
        }
    });
}

/// The keys a remote navigates with, whose arrival with no focus means
/// focus was lost.
fn is_navigation_key(key: &slint::winit_030::winit::keyboard::Key) -> bool {
    use slint::winit_030::winit::keyboard::{Key, NamedKey};
    matches!(
        key,
        Key::Named(
            NamedKey::ArrowUp
                | NamedKey::ArrowDown
                | NamedKey::ArrowLeft
                | NamedKey::ArrowRight
                | NamedKey::Tab
                | NamedKey::Enter
                | NamedKey::Escape
        )
    )
}
