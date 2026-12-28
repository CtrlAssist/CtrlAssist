//! The LIVE group of a pad's detail: which pad the window asks to
//! follow and when it stops, what of a pad is drawn, and that a burst of
//! states draws the newest alone.

use std::cell::RefCell;
use std::collections::{BTreeSet, HashMap};
use std::ops::ControlFlow;
use std::rc::Rc;
use std::sync::Arc;

use ctrlassist::{
    Identity, Pad, PadSnapshot, Phase, Profile, Setup, SetupSink, SetupSource, SnapshotButton,
    SnapshotContact, SnapshotMotion, SnapshotTouch,
};
use ctrlassist_gui::live::{Newest, draw, state_of, wire_with};
use ctrlassist_gui::pads::{rows, show};
use ctrlassist_gui::{AppWindow, Couch, Live, Nav, PadDrawing, Pads, Pane, keys, nav};
use i_slint_backend_testing::{ElementHandle, ElementQuery};
use slint::platform::Key;
use slint::{ComponentHandle, Model as _};

use crate::support::{find_all_by_accessible_id, press, settle};

const PRIMARY: &str = "address:0a:1b:2c:3d:4e:14";
const ASSIST: &str = "address:1a:2b:3c:4d:5e:da";
const FREE: &str = "model:1209:0001";
const VIRTUAL: &str = "virtual:couch/game";
const DUALSHOCK: &str = "address:2a:3b:4c:5d:6e:09";
const XBOX: &str = "address:3a:4b:5c:6d:7e:0b";
const UNKNOWN: &str = "address:4a:5b:6c:7d:8e:ee";
const STEAM: &str = "serial:28de:1302:FX12345678";
const VIRTUAL_DUALSENSE: &str = "virtual:couch/twin";
const VIRTUAL_STEAM: &str = "virtual:couch/deck";
const EDGE: &str = "address:5a:6b:7c:8d:9e:df";
const ADAPTER: &str = "address:6a:7b:8c:9d:ae:a0";

/// A DualSense.
fn pad(id: &str, name: &str, setup: Option<&str>) -> Pad {
    model(id, name, (0x054c, 0x0ce6), setup)
}

fn model(id: &str, name: &str, (vendor, product): (u16, u16), setup: Option<&str>) -> Pad {
    Pad {
        battery: None,
        id: id.to_string(),
        name: name.to_string(),
        vendor,
        product,
        connected: true,
        hidden: setup.is_some(),
        closed: false,
        setup: setup.map(str::to_string),
        rumble: Some(true),
        identify: true,
        bus: Some(3),
        connection: None,
    }
}

fn pads(running: bool) -> Vec<Pad> {
    let couch = running.then_some("couch");
    vec![
        pad(PRIMARY, "A primary", couch),
        pad(ASSIST, "B assist", couch),
        pad(FREE, "C free", None),
        model(DUALSHOCK, "D DualShock 4", (0x054c, 0x09cc), couch),
        model(XBOX, "E Xbox", (0x045e, 0x0b13), couch),
        model(UNKNOWN, "F unknown", (0x1209, 0x5eee), couch),
        model(STEAM, "G Steam Controller", (0x28de, 0x1302), couch),
    ]
}

/// The identities a game may see a virtual pad as, with their numbers.
fn identities() -> Vec<Identity> {
    let identity = |id: &str, vendor: u16, product: u16| Identity {
        id: id.to_string(),
        name: id.to_string(),
        vendor,
        product,
        available: true,
    };
    vec![
        identity("generic", 0x1209, 0x5eed),
        identity("xbox", 0x045e, 0x0b12),
        identity("dualsense", 0x054c, 0x0ce6),
        identity("steam-controller", 0x28de, 0x1302),
    ]
}

fn couch() -> Setup {
    let source = |name: &str, pad: &str| SetupSource {
        name: name.to_string(),
        pad: Some(pad.to_string()),
        present: true,
        no_card: false,
    };
    let sink = |name: &str, identity: &str, node: u8| SetupSink {
        battery: None,
        name: name.to_string(),
        identity: identity.to_string(),
        bluetooth: false,
        node: Some(format!("/dev/input/event{node}")),
        speakers: Vec::new(),
        microphones: Vec::new(),
        haptics: Vec::new(),
    };
    Setup {
        name: "couch".to_string(),
        start: 1,
        phase: Phase::Running,
        reason: None,
        sources: vec![
            source("primary", PRIMARY),
            source("assist", ASSIST),
            source("third", DUALSHOCK),
            source("fourth", XBOX),
            source("fifth", UNKNOWN),
            source("sixth", STEAM),
        ],
        sinks: vec![
            sink("game", "generic", 27),
            sink("twin", "dualsense", 28),
            sink("deck", "steam-controller", 29),
        ],
        nodes: Vec::new(),
        stale: false,
        behind: None,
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
    show(&app, rows(&pads(true), &[couch()], &kept(), &identities()));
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

fn everything() -> PadSnapshot {
    PadSnapshot {
        left: [0.5, -0.25],
        right: [0.0, 1.0],
        triggers: [0.0, 0.75],
        buttons: vec![SnapshotButton::South, SnapshotButton::DpadLeft],
        touched: Vec::new(),
        motion: Some(SnapshotMotion {
            gyro: [90.0, 0.0, -45.0],
            accel: [0.0, 1.0, 0.0],
        }),
        touchpad: Some([
            SnapshotContact {
                down: true,
                x: 0.25,
                y: 0.5,
            },
            SnapshotContact::default(),
        ]),
        second_touchpad: None,
    }
}

fn plain() -> PadSnapshot {
    PadSnapshot {
        motion: None,
        touchpad: None,
        ..everything()
    }
}

/// A Steam Controller's: a thumb on its left trackpad's upper right,
/// pressing it, and one resting on its right stick; an upper back button
/// held, and a hand on its left grip.
fn steam() -> PadSnapshot {
    PadSnapshot {
        buttons: vec![
            SnapshotButton::South,
            SnapshotButton::UpperLeftBack,
            SnapshotButton::SecondTouchpad,
        ],
        touched: vec![SnapshotTouch::RightStick, SnapshotTouch::LeftGrip],
        second_touchpad: Some([
            SnapshotContact {
                down: true,
                x: 0.75,
                y: 0.25,
            },
            SnapshotContact::default(),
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
    // The drawing has its room already, so that what is under it stays
    // where it is as the pad's first state comes.
    let below = |app: &AppWindow| {
        let group = find_all_by_accessible_id(app, "pads-help-profiles");
        group.first().map(|help| help.absolute_position().y)
    };
    let waiting = below(&app).expect("the profiles group is under the drawing");

    draw(&app, PRIMARY, &plain());
    settle();
    assert!(shown(&app, "pads-live-pad"));
    assert!(!shown(&app, "pads-live-waiting"));
    assert_eq!(
        below(&app),
        Some(waiting),
        "nothing moved as the state came"
    );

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
            newest.offer(PadSnapshot {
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
    let nav = app.global::<Nav>();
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
    select(&app, STEAM);
    draw(&app, STEAM, &steam());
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
    assert!(state.second_touch && state.second_touchpad_click);
    assert_eq!((state.second_touch_x, state.second_touch_y), (0.75, 0.25));
    assert!(state.upper_left_back && !state.lower_left_back);
    assert!(!state.upper_right_back && !state.lower_right_back);
    assert!(state.right_stick_touch && state.left_grip_touch);
    assert!(!state.left_stick_touch && !state.right_grip_touch);

    // Any other pad is drawn as itself, whatever its state carries.
    select(&app, XBOX);
    draw(&app, XBOX, &steam());
    settle();
    assert!(shown(&app, "pads-live-pad"));
    assert!(STEAM_PARTS.iter().all(|id| !shown(&app, id)));
}

#[test]
fn the_drawn_pad_and_its_sensor_rows_stay_inside_their_card() {
    let (app, _asked) = app();
    // A PlayStation pad's drawing, any other pad's, which has no
    // touchpad, then a Steam Controller's.
    let mut steam_drawn = vec!["pads-live-pad"];
    steam_drawn.extend(STEAM_PARTS);
    for (pad, snapshot, drawn) in [
        (
            PRIMARY,
            everything(),
            vec!["pads-live-pad", "pads-live-touchpad"],
        ),
        (XBOX, everything(), vec!["pads-live-pad"]),
        (STEAM, steam(), steam_drawn),
    ] {
        select(&app, pad);
        draw(&app, pad, &snapshot);
        // The window at its opening width, wider, and at the least a
        // couch has it, where the detail takes the list's place.
        for (couch, width) in [
            (false, 720.0),
            (false, 1000.0),
            (true, 480.0),
            (true, 720.0),
        ] {
            app.global::<Couch>().set_active(couch);
            app.window()
                .set_size(slint::LogicalSize::new(width, 1600.0));
            // With focus in the detail, which one column shows.
            app.global::<Nav>().invoke_request_column(2);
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

#[test]
fn a_pad_is_drawn_by_its_model_and_a_virtual_pad_by_what_it_presents() {
    let mut all = pads(true);
    all.extend([
        model(EDGE, "H DualSense Edge", (0x054c, 0x0df2), None),
        model(ADAPTER, "I DualShock 4 adapter", (0x054c, 0x0ba0), None),
    ]);
    let rows = rows(&all, &[couch()], &kept(), &identities());
    let drawing = |id: &str| {
        rows.iter()
            .find(|row| row.id == id)
            .unwrap_or_else(|| unreachable!("`{id}` is listed"))
            .drawing
    };
    for (id, expected) in [
        (PRIMARY, PadDrawing::Playstation),
        (DUALSHOCK, PadDrawing::Playstation),
        (EDGE, PadDrawing::Playstation),
        (ADAPTER, PadDrawing::Playstation),
        (XBOX, PadDrawing::Gamepad),
        (UNKNOWN, PadDrawing::Gamepad),
        (STEAM, PadDrawing::SteamController),
        (VIRTUAL_DUALSENSE, PadDrawing::Playstation),
        (VIRTUAL_STEAM, PadDrawing::SteamController),
        (VIRTUAL, PadDrawing::Gamepad),
    ] {
        assert_eq!(drawing(id), expected, "{id}");
    }
}

/// A rectangle in the window: its left, top, width and height.
#[derive(Clone, Copy, Debug)]
struct Place {
    x: f32,
    y: f32,
    width: f32,
    height: f32,
}

impl Place {
    fn of(element: &ElementHandle) -> Self {
        let (at, size) = (element.absolute_position(), element.size());
        Self {
            x: at.x,
            y: at.y,
            width: size.width,
            height: size.height,
        }
    }

    fn right(self) -> f32 {
        self.x + self.width
    }

    fn bottom(self) -> f32 {
        self.y + self.height
    }

    fn middle(self) -> (f32, f32) {
        (self.x + self.width / 2.0, self.y + self.height / 2.0)
    }

    fn holds(self, other: Self) -> bool {
        other.x >= self.x - 0.5
            && other.y >= self.y - 0.5
            && other.right() <= self.right() + 0.5
            && other.bottom() <= self.bottom() + 0.5
    }

    fn overlaps(self, other: Self) -> bool {
        let across = self.right().min(other.right()) - self.x.max(other.x);
        let down = self.bottom().min(other.bottom()) - self.y.max(other.y);
        across > 0.5 && down > 0.5
    }
}

/// The drawing shown: its component's name, where it is, and each of
/// its parts by name with where it is and whether it is lit, from one
/// walk of the drawing.
struct Drawn {
    kind: String,
    place: Place,
    parts: HashMap<String, Place>,
    lit: BTreeSet<String>,
}

fn drawn(app: &AppWindow) -> Drawn {
    let drawing = find_all_by_accessible_id(app, "pads-live-pad")
        .into_iter()
        .find(|element| element.computed_opacity() > 0.0)
        .expect("a drawing is shown");
    let kind = drawing
        .type_name()
        .expect("the drawing has a type")
        .to_string();
    let own = format!("{kind}::");
    let mut parts = HashMap::new();
    let mut handles = Vec::new();
    drawing.visit_descendants(|element: ElementHandle| {
        if let Some(name) = element
            .id()
            .and_then(|id| id.strip_prefix(own.as_str()).map(str::to_string))
            && !parts.contains_key(&name)
        {
            parts.insert(name.clone(), Place::of(&element));
            handles.push((name, element));
        }
        ControlFlow::<()>::Continue(())
    });
    // What lights a part: a button's fill, a stick's ring, a touchpad's
    // border, each there only while it is lit.
    let lit = handles
        .into_iter()
        .filter(|(_, part)| {
            ["Lamp::lit", "Stick::pressed", "Pad::clicked"]
                .iter()
                .any(|light| {
                    part.query_descendants()
                        .match_id(*light)
                        .find_first()
                        .is_some()
                })
        })
        .map(|(name, _)| name)
        .collect();
    Drawn {
        kind,
        place: Place::of(&drawing),
        parts,
        lit,
    }
}

/// The window, in couch mode or not, at `width`, with a pad's detail
/// shown, which one column shows in place of the list.
fn at_width(app: &AppWindow, couch: bool, width: f32) {
    app.global::<Couch>().set_active(couch);
    app.window()
        .set_size(slint::LogicalSize::new(width, 1600.0));
    app.global::<Nav>().invoke_request_column(2);
    settle();
}

/// The window sizes the Pads pane is drawn at: a desktop's opening width
/// and a wider one, a desktop tiled narrower than it declares and the
/// least a couch has it, both one column, and a couch at the opening
/// width.
const WIDTHS: [(bool, f32); 5] = [
    (false, 720.0),
    (false, 1000.0),
    (false, 587.0),
    (true, 480.0),
    (true, 720.0),
];

/// Every part a drawing has, by name.
const BUTTONS: [&str; 18] = [
    "left-trigger",
    "right-trigger",
    "left-bumper",
    "right-bumper",
    "left-stick",
    "right-stick",
    "dpad-up",
    "dpad-down",
    "dpad-left",
    "dpad-right",
    "north",
    "south",
    "east",
    "west",
    "select",
    "start",
    "mode",
    "touchpad",
];

/// That a drawing's parts are all there, none over another, all inside
/// the drawing, and the drawing inside the window.
fn assert_laid_out(drawn: &Drawn, names: &[&str], at: &str, width: f32) {
    let place = |name: &str| {
        *drawn
            .parts
            .get(name)
            .unwrap_or_else(|| unreachable!("{at}: no {name} in the {}", drawn.kind))
    };
    assert!(
        drawn.place.x >= -0.5 && drawn.place.right() <= width + 0.5,
        "{at}: the drawing spans {:?}",
        drawn.place
    );
    for (n, a) in names.iter().enumerate() {
        assert!(
            drawn.place.holds(place(a)),
            "{at}: {a} at {:?} is outside the drawing at {:?}",
            place(a),
            drawn.place
        );
        for b in &names[n + 1..] {
            assert!(
                !place(a).overlaps(place(b)),
                "{at}: {a} at {:?} is over {b} at {:?}",
                place(a),
                place(b)
            );
        }
    }
}

#[test]
fn a_playstation_pad_is_laid_out_as_one() {
    let (app, _asked) = app();
    for pad in [PRIMARY, DUALSHOCK, VIRTUAL_DUALSENSE] {
        select(&app, pad);
        draw(&app, pad, &everything());
        for (couch, width) in WIDTHS {
            at_width(&app, couch, width);
            let at = format!("{pad} at {width}, couch {couch}");
            let drawn = drawn(&app);
            assert_eq!(drawn.kind, "PlayStationDrawing", "{at}");
            assert_laid_out(&drawn, &BUTTONS, &at, width);
            let part = |name: &str| drawn.parts[name];
            let (left, right) = (part("left-stick"), part("right-stick"));
            let touchpad = part("touchpad");
            // The directional pad high at the left, over the left stick,
            // and the face buttons high at the right, over the right.
            assert!(part("dpad-down").bottom() <= left.y, "{at}");
            assert!(part("dpad-right").right() <= left.right(), "{at}");
            assert!(part("south").bottom() <= right.y, "{at}");
            assert!(part("west").x >= right.x, "{at}");
            // The sticks low and inboard, alike either side of the middle.
            let middle = drawn.place.middle().0;
            assert!(
                (left.middle().0 + right.middle().0 - 2.0 * middle).abs() < 0.5
                    && (left.y - right.y).abs() < 0.5,
                "{at}: the sticks at {left:?} and {right:?}"
            );
            assert!(
                left.x > part("dpad-left").x && right.right() < part("east").right(),
                "{at}"
            );
            // The touchpad in the middle at the top, Create and Options
            // at its upper corners, and the PS button under it, between
            // the sticks.
            assert!((touchpad.middle().0 - middle).abs() < 0.5, "{at}");
            assert!(
                touchpad.y <= part("dpad-up").y && touchpad.bottom() <= left.y,
                "{at}"
            );
            let (create, options) = (part("select"), part("start"));
            assert!(
                create.right() <= touchpad.x && options.x >= touchpad.right(),
                "{at}"
            );
            assert!(
                (create.y - touchpad.y).abs() < 0.5 && (options.y - touchpad.y).abs() < 0.5,
                "{at}"
            );
            let ps = part("mode");
            assert!(ps.y >= touchpad.bottom(), "{at}");
            assert!(ps.x >= left.right() && ps.right() <= right.x, "{at}");
            assert!((ps.middle().0 - middle).abs() < 0.5, "{at}");
            // A DualSense's mute button reaches no reader: none is drawn.
            assert!(
                drawn.parts.keys().all(|name| !name.contains("mute")),
                "{at}"
            );
        }
    }
}

#[test]
fn any_other_pad_is_laid_out_as_an_xbox_pad() {
    let (app, _asked) = app();
    let names: Vec<&str> = BUTTONS
        .iter()
        .copied()
        .filter(|name| *name != "touchpad")
        .collect();
    for pad in [XBOX, UNKNOWN, VIRTUAL] {
        select(&app, pad);
        draw(&app, pad, &everything());
        for (couch, width) in WIDTHS {
            at_width(&app, couch, width);
            let at = format!("{pad} at {width}, couch {couch}");
            let drawn = drawn(&app);
            assert_eq!(drawn.kind, "GamepadDrawing", "{at}");
            assert_laid_out(&drawn, &names, &at, width);
            // No touchpad, though the state carries one.
            assert!(!drawn.parts.contains_key("touchpad"), "{at}");
            let part = |name: &str| drawn.parts[name];
            let (left, right) = (part("left-stick"), part("right-stick"));
            let (dpad_left, dpad_right) = (part("dpad-left"), part("dpad-right"));
            // The left stick high at the left, over the directional pad
            // and outboard of it, and the face buttons high at the
            // right, over the right stick and outboard of it.
            assert!(left.bottom() <= part("dpad-up").y, "{at}");
            assert!(left.right() <= dpad_left.x, "{at}");
            assert!(part("south").bottom() <= right.y, "{at}");
            assert!(right.right() <= part("west").x, "{at}");
            // The directional pad and the right stick low, alike either
            // side of the middle.
            let middle = drawn.place.middle().0;
            let dpad = (
                f32::midpoint(dpad_left.x, dpad_right.right()),
                f32::midpoint(part("dpad-up").y, part("dpad-down").bottom()),
            );
            assert!(
                (dpad.0 + right.middle().0 - 2.0 * middle).abs() < 0.5
                    && (dpad.1 - right.middle().1).abs() < 0.5,
                "{at}: the directional pad about {dpad:?}, the right stick at {right:?}"
            );
            // The Xbox button high in the middle, and View and Menu
            // under it at either side, over the directional pad and the
            // right stick.
            let (xbox, view, menu) = (part("mode"), part("select"), part("start"));
            assert!((xbox.middle().0 - middle).abs() < 0.5, "{at}");
            assert!(view.y >= xbox.bottom() && menu.y >= xbox.bottom(), "{at}");
            assert!(view.right() <= xbox.x && menu.x >= xbox.right(), "{at}");
            assert!(
                (view.middle().0 + menu.middle().0 - 2.0 * middle).abs() < 0.5
                    && (view.y - menu.y).abs() < 0.5,
                "{at}"
            );
            assert!(
                view.bottom() <= part("dpad-up").y && menu.bottom() <= right.y,
                "{at}"
            );
        }
    }
}

#[test]
fn a_steam_controller_is_laid_out_inside_its_drawing() {
    let (app, _asked) = app();
    let mut names: Vec<&str> = BUTTONS
        .iter()
        .copied()
        .filter(|name| *name != "touchpad")
        .collect();
    names.extend([
        "left-trackpad",
        "right-trackpad",
        "upper-left-back",
        "lower-left-back",
        "upper-right-back",
        "lower-right-back",
        "left-grip",
        "right-grip",
    ]);
    for pad in [STEAM, VIRTUAL_STEAM] {
        select(&app, pad);
        draw(&app, pad, &steam());
        for (couch, width) in WIDTHS {
            at_width(&app, couch, width);
            let at = format!("{pad} at {width}, couch {couch}");
            let drawn = drawn(&app);
            assert_eq!(drawn.kind, "SteamDrawing", "{at}");
            assert_laid_out(&drawn, &names, &at, width);
        }
    }
}

#[test]
fn the_drawing_follows_the_pad_and_not_what_its_state_carries() {
    let (app, _asked) = app();
    // A Steam Controller whose left trackpad isn't read is still one.
    select(&app, STEAM);
    draw(&app, STEAM, &plain());
    settle();
    assert_eq!(drawn(&app).kind, "SteamDrawing");
    // A pad with a second touchpad in its state is drawn as what it is.
    for (pad, kind) in [(PRIMARY, "PlayStationDrawing"), (UNKNOWN, "GamepadDrawing")] {
        select(&app, pad);
        draw(&app, pad, &steam());
        settle();
        assert_eq!(drawn(&app).kind, kind, "{pad}");
    }
}

#[test]
fn each_button_of_a_playstation_pad_lights_its_own_part() {
    let (app, _asked) = app();
    select(&app, PRIMARY);
    let resting = PadSnapshot {
        buttons: Vec::new(),
        ..everything()
    };
    draw(&app, PRIMARY, &resting);
    settle();
    assert_eq!(drawn(&app).lit, BTreeSet::new(), "nothing held");
    for (button, part) in [
        (SnapshotButton::South, "south"),
        (SnapshotButton::East, "east"),
        (SnapshotButton::North, "north"),
        (SnapshotButton::West, "west"),
        (SnapshotButton::LeftBumper, "left-bumper"),
        (SnapshotButton::RightBumper, "right-bumper"),
        (SnapshotButton::Select, "select"),
        (SnapshotButton::Start, "start"),
        (SnapshotButton::Mode, "mode"),
        (SnapshotButton::LeftThumb, "left-stick"),
        (SnapshotButton::RightThumb, "right-stick"),
        (SnapshotButton::DpadUp, "dpad-up"),
        (SnapshotButton::DpadDown, "dpad-down"),
        (SnapshotButton::DpadLeft, "dpad-left"),
        (SnapshotButton::DpadRight, "dpad-right"),
        (SnapshotButton::Touchpad, "touchpad"),
    ] {
        draw(
            &app,
            PRIMARY,
            &PadSnapshot {
                buttons: vec![button],
                ..resting.clone()
            },
        );
        settle();
        let drawn = drawn(&app);
        assert_eq!(drawn.kind, "PlayStationDrawing");
        assert_eq!(drawn.lit, BTreeSet::from([part.to_string()]), "{button:?}");
    }
}
