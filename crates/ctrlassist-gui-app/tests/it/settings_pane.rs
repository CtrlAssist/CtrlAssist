//! The Settings pane: the tray's notification switches as the window
//! shows them, and what each asks of the tray.

use std::cell::RefCell;
use std::rc::Rc;

use ctrlassist::{ErrorCode, NotificationSettings, NotificationSettingsPatch};
use ctrlassist_gui::settings::{not_set, patch, shown};
use ctrlassist_gui::state::{Presence, Snapshot};
use ctrlassist_gui::{AppWindow, Couch, Pane, Tray};
use i_slint_backend_testing::ElementHandle;
use slint::ComponentHandle;
use slint::platform::Key;

use crate::support::{find_by_accessible_id, middle, press, press_text, settle, wheel};

/// The window on the Settings pane, tall enough that nothing of the
/// pane is scrolled out of the element tree.
fn app() -> AppWindow {
    i_slint_backend_testing::init_no_event_loop();
    let app = AppWindow::new().expect("the window builds on the testing backend");
    app.set_active_pane(Pane::Settings);
    app.window()
        .set_size(slint::LogicalSize::new(1000.0, 1600.0));
    settle();
    app
}

fn switch_is(app: &AppWindow, id: &str) -> (bool, bool) {
    let switch = find_by_accessible_id(app, id).unwrap_or_else(|| unreachable!("{id} is there"));
    (
        switch.accessible_checked().unwrap_or(false),
        switch.accessible_enabled().unwrap_or(false),
    )
}

const SWITCHES: [&str; 4] = [
    "settings-notify-setup-started",
    "settings-notify-setup-trouble",
    "settings-notify-pad-connection",
    "settings-notify-refused",
];

#[test]
fn each_switch_asks_for_its_own_change_and_nothing_else() {
    for (key, changed) in [
        (
            "setup_started",
            NotificationSettingsPatch {
                setup_started: Some(false),
                ..NotificationSettingsPatch::default()
            },
        ),
        (
            "setup_trouble",
            NotificationSettingsPatch {
                setup_trouble: Some(false),
                ..NotificationSettingsPatch::default()
            },
        ),
        (
            "pad_connection",
            NotificationSettingsPatch {
                pad_connection: Some(false),
                ..NotificationSettingsPatch::default()
            },
        ),
        (
            "refused",
            NotificationSettingsPatch {
                refused: Some(false),
                ..NotificationSettingsPatch::default()
            },
        ),
    ] {
        assert_eq!(patch(key, false), Some(changed), "{key}");
    }
    assert_eq!(patch("something-else", true), None);
    let all_but_one = NotificationSettings {
        pad_connection: false,
        ..NotificationSettings::default()
    };
    let shown = shown(all_but_one);
    assert!(shown.setup_started && shown.setup_trouble && shown.refused);
    assert!(!shown.pad_connection);
}

/// A switch the tray couldn't keep, its file being unwritable, is said
/// plainly with where the file is and why; another refusal as the tray
/// gave it.
#[test]
fn a_switch_the_tray_could_not_write_says_so_and_where() {
    let unwritable = ctrlassist::Error::Rpc {
        code: ErrorCode::SettingsUnwritable,
        message: "/home/someone/.config/ctrlassist/tray.toml: Permission denied (os error 13)"
            .to_string(),
    };
    assert_eq!(
        not_set(&unwritable),
        "The tray couldn't write its settings file, so the switch is as it was: /home/someone/.config/ctrlassist/tray.toml: Permission denied (os error 13)"
    );
    let other = ctrlassist::Error::Rpc {
        code: ErrorCode::BadRequest,
        message: "not a patch".to_string(),
    };
    assert_eq!(
        not_set(&other),
        "The tray didn't take that: not a patch (bad-request)"
    );
}

/// With no tray the switches are there, as last known and disabled,
/// under a line that says why; with one they are the tray's own and can
/// be set.
#[test]
fn the_switches_follow_the_tray_and_wait_for_one() {
    let app = app();
    // As the window opens it isn't known whether a tray runs: the
    // switches wait, and nothing says there is none.
    assert!(find_by_accessible_id(&app, "settings-tray-offline").is_none());
    for id in SWITCHES {
        assert_eq!(switch_is(&app, id), (true, false), "{id}");
    }
    Snapshot {
        presence: Presence::Unknown,
        tray_presence: Presence::Unknown,
        ..Snapshot::default()
    }
    .show(&app);
    settle();
    assert!(find_by_accessible_id(&app, "settings-tray-offline").is_none());
    // Known to be none.
    Snapshot::default().show(&app);
    settle();
    assert!(find_by_accessible_id(&app, "settings-tray-offline").is_some());
    for id in SWITCHES {
        assert_eq!(switch_is(&app, id), (true, false), "{id}");
    }
    let test = find_by_accessible_id(&app, "settings-notify-test").unwrap();
    assert_eq!(test.accessible_enabled(), Some(false));

    Snapshot {
        presence: Presence::Up,
        tray_presence: Presence::Up,
        tray_config: "/somewhere/tray.toml".to_string(),
        notifications: Some(NotificationSettings {
            pad_connection: false,
            ..NotificationSettings::default()
        }),
        ..Snapshot::default()
    }
    .show(&app);
    settle();
    assert!(find_by_accessible_id(&app, "settings-tray-offline").is_none());
    assert_eq!(
        switch_is(&app, "settings-notify-pad-connection"),
        (false, true)
    );
    assert_eq!(switch_is(&app, "settings-notify-refused"), (true, true));
    assert_eq!(
        app.global::<Tray>().get_config_path(),
        "/somewhere/tray.toml"
    );

    // The tray gone again, they stay as it left them.
    Snapshot::default().show(&app);
    settle();
    assert!(find_by_accessible_id(&app, "settings-tray-offline").is_some());
    assert_eq!(
        switch_is(&app, "settings-notify-pad-connection"),
        (false, false)
    );
    assert_eq!(
        app.global::<Tray>().get_config_path(),
        "/somewhere/tray.toml"
    );
}

/// A switch and the test button reach the tray by the pane's callbacks,
/// each switch under the tray's own key for it.
#[test]
fn a_switch_and_the_test_button_ask_the_tray() {
    let app = app();
    Snapshot {
        presence: Presence::Up,
        tray_presence: Presence::Up,
        notifications: Some(NotificationSettings::default()),
        ..Snapshot::default()
    }
    .show(&app);
    settle();
    let asked = Rc::new(RefCell::new(Vec::new()));
    let tray = app.global::<Tray>();
    tray.on_set_notification({
        let asked = Rc::clone(&asked);
        move |key, on| asked.borrow_mut().push(format!("{key}={on}"))
    });
    tray.on_send_test_notification({
        let asked = Rc::clone(&asked);
        move || asked.borrow_mut().push("test".to_string())
    });
    for id in SWITCHES {
        find_by_accessible_id(&app, id)
            .unwrap()
            .invoke_accessible_default_action();
        settle();
    }
    find_by_accessible_id(&app, "settings-notify-test")
        .unwrap()
        .invoke_accessible_default_action();
    settle();
    assert_eq!(
        *asked.borrow(),
        [
            "setup_started=false",
            "setup_trouble=false",
            "pad_connection=false",
            "refused=false",
            "test"
        ]
    );
}

/// A switch asks and shows what the tray then publishes, after a toggle
/// as before it: a refused request leaves it showing the tray's
/// setting, and a change made elsewhere reaches it.
#[test]
fn a_switch_shows_the_tray_s_setting_and_not_what_was_asked() {
    let app = app();
    let tray_says = |setup_started: bool| {
        Snapshot {
            presence: Presence::Up,
            tray_presence: Presence::Up,
            notifications: Some(NotificationSettings {
                setup_started,
                ..NotificationSettings::default()
            }),
            ..Snapshot::default()
        }
        .show(&app);
        settle();
    };
    tray_says(true);
    let asked = Rc::new(RefCell::new(Vec::new()));
    app.global::<Tray>().on_set_notification({
        let asked = Rc::clone(&asked);
        move |key, on| asked.borrow_mut().push(format!("{key}={on}"))
    });
    let id = "settings-notify-setup-started";
    find_by_accessible_id(&app, id)
        .unwrap()
        .invoke_accessible_default_action();
    settle();
    assert_eq!(*asked.borrow(), ["setup_started=false"]);
    // Nothing published yet, or the tray refused: as it was.
    assert_eq!(switch_is(&app, id), (true, true));
    tray_says(false);
    assert_eq!(switch_is(&app, id), (false, true));
    // Turned on again from the tray's file or another window.
    tray_says(true);
    assert_eq!(switch_is(&app, id), (true, true));
}

/// Right from the sidebar lands on the pane's first control: the first
/// notification switch, or couch mode while there is no tray to set
/// the switches.
#[test]
fn keys_into_the_pane_land_on_its_first_control() {
    use ctrlassist_gui::{Nav, keys, nav};
    let app = app();
    let _ = nav::wire(&app);
    keys::bind_key_router(&app);
    app.show().expect("the testing backend shows a window");
    let focus = app.global::<Nav>();
    for (tray, first) in [
        (true, "settings-notify-setup-started"),
        (false, "settings-couch-mode"),
    ] {
        app.global::<Tray>().set_available(tray);
        app.invoke_focus_active_sidebar_item();
        settle();
        press(&app, Key::RightArrow);
        assert_eq!(focus.get_focus_id(), first, "with a tray: {tray}");
    }
}

/// Couch mode's two controls are in the pane, and not where the
/// preference is kept.
#[test]
fn couch_mode_is_set_from_the_pane() {
    let app = app();
    settle();
    for id in [
        "settings-couch-mode",
        "settings-couch-scale",
        "settings-help-couch",
        "settings-help-notify",
    ] {
        assert!(find_by_accessible_id(&app, id).is_some(), "{id}");
    }
    // Where the file is kept is About's to say, not this pane's.
    assert!(find_by_accessible_id(&app, "settings-couch-path").is_none());
}

/// The pane fits a narrow window as the About pane does: couch mode's
/// least, a desktop window tiled narrower than its own least, and the
/// least a desktop declares, with nothing drawn past the window's edge,
/// nor a label past its button.
#[test]
fn the_pane_fits_a_narrow_window() {
    let app = app();
    Snapshot {
        presence: Presence::Up,
        tray_presence: Presence::Up,
        tray_config: "/somewhere/tray.toml".to_string(),
        notifications: Some(NotificationSettings::default()),
        ..Snapshot::default()
    }
    .show(&app);
    app.show().expect("the testing backend shows a window");
    for (couch, width) in [(true, 480.0), (false, 587.0), (false, 720.0)] {
        app.global::<Couch>().set_active(couch);
        app.window()
            .set_size(slint::LogicalSize::new(width, 1600.0));
        settle();
        assert!(find_by_accessible_id(&app, "settings-notify-refused").is_some());
        assert_eq!(
            crate::support::overruns(&app, width),
            Vec::<String>::new(),
            "couch {couch} at {width}"
        );
    }
}

/// Every scale the Scale spin box asks for, each taken up as the
/// window's own handler takes it, so the box is shown what it asked.
fn record_scale(app: &AppWindow) -> Rc<RefCell<Vec<i32>>> {
    let asked: Rc<RefCell<Vec<i32>>> = Rc::default();
    let set = asked.clone();
    let weak = app.as_weak();
    app.global::<Couch>().on_scale_changed(move |percent| {
        set.borrow_mut().push(percent);
        if let Some(app) = weak.upgrade() {
            app.global::<Couch>().set_scale_percent(percent);
        }
    });
    asked
}

/// The Scale spin box focused by keys, as a remote or a keyboard moves
/// to it: from the sidebar into the pane, then down its rows.
fn focus_scale_by_keys(app: &AppWindow) -> ElementHandle {
    use ctrlassist_gui::{Nav, keys, nav};
    let _ = nav::wire(app);
    keys::bind_key_router(app);
    app.show().expect("the testing backend shows a window");
    app.global::<Tray>().set_available(false);
    app.invoke_focus_active_sidebar_item();
    settle();
    press(app, Key::RightArrow);
    let focus = app.global::<Nav>();
    for _ in 0..4 {
        if focus.get_focus_id() == SCALE {
            break;
        }
        press(app, Key::DownArrow);
    }
    assert_eq!(focus.get_focus_id(), SCALE);
    find_by_accessible_id(app, SCALE).expect("the Scale row is in view")
}

const SCALE: &str = "settings-couch-scale";

/// The scale the Scale spin box shows.
fn scale_shown(app: &AppWindow) -> Option<String> {
    find_by_accessible_id(app, SCALE)
        .expect("the Scale row is in view")
        .accessible_value()
        .map(|value| value.to_string())
}

/// The Settings pane scrolled to its end in a window too short for it,
/// with what the Scale spin box asks of the window recorded and the box
/// itself, unfocused, under nothing but the pointer.
fn scrolled_to_scale() -> (AppWindow, Rc<RefCell<Vec<i32>>>) {
    use i_slint_backend_testing::ElementQuery;
    let app = app();
    app.show().expect("the testing backend shows a window");
    app.window()
        .set_size(slint::LogicalSize::new(1000.0, 420.0));
    settle();
    let asked = record_scale(&app);
    // The pane's own padding, left of every row: nothing there but the
    // scroll view.
    let pane = ElementQuery::from_root(&app)
        .match_descendants()
        .match_type_name("SettingsPane")
        .find_first()
        .expect("the window shows the Settings pane");
    let margin = slint::LogicalPosition::new(pane.absolute_position().x + 8.0, 200.0);
    wheel(&app, margin, -5000.0);
    assert!(
        find_by_accessible_id(&app, SCALE).is_some(),
        "the pane's end, with the Scale row, is in view"
    );
    (app, asked)
}

/// A wheel notch over the unfocused Scale spin box scrolls the pane and
/// changes nothing: the box steps only while it has focus.
#[test]
fn a_wheel_notch_over_the_unfocused_scale_scrolls_the_pane_and_sets_nothing() {
    let (app, asked) = scrolled_to_scale();
    let scale = find_by_accessible_id(&app, SCALE).expect("in view");
    let (before_y, before) = (scale.absolute_position().y, scale.accessible_value());
    wheel(&app, middle(&scale), 60.0);
    let scale = find_by_accessible_id(&app, SCALE).expect("still in view");
    assert_eq!(asked.borrow().as_slice(), &[] as &[i32], "no scale was set");
    assert_eq!(
        scale.accessible_value(),
        before,
        "the box shows the scale it had"
    );
    assert!(
        scale.absolute_position().y > before_y,
        "the pane scrolled up under the pointer: the box stayed at {before_y}"
    );
}

/// A touchpad's stream of small deltas over the unfocused Scale spin box
/// scrolls the pane by their sum and changes nothing, rather than one
/// step per event.
#[test]
fn a_touchpad_scroll_over_the_unfocused_scale_scrolls_the_pane_and_sets_nothing() {
    let (app, asked) = scrolled_to_scale();
    let scale = find_by_accessible_id(&app, SCALE).expect("in view");
    let (before_y, before) = (scale.absolute_position().y, scale.accessible_value());
    let at = middle(&scale);
    for _ in 0..8 {
        wheel(&app, at, 3.0);
    }
    let scale = find_by_accessible_id(&app, SCALE).expect("still in view");
    assert_eq!(asked.borrow().as_slice(), &[] as &[i32], "no scale was set");
    assert_eq!(
        scale.accessible_value(),
        before,
        "the box shows the scale it had"
    );
    assert!(
        scale.absolute_position().y > before_y,
        "the pane scrolled up under the pointer: the box stayed at {before_y}"
    );
}

/// On a desktop as in couch mode, the wheel steps the Scale spin box
/// only while it's entered: over the box reached by keys it passes on,
/// over the box entered with Return it steps the scale, up or down, each
/// step set at once, and once Escape has left the box it passes on
/// again.
#[test]
fn the_wheel_steps_the_scale_only_while_entered() {
    let app = app();
    let asked = record_scale(&app);
    let scale = focus_scale_by_keys(&app);
    let at = middle(&scale);
    wheel(&app, at, 60.0);
    assert_eq!(
        asked.borrow().as_slice(),
        &[] as &[i32],
        "the wheel set the scale of a box the keys reached"
    );
    press(&app, Key::Return);
    wheel(&app, at, 60.0);
    wheel(&app, at, 60.0);
    wheel(&app, at, -60.0);
    assert_eq!(asked.borrow().as_slice(), [150, 160, 150]);
    assert_eq!(scale_shown(&app).as_deref(), Some("150"));
    press(&app, Key::Escape);
    wheel(&app, at, 60.0);
    assert_eq!(asked.borrow().as_slice(), [150, 160, 150], "after Escape");
}

/// At a bound a step has nowhere to go, and sets nothing: not the wheel,
/// not Up or Down in the entered box, not a screen reader's increment or
/// decrement. The scale it would set again is the one already kept and
/// applied, and Up or Down at the bound stays in the box rather than
/// walking to the row beside it.
#[test]
fn a_step_past_a_bound_of_the_scale_sets_nothing() {
    use ctrlassist_gui::Nav;
    let app = app();
    let asked = record_scale(&app);
    let couch = app.global::<Couch>();
    couch.set_scale_percent(couch.get_scale_max_percent());
    let scale = focus_scale_by_keys(&app);
    let at = middle(&scale);
    let nav = app.global::<Nav>();
    press(&app, Key::Return);
    wheel(&app, at, 60.0);
    press(&app, Key::UpArrow);
    scale.invoke_accessible_increment_action();
    settle();
    assert_eq!(asked.borrow().as_slice(), &[] as &[i32], "past the maximum");
    assert_eq!(nav.get_focus_id(), SCALE, "Up at the maximum stayed");
    assert!(nav.get_number_entered(), "in the entered box");
    // A step that changes the scale still sets it.
    wheel(&app, at, -60.0);
    assert_eq!(asked.borrow().as_slice(), [240]);

    couch.set_scale_percent(couch.get_scale_min_percent());
    settle();
    wheel(&app, at, -60.0);
    press(&app, Key::DownArrow);
    scale.invoke_accessible_decrement_action();
    settle();
    assert_eq!(asked.borrow().as_slice(), [240], "past the minimum");
    assert_eq!(scale_shown(&app).as_deref(), Some("100"));
    assert_eq!(nav.get_focus_id(), SCALE, "Down at the minimum stayed");
}

/// The Scale spin box entered with Return moves the caret on Left and
/// Right, as any text does, and sets nothing until Return: the digit
/// typed after them lands where they put it.
#[test]
fn left_and_right_in_the_entered_scale_move_the_caret() {
    let app = app();
    let asked = record_scale(&app);
    focus_scale_by_keys(&app);
    press(&app, Key::Return);
    // "140": the start, two on, one back: between the 1 and the 4,
    // where Delete takes the 4 and the digit typed goes in its place.
    press(&app, Key::Home);
    press(&app, Key::RightArrow);
    press(&app, Key::RightArrow);
    press(&app, Key::LeftArrow);
    assert_eq!(
        asked.borrow().as_slice(),
        &[] as &[i32],
        "Left and Right set a scale"
    );
    press(&app, Key::Delete);
    press_text(&app, "2".into());
    press(&app, Key::Return);
    assert_eq!(asked.borrow().as_slice(), [120]);
}

/// Couch mode's Scale spin box follows the desktop's rule: reached by
/// the arrows it's a ring, Return enters it, Up and Down step it, typing
/// edits it, Return commits and Escape reverts, and either leaves it with
/// focus on it, the arrows walking the rows again.
#[test]
fn in_couch_mode_the_scale_steps_and_types_only_after_return() {
    use ctrlassist_gui::Nav;
    let app = app();
    let asked = record_scale(&app);
    app.global::<Couch>().set_active(true);
    focus_scale_by_keys(&app);
    let nav = app.global::<Nav>();
    // A ring: typed digits are ignored, Right walks the row (alone in
    // it, the box stays), and Up walks to the row above.
    press_text(&app, "9".into());
    press(&app, Key::RightArrow);
    assert_eq!(asked.borrow().as_slice(), &[] as &[i32], "while a ring");
    assert_eq!(nav.get_focus_id(), SCALE, "Right stayed on the row");
    press(&app, Key::UpArrow);
    assert_eq!(nav.get_focus_id(), "settings-couch-mode", "Up walked a row");
    press(&app, Key::DownArrow);
    assert_eq!(nav.get_focus_id(), SCALE);
    // Return enters: Up steps, staying on the box, typing replaces the
    // scale, Return commits.
    press(&app, Key::Return);
    press(&app, Key::UpArrow);
    assert_eq!(asked.borrow().as_slice(), [150], "Up stepped once entered");
    assert_eq!(nav.get_focus_id(), SCALE, "and stayed on the box");
    press(&app, Key::Escape);
    press(&app, Key::Return);
    for digit in ["2", "0", "0"] {
        press_text(&app, digit.into());
    }
    press(&app, Key::Return);
    assert_eq!(asked.borrow().as_slice(), [150, 200]);
    // Escape reverts what was typed.
    press(&app, Key::Return);
    press_text(&app, "3".into());
    press(&app, Key::Escape);
    assert_eq!(
        asked.borrow().as_slice(),
        [150, 200],
        "Escape reverted the typed scale"
    );
    assert_eq!(scale_shown(&app).as_deref(), Some("200"));
    // Left: Up walks the rows again.
    assert_eq!(nav.get_focus_id(), SCALE);
    press(&app, Key::UpArrow);
    assert_eq!(nav.get_focus_id(), "settings-couch-mode");
    assert_eq!(asked.borrow().len(), 2, "{:?}", asked.borrow());
}

/// In couch mode the Scale spin box walked onto is idle, its row's stop:
/// the wheel over it steps nothing until Return enters it, as on a
/// desktop, and nothing again once Escape has left it.
#[test]
fn in_couch_mode_the_wheel_steps_the_scale_only_while_entered() {
    let app = app();
    let asked = record_scale(&app);
    app.global::<Couch>().set_active(true);
    let scale = focus_scale_by_keys(&app);
    let at = middle(&scale);
    wheel(&app, at, 60.0);
    assert_eq!(
        asked.borrow().as_slice(),
        &[] as &[i32],
        "the wheel set the scale of an idle box"
    );
    press(&app, Key::Return);
    wheel(&app, at, 60.0);
    assert_eq!(asked.borrow().as_slice(), [150]);
    press(&app, Key::Escape);
    wheel(&app, at, 60.0);
    assert_eq!(asked.borrow().as_slice(), [150], "after Escape");
}
