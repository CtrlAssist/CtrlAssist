//! The LIVE group of a pad's detail: which pad the window asks to
//! follow and when it stops, what of a pad is drawn, and that a burst of
//! states draws the newest alone.

use std::cell::RefCell;
use std::collections::HashMap;
use std::ops::ControlFlow;
use std::rc::Rc;
use std::sync::Arc;

use ctrlassist::{
    Mirror, MirrorButton, MirrorContact, MirrorMotion, MirrorTouch, Pad, Phase, Profile, Setup,
    SetupSink, SetupSource,
};
use ctrlassist_gui::live::{Newest, draw, state_of, wire_with};
use ctrlassist_gui::pads::{rows, show};
use ctrlassist_gui::{AppWindow, Live, Pads, Pane, keys, nav};
use i_slint_backend_testing::{ElementHandle, ElementQuery};
use slint::platform::Key;
use slint::{ComponentHandle, Model as _};

use crate::support::{find_all_by_accessible_id, press, settle};

const PRIMARY: &str = "address:0a:1b:2c:3d:4e:14";
const ASSIST: &str = "address:1a:2b:3c:4d:5e:da";
const FREE: &str = "model:1209:0001";
const VIRTUAL: &str = "virtual:couch/game";

fn pad(id: &str, name: &str, setup: Option<&str>) -> Pad {
    Pad {
        id: id.to_string(),
        name: name.to_string(),
        vendor: 0x054c,
        product: 0x0ce6,
        connected: true,
        hidden: setup.is_some(),
        setup: setup.map(str::to_string),
        rumble: Some(true),
        bus: Some(3),
    }
}

fn pads(running: bool) -> Vec<Pad> {
    let couch = running.then_some("couch");
    vec![
        pad(PRIMARY, "A primary", couch),
        pad(ASSIST, "B assist", couch),
        pad(FREE, "C free", None),
    ]
}

fn couch() -> Setup {
    let source = |name: &str, pad: &str| SetupSource {
        name: name.to_string(),
        pad: Some(pad.to_string()),
        present: true,
    };
    Setup {
        name: "couch".to_string(),
        start: 1,
        phase: Phase::Running,
        reason: None,
        sources: vec![source("primary", PRIMARY), source("assist", ASSIST)],
        sinks: vec![SetupSink {
            name: "game".to_string(),
            identity: "generic".to_string(),
            node: Some("/dev/input/event27".to_string()),
        }],
        nodes: Vec::new(),
        stale: false,
    }
}

fn kept() -> Vec<Profile> {
    vec![Profile {
        name: "couch".to_string(),
        toml: format!("mode = \"priority\"\nprimary = \"{PRIMARY}\"\nassist = \"{ASSIST}\"\n"),
        unset: Vec::new(),
        problem: None,
    }]
}

/// What the window asked to have followed and to have followed no
/// longer, in order.
type Asked = Rc<RefCell<Vec<String>>>;

/// The window on the Pads page with `couch` running, and a record of
/// what it has followed: a pad as it is asked for, and the same pad
/// again, marked, as it is let go.
fn app() -> (AppWindow, Asked) {
    i_slint_backend_testing::init_no_event_loop();
    let app = AppWindow::new().expect("the window builds on the testing backend");
    let _ = nav::wire(&app);
    keys::bind_key_router(&app);
    app.set_daemon_available(true);
    let asked = Asked::default();
    struct Following(String, Asked);
    impl Drop for Following {
        fn drop(&mut self) {
            self.1.borrow_mut().push(format!("stop {}", self.0));
        }
    }
    let record = asked.clone();
    wire_with(&app, move |pad| {
        record.borrow_mut().push(pad.to_string());
        Following(pad.to_string(), record.clone())
    });
    show(&app, rows(&pads(true), &[couch()], &kept(), &[]));
    settle();
    (app, asked)
}

fn select(app: &AppWindow, id: &str) {
    let pads = app.global::<Pads>();
    let at = pads
        .get_rows()
        .iter()
        .position(|row| row.id == id)
        .expect("the pad is listed");
    pads.set_selected_index(i32::try_from(at).expect("a short list"));
    settle();
}

fn shown(app: &AppWindow, id: &str) -> bool {
    find_all_by_accessible_id(app, id)
        .iter()
        .any(|element| element.computed_opacity() > 0.0)
}

fn everything() -> Mirror {
    Mirror {
        left: [0.5, -0.25],
        right: [0.0, 1.0],
        triggers: [0.0, 0.75],
        buttons: vec![MirrorButton::South, MirrorButton::DpadLeft],
        touched: Vec::new(),
        motion: Some(MirrorMotion {
            gyro: [90.0, 0.0, -45.0],
            accel: [0.0, 1.0, 0.0],
        }),
        touchpad: Some([
            MirrorContact {
                down: true,
                x: 0.25,
                y: 0.5,
            },
            MirrorContact::default(),
        ]),
        second_touchpad: None,
    }
}

fn plain() -> Mirror {
    Mirror {
        motion: None,
        touchpad: None,
        ..everything()
    }
}

/// A Steam Controller's: a thumb on its left trackpad's upper right,
/// pressing it, and one resting on its right stick; an upper back button
/// held, and a hand on its left grip.
fn steam() -> Mirror {
    Mirror {
        buttons: vec![
            MirrorButton::South,
            MirrorButton::UpperLeftBack,
            MirrorButton::SecondTouchpad,
        ],
        touched: vec![MirrorTouch::RightStick, MirrorTouch::LeftGrip],
        second_touchpad: Some([
            MirrorContact {
                down: true,
                x: 0.75,
                y: 0.25,
            },
            MirrorContact::default(),
        ]),
        ..everything()
    }
}

#[test]
fn a_pad_is_followed_while_its_detail_is_open_and_no_longer() {
    let (app, asked) = app();
    assert!(asked.borrow().is_empty(), "nothing is selected yet");

    // A pad a running profile has: followed as its detail opens.
    select(&app, PRIMARY);
    assert_eq!(*asked.borrow(), [PRIMARY]);
    assert_eq!(app.global::<Live>().get_pad(), PRIMARY);

    // Another's detail: the first is let go before the second is asked
    // for, a virtual pad as a real one.
    select(&app, VIRTUAL);
    assert_eq!(
        asked.borrow()[1..],
        [format!("stop {PRIMARY}"), VIRTUAL.to_string()]
    );

    // A pad no profile is running with is read by nobody: nothing is
    // followed for it.
    select(&app, FREE);
    assert_eq!(asked.borrow()[3..], [format!("stop {VIRTUAL}")]);
    assert_eq!(app.global::<Live>().get_pad(), "");

    // Another page: the detail is closed.
    select(&app, ASSIST);
    app.set_active_pane(Pane::Profiles);
    settle();
    assert_eq!(
        asked.borrow()[4..],
        [ASSIST.to_string(), format!("stop {ASSIST}")]
    );
    // Back on the page, the pad still selected is followed again.
    app.set_active_pane(Pane::Pads);
    settle();
    assert_eq!(asked.borrow()[6..], [ASSIST]);

    // Its profile stops: the pad is free, and followed no longer.
    show(&app, rows(&pads(false), &[], &kept(), &[]));
    settle();
    assert_eq!(asked.borrow()[7..], [format!("stop {ASSIST}")]);
}

#[test]
fn a_pad_s_detail_says_how_to_have_it_shown_until_it_is() {
    let (app, _asked) = app();
    select(&app, FREE);
    assert!(shown(&app, "pads-live-hint"));
    assert!(!shown(&app, "pads-live-pad") && !shown(&app, "pads-live-waiting"));

    // Followed, with nothing from the daemon yet.
    select(&app, PRIMARY);
    assert!(shown(&app, "pads-live-waiting"));
    assert!(!shown(&app, "pads-live-hint") && !shown(&app, "pads-live-pad"));

    draw(&app, PRIMARY, &plain());
    settle();
    assert!(shown(&app, "pads-live-pad"));
    assert!(!shown(&app, "pads-live-waiting"));

    // Another pad's detail starts from nothing again: the state drawn
    // was the first pad's.
    select(&app, ASSIST);
    assert!(shown(&app, "pads-live-waiting") && !shown(&app, "pads-live-pad"));
}

#[test]
fn only_what_a_pad_has_is_drawn() {
    let (app, _asked) = app();
    select(&app, PRIMARY);
    draw(&app, PRIMARY, &plain());
    settle();
    assert!(shown(&app, "pads-live-pad"));
    assert!(!shown(&app, "pads-live-motion") && !shown(&app, "pads-live-touchpad"));

    draw(&app, PRIMARY, &everything());
    settle();
    assert!(shown(&app, "pads-live-motion") && shown(&app, "pads-live-touchpad"));
    let state = app.global::<Live>().get_state();
    assert_eq!(state, state_of(&everything()));
    assert!(state.south && state.dpad_left && !state.east);
    assert_eq!((state.left_x, state.left_y), (0.5, -0.25));
    assert_eq!(state.right_trigger, 0.75);
    assert_eq!((state.gyro_x, state.accel_y), (90.0, 1.0));
    assert!(state.touch_1 && !state.touch_2);
}

#[test]
fn a_burst_of_states_draws_the_newest_alone() {
    let (app, _asked) = app();
    select(&app, PRIMARY);
    let newest = Arc::new(Newest::default());
    // A hundred states come before the window's thread has drawn one:
    // it is asked to draw once.
    let asks = (0..100)
        .filter(|turn| {
            newest.offer(Mirror {
                triggers: [0.0, *turn as f32 / 100.0],
                ..plain()
            })
        })
        .count();
    assert_eq!(asks, 1);
    let state = newest.take().expect("the newest is kept");
    draw(&app, PRIMARY, &state);
    assert_eq!(app.global::<Live>().get_state().right_trigger, 0.99);
    assert_eq!(newest.take(), None, "nothing older waits to be drawn");
    // Drawn, the next state asks again.
    assert!(newest.offer(plain()));
}

#[test]
fn a_state_on_its_way_as_the_detail_closed_is_not_drawn() {
    let (app, _asked) = app();
    select(&app, PRIMARY);
    select(&app, ASSIST);
    draw(&app, PRIMARY, &everything());
    settle();
    assert!(!app.global::<Live>().get_has_state());
    assert!(!shown(&app, "pads-live-pad"));
}

#[test]
fn the_live_group_is_passed_by_keys_through_its_help_alone() {
    let (app, _asked) = app();
    select(&app, PRIMARY);
    draw(&app, PRIMARY, &everything());
    settle();
    // From the sidebar to the list, onto the pad, into its detail and
    // down it: Identify, the row under it, the LIVE group's "i", and on
    // to the next group's. Nothing drawn in the group is a stop.
    app.invoke_focus_active_sidebar_item();
    press(&app, Key::RightArrow);
    press(&app, Key::RightArrow);
    let nav = app.global::<ctrlassist_gui::Nav>();
    assert_eq!(nav.get_column(), 2);
    let mut stops = vec![nav.get_focus_id().to_string()];
    for _ in 0..8 {
        press(&app, Key::DownArrow);
        let at = nav.get_focus_id().to_string();
        if stops.last() != Some(&at) {
            stops.push(at);
        }
    }
    let live = stops.iter().position(|id| *id == "pads-help-live");
    let profiles = stops.iter().position(|id| *id == "pads-help-profiles");
    assert!(
        matches!((live, profiles), (Some(live), Some(profiles)) if live + 1 == profiles),
        "{stops:?}"
    );
    assert!(
        stops.iter().all(|id| !id.starts_with("pads-live")),
        "{stops:?}"
    );
}

/// The left and right edges of every element shown that has an id, the
/// first of each id (Slint passes an id down to an element's children),
/// in one walk of the window's tree.
fn all_edges(app: &AppWindow) -> HashMap<String, (f32, f32)> {
    let root = ElementQuery::from_root(app)
        .find_first()
        .expect("the window has a root");
    let mut edges = HashMap::new();
    root.visit_descendants(|element: ElementHandle| {
        if let Some(id) = element.accessible_id().filter(|id| !id.is_empty())
            && element.computed_opacity() > 0.0
        {
            let left = element.absolute_position().x;
            edges
                .entry(id.to_string())
                .or_insert((left, left + element.size().width));
        }
        ControlFlow::<()>::Continue(())
    });
    edges
}

/// What a Steam Controller's drawing has that no other pad's has.
const STEAM_PARTS: [&str; 8] = [
    "pads-live-left-trackpad",
    "pads-live-right-trackpad",
    "pads-live-upper-left-back",
    "pads-live-lower-left-back",
    "pads-live-upper-right-back",
    "pads-live-lower-right-back",
    "pads-live-left-grip",
    "pads-live-right-grip",
];

#[test]
fn a_steam_controller_is_drawn_as_one() {
    let (app, _asked) = app();
    select(&app, PRIMARY);
    draw(&app, PRIMARY, &steam());
    settle();
    for id in STEAM_PARTS
        .iter()
        .chain(&["pads-live-pad", "pads-live-motion"])
    {
        assert!(shown(&app, id), "{id}");
    }
    assert!(!shown(&app, "pads-live-touchpad"));
    let state = app.global::<Live>().get_state();
    assert_eq!(state, state_of(&steam()));
    assert!(state.steam && state.second_touch && state.second_touchpad_click);
    assert_eq!((state.second_touch_x, state.second_touch_y), (0.75, 0.25));
    assert!(state.upper_left_back && !state.lower_left_back);
    assert!(!state.upper_right_back && !state.lower_right_back);
    assert!(state.right_stick_touch && state.left_grip_touch);
    assert!(!state.left_stick_touch && !state.right_grip_touch);

    // Any other pad's state is drawn as every other pad is.
    draw(&app, PRIMARY, &everything());
    settle();
    assert!(shown(&app, "pads-live-touchpad"));
    assert!(STEAM_PARTS.iter().all(|id| !shown(&app, id)));
    assert!(!app.global::<Live>().get_state().steam);
}

#[test]
fn the_drawn_pad_and_its_sensor_rows_stay_inside_their_card() {
    let (app, _asked) = app();
    select(&app, PRIMARY);
    // Every pad's drawing, then a Steam Controller's.
    let every = vec!["pads-live-pad", "pads-live-touchpad"];
    let mut steam_drawn = vec!["pads-live-pad"];
    steam_drawn.extend(STEAM_PARTS);
    for (mirror, drawn) in [(everything(), every), (steam(), steam_drawn)] {
        draw(&app, PRIMARY, &mirror);
        // The window at its opening width, wider, and at the least a
        // couch has it, where the detail takes the list's place.
        for (couch, width) in [
            (false, 720.0),
            (false, 1000.0),
            (true, 480.0),
            (true, 720.0),
        ] {
            app.global::<ctrlassist_gui::Couch>().set_active(couch);
            app.window()
                .set_size(slint::LogicalSize::new(width, 1600.0));
            // With focus in the detail, which one column shows.
            app.global::<ctrlassist_gui::Nav>().invoke_request_column(2);
            settle();
            let edges = all_edges(&app);
            let at = |id: &str| -> (f32, f32) {
                *edges
                    .get(id)
                    .unwrap_or_else(|| unreachable!("{width}, couch {couch}: no `{id}` is showing"))
            };
            // The sensors' group is as wide as the card has room: it ends
            // where the row above the card ends, at its "i", inside the
            // window.
            let (left, right) = at("pads-live-motion");
            let row_end = at("pads-help-visibility").1;
            assert!(
                left < right && (right - row_end).abs() < 0.5 && right <= width,
                "{width}, couch {couch}: the group spans {left} to {right}, the row above ends at {row_end}"
            );
            let bars = ["gyro", "accel"].iter().flat_map(|sensor| {
                ["x", "y", "z"].map(|axis| format!("pads-live-{sensor}-{axis}"))
            });
            for id in drawn.iter().map(|id| (*id).to_string()).chain(bars) {
                let (from, to) = at(&id);
                assert!(
                    from >= left - 0.5 && to <= right + 0.5 && from < to,
                    "{width}, couch {couch}: {id} spans {from} to {to}, its card {left} to {right}"
                );
            }
            // The two rows' bars stand under each other.
            for axis in ["x", "y", "z"] {
                let gyro = at(&format!("pads-live-gyro-{axis}"));
                let accel = at(&format!("pads-live-accel-{axis}"));
                assert!(
                    (gyro.0 - accel.0).abs() < 0.5 && (gyro.1 - accel.1).abs() < 0.5,
                    "{width}, couch {couch}: {axis} at {gyro:?} and {accel:?}"
                );
            }
        }
    }
}
