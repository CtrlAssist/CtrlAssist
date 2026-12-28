//! A browser's side of the driver: the settings window as the web
//! service's page, painted on a canvas.
//!
//! The page is a client of the daemon as the window is, carried there
//! by the service's bridge, so the panes are fed and what is picked is
//! asked exactly as on a desktop. What a browser hasn't got, the
//! service is asked for by the page's own address: an icon of the
//! desktop's themes, the diagnostic bundle, the version of the command
//! that serves the page. The person's preferences are kept in the
//! browser's storage for the page's address, in the form of the
//! window's own file.
//!
//! What is left out: showing a file in its folder, a browser having no
//! file manager; the tray started at login, which is offered only in a
//! Flatpak, where the web service doesn't run; the desktop's accent
//! color and its monospace font, the theme's own standing for both;
//! and other languages, a browser having no gettext.

use std::cell::RefCell;
use std::future::Future;
use std::pin::Pin;
use std::task::{Context, Poll};

use ctrlassist::interface::Spawn;
use ctrlassist::{Announcement, ClientKind, DaemonClient, TrayClient};
use slint::ComponentHandle;
use slint::winit_030::winit::event::WindowEvent;
use slint::winit_030::{EventResult, WinitWindowAccessor};
use tracing::warn;
use wasm_bindgen::JsCast;
use wasm_bindgen_futures::JsFuture;

use super::{IconFile, IconForm};
pub(crate) use crate::couch::SessionSignals;
use crate::{AppWindow, couch};

/// What a task's work has to be, to be run here: nothing, a browser
/// having one thread.
pub(crate) trait MaybeSend {}
impl<T> MaybeSend for T {}

/// What is shared with a task's work has to be, to be run here.
pub(crate) trait MaybeSync {}
impl<T> MaybeSync for T {}

/// Runs `work` beside the page, between the browser's own events,
/// until it is done.
pub(crate) fn spawn(work: impl Future<Output = ()> + 'static) {
    wasm_bindgen_futures::spawn_local(work);
}

/// A task that is ended when this is dropped.
#[derive(Debug)]
#[must_use = "dropping it ends the task"]
pub(crate) struct Task(futures_util::future::AbortHandle);

impl Task {
    /// Runs `work` beside the page for as long as this is kept.
    pub(crate) fn spawn(work: impl Future<Output = ()> + 'static) -> Self {
        let (work, end) = futures_util::future::abortable(work);
        wasm_bindgen_futures::spawn_local(async move {
            // Ended or given up, it has stopped either way.
            let _ = work.await;
        });
        Self(end)
    }
}

impl Drop for Task {
    fn drop(&mut self) {
        self.0.abort();
    }
}

/// How the interface model's asking has a request's work run: as a
/// task of the browser's.
#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct Tasks;

/// How a request's work is run.
pub(crate) const fn tasks() -> Tasks {
    Tasks
}

/// One request's work under way.
#[derive(Debug)]
#[must_use = "dropping it gives up the work it runs"]
pub(crate) struct Running<A> {
    came: tokio::sync::oneshot::Receiver<A>,
    _task: Task,
}

impl<A> Future for Running<A> {
    type Output = Option<A>;

    fn poll(mut self: Pin<&mut Self>, context: &mut Context<'_>) -> Poll<Self::Output> {
        // Work that was given up came to nothing.
        Pin::new(&mut self.came).poll(context).map(Result::ok)
    }
}

impl<A: 'static, F: Future<Output = A> + 'static> Spawn<A, F> for Tasks {
    type Running = Running<A>;

    fn spawn(&self, work: F) -> Running<A> {
        let (answer, came) = tokio::sync::oneshot::channel();
        let task = Task::spawn(async move {
            // Nobody waits for an asking that was dropped.
            let _ = answer.send(work.await);
        });
        Running { came, _task: task }
    }
}

/// Waits for `long`.
pub(crate) async fn sleep(long: std::time::Duration) {
    let millis = u32::try_from(long.as_millis()).unwrap_or(u32::MAX);
    gloo_timers::future::TimeoutFuture::new(millis).await;
}

/// The page's text for `msgid`: as it is written, a browser having no
/// gettext.
pub(crate) fn gettext(msgid: &str) -> String {
    msgid.to_string()
}

/// What a refusal of the browser's says of itself.
fn said(error: &wasm_bindgen::JsValue) -> String {
    error
        .dyn_ref::<js_sys::Error>()
        .map_or_else(|| format!("{error:?}"), |error| error.message().into())
}

/// Puts `text` on the browser's clipboard, and tells `then` whether it
/// was, or why not, once the browser has said.
pub(crate) fn copy(text: &str, then: impl FnOnce(Result<(), String>) + 'static) {
    let Some(browser) = web_sys::window() else {
        return then(Err("the page has no window".to_string()));
    };
    let written = browser.navigator().clipboard().write_text(text);
    spawn(async move {
        then(
            JsFuture::from(written)
                .await
                .map(|_| ())
                .map_err(|error| said(&error)),
        );
    });
}

/// Opens `url` in a tab of its own.
pub(crate) fn open_link(url: &str) -> Result<(), String> {
    let browser = web_sys::window().ok_or("the page has no window")?;
    match browser.open_with_url_and_target(url, "_blank") {
        Ok(Some(_)) => Ok(()),
        Ok(None) => Err("the browser opened no tab for it".to_string()),
        Err(error) => Err(said(&error)),
    }
}

/// Opens the third-party license bundle, which the service has beside
/// the page.
pub(crate) fn open_notices() -> Result<(), String> {
    open_link("THIRD-PARTY-LICENSES.html")
}

/// Whether a folder of the user's can be shown: a browser has no file
/// manager to show one.
pub(crate) const SHOWS_FOLDERS: bool = false;

/// Nothing: see [`SHOWS_FOLDERS`], by which nothing asks.
pub(crate) fn show_in_folder(path: String) {
    warn!(path, "a page was asked to show a folder, and can't");
}

/// One of the service's files, or nothing if it has none by that path.
async fn fetched(path: &str) -> Option<Vec<u8>> {
    let asked = web_sys::window()?.fetch_with_str(path);
    let answer: web_sys::Response = JsFuture::from(asked).await.ok()?.dyn_into().ok()?;
    if !answer.ok() {
        return None;
    }
    let file = JsFuture::from(answer.array_buffer().ok()?).await.ok()?;
    Some(js_sys::Uint8Array::new(&file).to_vec())
}

/// One of the service's files as text.
async fn fetched_text(path: &str) -> Option<String> {
    String::from_utf8(fetched(path).await?).ok()
}

/// Asks the service for the first of `names` the desktop's icon themes
/// have, in `form` first, and hands it to `then` when it comes, or
/// nothing where no theme has any. Only an SVG can be loaded here,
/// which is what the themes' scalable icons are.
pub(crate) fn with_icon(
    names: &[&str],
    form: IconForm,
    then: impl FnOnce(Option<IconFile>) + 'static,
) {
    let form = match form {
        IconForm::Symbolic => "symbolic",
        IconForm::Color => "color",
    };
    let path = format!("icon/{form}/{}", names.join(","));
    spawn(async move {
        let found = fetched(&path).await.and_then(|file| {
            let image = slint::Image::load_from_svg_data(&file).ok()?;
            Some(IconFile {
                image,
                svg: String::from_utf8(file).ok(),
            })
        });
        then(found);
    });
}

thread_local! {
    /// What is told that an icon came after the rows that wanted it
    /// were made.
    static ON_LATE_ICON: RefCell<Option<Box<dyn Fn()>>> = RefCell::default();
}

/// Tells whoever makes the rows that an icon came after they were
/// made, for them to be made again with it.
pub(crate) fn icon_came_late() {
    ON_LATE_ICON.with_borrow(|told| {
        if let Some(told) = told {
            told();
        }
    });
}

/// The version of the `ctrlassist` that serves the page, which is the
/// command on this machine as far as a page can know.
pub(crate) async fn cli_version() -> Option<String> {
    Some(fetched_text("version").await?.trim().to_string())
}

/// The diagnostic bundle, which the service makes: of its host, and of
/// the daemon through its own client.
pub(crate) async fn diagnostic_bundle(_daemon: &DaemonClient) -> Result<String, String> {
    fetched_text("diagnostics")
        .await
        .ok_or_else(|| "the web service didn't give it".to_string())
}

/// Nothing: a page isn't the page's to close.
pub(crate) fn close() {}

/// Where the preferences are kept in the browser's storage for the
/// page's address: named for the window's file, whose form it has.
const PREFS_KEY: &str = "ctrlassist/gui.toml";

/// The browser's storage for the page's address, where it gives one.
fn storage() -> Option<web_sys::Storage> {
    web_sys::window()?.local_storage().ok().flatten()
}

/// The preferences kept from an earlier visit, or the defaults where
/// there are none, or none that read.
fn load_prefs() -> couch::Prefs {
    let kept = storage().and_then(|storage| storage.get_item(PREFS_KEY).ok().flatten());
    match kept.as_deref().map(couch::parse) {
        Some(Ok(prefs)) => prefs,
        Some(Err(error)) => {
            warn!(error, "the kept preferences don't read; the defaults stand");
            couch::Prefs::default()
        }
        None => couch::Prefs::default(),
    }
}

/// The preferences' writer: each change is kept as it is made.
#[derive(Debug)]
pub(crate) struct PrefsWriter;

impl PrefsWriter {
    /// Keeps `prefs` for the next visit.
    pub(crate) fn send(&self, prefs: couch::Prefs) {
        let kept = couch::text_of(prefs).and_then(|text| {
            let storage = storage().ok_or("the browser gives the page no storage")?;
            storage
                .set_item(PREFS_KEY, &text)
                .map_err(|error| said(&error))
        });
        if let Err(error) = kept {
            warn!(error, "the preferences couldn't be kept");
        }
    }
}

/// The file the preferences are kept in: none, the browser keeping
/// them, so nothing offers to show one.
pub(crate) fn prefs_file() -> String {
    String::new()
}

/// Tells the window how much of it its canvas holds at the scale it
/// has now: nothing else does when couch mode changes the scale, the
/// canvas being the size it was.
pub(crate) fn fit(app: &AppWindow) {
    let window = app.window();
    let size = window.size().to_logical(window.scale_factor());
    window.dispatch_event(slint::platform::WindowEvent::Resized { size });
}

thread_local! {
    /// What lasts as long as the page: the window, the clients' part in
    /// it and what is said of the page to the daemon's other clients.
    static PAGE: RefCell<Option<(AppWindow, crate::Wired, Announcement)>> = RefCell::default();
}

/// Runs the settings window as a page, on the canvas the page has for
/// it, as a client of the daemon through `daemon`, until the page is
/// closed.
///
/// # Errors
///
/// Fails if the page has no canvas for the window, or the browser
/// can't draw on it.
pub fn run(daemon: DaemonClient) -> Result<(), slint::PlatformError> {
    // The browser's own loop is joined: Slint's usual start takes the
    // loop over and leaves by throwing, which a browser's console shows
    // as an error at every load.
    let backend = i_slint_backend_winit::Backend::builder()
        .with_spawn_event_loop(true)
        .build()?;
    slint::platform::set_platform(Box::new(backend))
        .map_err(|error| slint::PlatformError::Other(error.to_string()))?;
    let app = AppWindow::new()?;
    let tray = TrayClient::with_daemon(&daemon);
    // Said to the daemon's other clients for as long as the page is
    // open.
    let announcement = daemon.announce(ClientKind::Web);

    let kept = load_prefs();
    let signals = SessionSignals::default();
    let couch_active = couch::active(kept.couch.mode, None, &signals);
    let wired = crate::wire(
        &app,
        &daemon,
        &tray,
        crate::Kept {
            prefs: kept,
            writer: PrefsWriter,
            couch_active,
            couch_override: None,
            session_signals: signals,
        },
    );
    // An icon fetched after the rows that wanted it were made: they
    // are made again with it.
    let weak = app.as_weak();
    ON_LATE_ICON.set(Some(Box::new(move || {
        if let Some(app) = weak.upgrade() {
            crate::state::show_again(&app);
        }
    })));

    // Couch mode's scale goes on top of the browser's own, which the
    // window is told as a desktop's compositor tells it: as it is
    // first sized, and whenever the page is zoomed. The canvas is the
    // page's to size, by its style.
    let (weak, last_scale) = (app.as_weak(), std::rc::Rc::clone(&wired.compositor_scale));
    app.window()
        .on_winit_window_event(move |_window, event| match (event, weak.upgrade()) {
            (WindowEvent::ScaleFactorChanged { .. } | WindowEvent::Resized(_), Some(app)) => {
                crate::keep_couch_scale(&app, &last_scale, event)
            }
            _ => EventResult::Propagate,
        });

    app.show()?;
    if couch_active {
        app.invoke_focus_active_sidebar_item();
    }
    PAGE.set(Some((app.clone_strong(), wired, announcement)));
    // This returns at once: the browser's own loop is the window's,
    // and runs it from here on. Not the window's own `run`, which hides
    // the window once the loop returns.
    slint::run_event_loop()
}
