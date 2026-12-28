//! What the pad whose detail is open holds now, drawn as it changes.
//!
//! The window asks for a pad as that pad's detail opens and for none as
//! it closes (the `Live` global's `watch`). While one is asked for, its mirror is
//! kept, which is what has the daemon publish the pad's state; with none
//! asked for, nothing is kept and the daemon publishes nothing. States
//! come faster than a busy window draws, and each is the whole of what
//! the pad holds: only the newest is drawn, and the rest are dropped.

use std::cell::RefCell;
use std::rc::Rc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, PoisonError};

use ctrlassist::{DaemonClient, PadSnapshot, SnapshotButton, SnapshotTouch};
use slint::{ComponentHandle, SharedString};

use crate::{AppWindow, Live, LiveState, on_ui};

/// The newest state to draw, between the task that is handed them and
/// the window's thread, which draws.
#[derive(Debug, Default)]
pub struct Newest {
    state: Mutex<Option<PadSnapshot>>,
    /// Whether the window's thread has been asked to draw and hasn't
    /// yet.
    asked: AtomicBool,
}

impl Newest {
    /// Keeps `state` in place of any not yet drawn, and says whether the
    /// window's thread is to be asked to draw: not while it has been
    /// asked already, so a burst of states asks once.
    pub fn offer(&self, state: PadSnapshot) -> bool {
        *self.state.lock().unwrap_or_else(PoisonError::into_inner) = Some(state);
        !self.asked.swap(true, Ordering::AcqRel)
    }

    /// The state to draw, for the window's thread: the newest offered
    /// since the last one taken.
    pub fn take(&self) -> Option<PadSnapshot> {
        self.asked.store(false, Ordering::Release);
        self.state
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .take()
    }
}

/// A pad's state as the window draws it.
#[must_use]
pub fn state_of(snapshot: &PadSnapshot) -> LiveState {
    let held = |button| snapshot.is_held(button);
    let touched = |touch| snapshot.is_touched(touch);
    let [first, second] = snapshot.touchpad.unwrap_or_default();
    // A Steam Controller's trackpad reports one finger.
    let [left, _] = snapshot.second_touchpad.unwrap_or_default();
    let motion = snapshot.motion.unwrap_or_default();
    LiveState {
        left_x: snapshot.left[0],
        left_y: snapshot.left[1],
        right_x: snapshot.right[0],
        right_y: snapshot.right[1],
        left_trigger: snapshot.triggers[0],
        right_trigger: snapshot.triggers[1],
        south: held(SnapshotButton::South),
        east: held(SnapshotButton::East),
        north: held(SnapshotButton::North),
        west: held(SnapshotButton::West),
        left_bumper: held(SnapshotButton::LeftBumper),
        right_bumper: held(SnapshotButton::RightBumper),
        select: held(SnapshotButton::Select),
        start: held(SnapshotButton::Start),
        mode: held(SnapshotButton::Mode),
        left_thumb: held(SnapshotButton::LeftThumb),
        right_thumb: held(SnapshotButton::RightThumb),
        dpad_up: held(SnapshotButton::DpadUp),
        dpad_down: held(SnapshotButton::DpadDown),
        dpad_left: held(SnapshotButton::DpadLeft),
        dpad_right: held(SnapshotButton::DpadRight),
        touchpad_click: held(SnapshotButton::Touchpad),
        has_motion: snapshot.motion.is_some(),
        gyro_x: motion.gyro[0],
        gyro_y: motion.gyro[1],
        gyro_z: motion.gyro[2],
        accel_x: motion.accel[0],
        accel_y: motion.accel[1],
        accel_z: motion.accel[2],
        has_touchpad: snapshot.touchpad.is_some(),
        touch_1: first.down,
        touch_1_x: first.x,
        touch_1_y: first.y,
        touch_2: second.down,
        touch_2_x: second.x,
        touch_2_y: second.y,
        second_touch: left.down,
        second_touch_x: left.x,
        second_touch_y: left.y,
        second_touchpad_click: held(SnapshotButton::SecondTouchpad),
        upper_left_back: held(SnapshotButton::UpperLeftBack),
        upper_right_back: held(SnapshotButton::UpperRightBack),
        lower_left_back: held(SnapshotButton::LowerLeftBack),
        lower_right_back: held(SnapshotButton::LowerRightBack),
        left_stick_touch: touched(SnapshotTouch::LeftStick),
        right_stick_touch: touched(SnapshotTouch::RightStick),
        left_grip_touch: touched(SnapshotTouch::LeftGrip),
        right_grip_touch: touched(SnapshotTouch::RightGrip),
    }
}

/// Draws `snapshot` as the state of the pad `pad`, if that is still the
/// pad followed: a state on its way as the detail closed is another
/// pad's by the time it would be drawn.
pub fn draw(app: &AppWindow, pad: &str, snapshot: &PadSnapshot) {
    let live = app.global::<Live>();
    if live.get_pad() == pad {
        live.set_state(state_of(snapshot));
        live.set_has_state(true);
    }
}

/// Binds the window's asking to `follow`, which is called with a pad's
/// id as that pad is to be followed and gives back whatever follows it:
/// that is dropped as another pad, or none, is asked for, and with it
/// the following ends. One pad is followed at a time.
pub fn wire_with<F: 'static>(app: &AppWindow, follow: impl Fn(&str) -> F + 'static) {
    let (weak, followed) = (app.as_weak(), Rc::new(RefCell::new(None::<F>)));
    app.global::<Live>().on_watch(move |pad: SharedString| {
        // The one before ends first, so the daemon is never asked for
        // two.
        drop(followed.borrow_mut().take());
        if let Some(app) = weak.upgrade() {
            let live = app.global::<Live>();
            live.set_has_state(false);
            live.set_pad(pad.clone());
        }
        if !pad.is_empty() {
            *followed.borrow_mut() = Some(follow(pad.as_str()));
        }
    });
}

/// A task that ends when this is dropped.
struct Following(tokio::task::JoinHandle<()>);

impl Drop for Following {
    fn drop(&mut self) {
        self.0.abort();
    }
}

/// Follows the pad the window asks for through the daemon, drawing the
/// newest state it is handed.
pub(crate) fn wire(app: &AppWindow, daemon: &DaemonClient) {
    let (weak, client) = (app.as_weak(), daemon.clone());
    wire_with(app, move |pad| {
        let (weak, client, pad) = (weak.clone(), client.clone(), pad.to_string());
        Following(tokio::spawn(async move {
            let mut mirror = client.mirror_pad(&pad);
            let newest = Arc::new(Newest::default());
            loop {
                mirror.wait_changed().await;
                let Some(state) = mirror.latest() else {
                    continue;
                };
                if newest.offer(state) {
                    let (newest, pad) = (Arc::clone(&newest), pad.clone());
                    on_ui(&weak, move |app| {
                        if let Some(state) = newest.take() {
                            draw(&app, &pad, &state);
                        }
                    });
                }
            }
        }))
    });
}
