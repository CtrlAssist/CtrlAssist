//! Helpers shared by the GUI element-tree suites: `accessible-id` finders
//! and a key driver for the testing backend (docs/testing.md, "GUI
//! testing").

use std::ops::ControlFlow;
use std::time::Duration;

use ctrlassist_gui::AppWindow;
use i_slint_backend_testing::{ElementHandle, ElementQuery};
use slint::platform::{Key, WindowEvent};
use slint::{ComponentHandle, SharedString};

/// Find the (single) widget whose `accessible-id` matches. The testing
/// backend ships `find_by_accessible_label` and `find_by_element_id` but
/// no `find_by_accessible_id`; we reach for the property via
/// `match_predicate` until upstream adds a direct finder.
///
/// Slint propagates accessibility properties to descendants, so the
/// underlying query returns one hit per matching descendant —
/// conceptually all the same widget. Take the first.
pub(crate) fn find_by_accessible_id(app: &AppWindow, id: &str) -> Option<ElementHandle> {
    query_by_id(app, id).find_first()
}

fn query_by_id(app: &AppWindow, id: &str) -> ElementQuery {
    let id = id.to_string();
    ElementQuery::from_root(app)
        .match_descendants()
        .match_predicate(move |e| e.accessible_id().as_deref() == Some(id.as_str()))
}

/// Press and release one key on the app's window, then [`settle`].
///
/// Dispatch is synchronous: Slint routes the key through the focused
/// item's capture and bubble handlers and applies its own Tab traversal
/// before this returns, so a test can assert right after. Focus is read
/// through `Nav.focus-id`, the stop that last reported taking it, through
/// the focused control's ring ([`ring_shown`]), or through what the
/// control does on Return or on typed text.
pub(crate) fn press(app: &AppWindow, key: Key) {
    press_text(app, key.into());
}

/// [`press`] for text a keyboard would type (one character, or a Slint
/// key name already converted).
pub(crate) fn press_text(app: &AppWindow, text: SharedString) {
    let window = app.window();
    window.dispatch_event(WindowEvent::KeyPressed { text: text.clone() });
    window.dispatch_event(WindowEvent::KeyReleased { text });
    settle();
}

/// Run the deferred work a key may have queued: advance the backend's
/// mock clock past a frame and fire due timers, so zero-interval timers
/// (deferred focus, synthesized keys) have run before the test asserts;
/// then the change handlers, and the making of the rows a model's change
/// asked for.
pub(crate) fn settle() {
    elapse(16);
}

/// One more [`settle`], after a model's rows change under focus. A settle
/// makes the rows the change asked for, as a drawn frame does, but after
/// the timers it fires; the row made again for the item whose row had
/// focus asks for it back through its list's 1 ms timer, which only the
/// next settle fires. Until then nothing has focus, and the next key
/// reaches no control.
pub(crate) fn refocus() {
    settle();
}

/// Advance the backend's mock clock by `millis` and run what came due:
/// timers, and animations such as a wheel scroll's (180 ms in Slint's
/// Flickable), which [`settle`]'s one frame leaves mid-flight.
pub(crate) fn elapse(millis: u64) {
    i_slint_backend_testing::mock_elapsed_time(Duration::from_millis(millis));
    slint::platform::update_timers_and_animations();
}

/// One wheel event at `at` in the window, as a pointer resting there
/// sends it, then the wheel scroll's animation run out. A notch of a
/// mouse wheel is 60 logical pixels in Slint's winit backend; a
/// touchpad sends a stream of a few pixels each.
pub(crate) fn wheel(app: &AppWindow, at: slint::LogicalPosition, delta_y: f32) {
    let window = app.window();
    window.dispatch_event(WindowEvent::PointerMoved { position: at });
    window.dispatch_event(WindowEvent::PointerScrolled {
        position: at,
        delta_x: 0.0,
        delta_y,
    });
    elapse(300);
}

/// The middle of an element, in the window.
pub(crate) fn middle(element: &ElementHandle) -> slint::LogicalPosition {
    let at = element.absolute_position();
    let size = element.size();
    slint::LogicalPosition::new(at.x + size.width / 2.0, at.y + size.height / 2.0)
}

/// Shift+Tab, the way a keyboard or a gamepad's left shoulder sends it:
/// Shift held around a Tab. Slint turns that into backtab itself; the
/// `Backtab` key code never arrives from a real window.
pub(crate) fn press_shift_tab(app: &AppWindow) {
    let window = app.window();
    let shift: SharedString = Key::Shift.into();
    let tab: SharedString = Key::Tab.into();
    window.dispatch_event(WindowEvent::KeyPressed {
        text: shift.clone(),
    });
    window.dispatch_event(WindowEvent::KeyPressed { text: tab.clone() });
    window.dispatch_event(WindowEvent::KeyReleased { text: tab });
    window.dispatch_event(WindowEvent::KeyReleased { text: shift });
    settle();
}

/// A key with Alt held around it.
pub(crate) fn press_with_alt(app: &AppWindow, key: Key) {
    let window = app.window();
    let alt: SharedString = Key::Alt.into();
    let text: SharedString = key.into();
    window.dispatch_event(WindowEvent::KeyPressed { text: alt.clone() });
    window.dispatch_event(WindowEvent::KeyPressed { text: text.clone() });
    window.dispatch_event(WindowEvent::KeyReleased { text });
    window.dispatch_event(WindowEvent::KeyReleased { text: alt });
    settle();
}

/// The panes, one of which the window shows beside its sidebar.
const PANES: [&str; 4] = ["PadsPane", "ProfilesPane", "SettingsPane", "AboutPane"];

/// What the pane shown draws where it can't be seen or read whole: a
/// focusable or a text past the window's left or right edge, in one walk
/// of what is shown, and a control's text past the control's own edges,
/// as a label squeezed out of its button is. Each by its element and the
/// last `accessible-id` the walk passed. The pane alone, as it is what a
/// narrower window narrows: the sidebar keeps its width whatever the
/// window's.
///
/// The walk, as every query, passes over what isn't shown, so a window
/// checked with it is made tall enough that nothing scrolls.
pub(crate) fn overruns(app: &AppWindow, width: f32) -> Vec<String> {
    let pane = ElementQuery::from_root(app)
        .match_descendants()
        .match_predicate(|element| {
            element
                .type_name()
                .is_some_and(|kind| PANES.contains(&kind.as_str()))
        })
        .find_first()
        .expect("the window shows a pane");
    let mut named = String::new();
    let mut controls = Vec::new();
    let mut out = Vec::new();
    pane.visit_descendants(|element: ElementHandle| {
        if let Some(id) = element.accessible_id().filter(|id| !id.is_empty()) {
            named = id.to_string();
        }
        let kind = element.type_name().unwrap_or_default();
        let (left, right) = edges(&element);
        if matches!(kind.as_str(), "Text" | "FocusScope" | "TextInput")
            && (left < -0.5 || right > width + 0.5)
        {
            let element = element.id().unwrap_or_default();
            out.push(format!(
                "{kind} {element} after {named} spans {left} to {right}"
            ));
        }
        if element
            .bases()
            .is_some_and(|mut bases| bases.any(|base| base == "Focusable"))
        {
            controls.push((element, named.clone()));
        }
        ControlFlow::<()>::Continue(())
    });
    for (control, named) in controls {
        let (from, to) = edges(&control);
        // A `SlideText`'s label is as wide as its text, and slides
        // through the clip around it to show what doesn't fit.
        for text in control
            .query_descendants()
            .match_type_name("Text")
            .match_predicate(|text| text.id().is_none_or(|id| id != "SlideText::label"))
            .find_all()
        {
            let (left, right) = edges(&text);
            if left < from - 0.5 || right > to + 0.5 {
                let kind = control.type_name().unwrap_or_default();
                out.push(format!(
                    "a text of {kind} {named} spans {left} to {right}, past its {from} to {to}"
                ));
            }
        }
    }
    out
}

/// An element's left and right edges in the window.
fn edges(element: &ElementHandle) -> (f32, f32) {
    let left = element.absolute_position().x;
    (left, left + element.size().width)
}

/// Every element reporting the `accessible-id`: a pane that makes one
/// detail per row has a control of that id in each.
pub(crate) fn find_all_by_accessible_id(app: &AppWindow, id: &str) -> Vec<ElementHandle> {
    query_by_id(app, id).find_all()
}

/// Whether the control of that id shows its focus ring.
pub(crate) fn ring_shown(app: &AppWindow, id: &str) -> bool {
    find_by_accessible_id(app, id)
        .and_then(|control| {
            control
                .query_descendants()
                .match_type_name("FocusRing")
                .find_first()
        })
        .is_some_and(|ring| ring.computed_opacity() > 0.0)
}

/// Activates the one control of that id that is showing.
pub(crate) fn activate_shown(app: &AppWindow, id: &str) {
    find_all_by_accessible_id(app, id)
        .into_iter()
        .find(|control| {
            control.computed_opacity() > 0.0 && control.accessible_enabled().unwrap_or(false)
        })
        .unwrap_or_else(|| unreachable!("no control `{id}` is showing and enabled"))
        .invoke_accessible_default_action();
    // A move between panes lands focus through a chain of deferred
    // steps (the new pane is made, a request goes unanswered, the
    // fallback asks the column), each a timer of its own.
    for _ in 0..4 {
        settle();
    }
}

/// A daemon's own state as it publishes it, for a snapshot a test
/// makes: how it hides pads, the hiding service's version if it gave
/// one, where it keeps the user's files, and whether its input thread
/// has real-time scheduling.
pub(crate) fn daemon_state(
    hiding: ctrlassist::Hiding,
    hider: Option<&str>,
    config: &str,
    realtime: bool,
) -> ctrlassist::DaemonState {
    ctrlassist::DaemonState {
        version: ctrlassist_protocol::VERSION.to_string(),
        realtime,
        hiding,
        config: config.to_string(),
        hider_version: hider.map(str::to_string),
        hider_socket: "/run/ctrlassist/hider.sock".to_string(),
        audio: ctrlassist::Audio::Idle,
    }
}
