//! One column in couch mode (docs/gui/remote-navigation.md): where a
//! pane's list and its detail don't fit side by side, the pane shows one
//! of the two. Where the switch falls, that nothing focusable is drawn
//! outside the window on either side of it, and the keys, a pointer and
//! a resize between the two.

use std::ops::ControlFlow;

use ctrlassist::{
    Identity, Mirror, MirrorButton, MirrorContact, MirrorMotion, NotificationSettings, Pad, Phase,
    Profile, Setup, SetupNode, SetupSink, SetupSource,
};
use ctrlassist_gui::state::{Presence, Snapshot};
use ctrlassist_gui::{
    AppWindow, Couch, Help, Live, Nav, Pads, Pane, Profiles, keys, live, nav, pads, profiles,
};
use i_slint_backend_testing::{ElementHandle, ElementQuery};
use slint::platform::Key;
use slint::{ComponentHandle, Model as _};

use crate::support::{find_by_accessible_id, press, press_with_alt, settle};

const DUALSENSE: &str = "address:0a:1b:2c:3d:4e:14";
const DUALSENSE_ROW: &str = "pads-row-address-0a-1b-2c-3d-4e-14";
const STEAM: &str = "serial:28de:1302:FX12345678";
const STEAM_ROW: &str = "pads-row-serial-28de-1302-FX12345678";
const XBOX: &str = "address:1a:2b:3c:4d:5e:da";

/// The least window couch mode allows, and tall enough that no detail
/// scrolls: what a scroll view clips isn't in the tree the walk reads.
const LEAST: f32 = 480.0;
const TALL: f32 = 1600.0;
/// The least window a desktop allows.
const DESK: f32 = 720.0;

fn pad(id: &str, name: &str, (vendor, product): (u16, u16), setup: Option<&str>) -> Pad {
    Pad {
        id: id.to_string(),
        name: name.to_string(),
        vendor,
        product,
        connected: true,
        hidden: setup.is_some(),
        setup: setup.map(str::to_string),
        rumble: Some(true),
        bus: Some(3),
    }
}

/// A DualSense and a Steam Controller in `couch`, running and changed
/// since it started, with a choice of who has control; a free Xbox pad;
/// `desk`, kept and not running.
fn snapshot() -> Snapshot {
    let source = |name: &str, pad: &str| SetupSource {
        name: name.to_string(),
        pad: Some(pad.to_string()),
        present: true,
    };
    let identity = |id: &str, name: &str, vendor: u16, product: u16| Identity {
        id: id.to_string(),
        name: name.to_string(),
        vendor,
        product,
        available: true,
    };
    let profile = |name: &str, toml: String| Profile {
        name: name.to_string(),
        toml,
        unset: Vec::new(),
        problem: None,
    };
    Snapshot {
        presence: Presence::Up,
        hydrated: true,
        version: Some(env!("CARGO_PKG_VERSION").to_string()),
        tray_presence: Presence::Up,
        notifications: Some(NotificationSettings::default()),
        pads: vec![
            pad(
                DUALSENSE,
                "DualSense Wireless Controller",
                (0x054c, 0x0ce6),
                Some("couch"),
            ),
            pad(STEAM, "Steam Controller", (0x28de, 0x1302), Some("couch")),
            pad(XBOX, "Xbox Wireless Controller", (0x045e, 0x0b13), None),
        ],
        setups: vec![Setup {
            name: "couch".to_string(),
            start: 1,
            phase: Phase::Running,
            reason: None,
            sources: vec![source("primary", DUALSENSE), source("assist", STEAM)],
            sinks: vec![SetupSink {
                name: "game".to_string(),
                identity: "dualsense".to_string(),
                node: Some("/dev/input/event27".to_string()),
            }],
            nodes: vec![SetupNode {
                name: "mux".to_string(),
                choices: vec!["primary".to_string(), "assist".to_string()],
                selected: 0,
            }],
            stale: true,
        }],
        profiles: vec![
            profile(
                "couch",
                format!(
                    "mode = \"toggle\"\nprimary = \"{DUALSENSE}\"\nassist = \"{STEAM}\"\nidentity = \"dualsense\"\n"
                ),
            ),
            profile(
                "desk",
                format!("mode = \"priority\"\nprimary = \"{XBOX}\"\nassist = \"{STEAM}\"\n"),
            ),
        ],
        identities: vec![
            identity("generic", "CtrlAssist Virtual Gamepad", 0x1209, 0x5eed),
            identity("dualsense", "DualSense Wireless Controller", 0x054c, 0x0ce6),
        ],
        fields: ctrlassist_protocol::form::fields(),
        ..Snapshot::default()
    }
}

/// What a pad held in someone's hands sends: a Steam Controller's with
/// its second trackpad, so its whole drawing shows.
fn held(steam: bool) -> Mirror {
    Mirror {
        left: [0.5, -0.25],
        right: [0.0, 1.0],
        triggers: [0.0, 0.75],
        buttons: vec![MirrorButton::South],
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
        second_touchpad: steam.then(|| [MirrorContact::default(), MirrorContact::default()]),
    }
}

/// The window in couch mode at its least width, on the Pads page, with
/// the links between the two panes wired.
fn app() -> AppWindow {
    i_slint_backend_testing::init_no_event_loop();
    profiles::forget_held();
    let app = AppWindow::new().expect("the window builds on the testing backend");
    let handles = nav::wire(&app);
    keys::bind_key_router(&app);
    profiles::bind_local(&app, &handles);
    pads::bind_links(&app, &handles);
    snapshot().show(&app);
    app.global::<Couch>().set_active(true);
    resize(&app, LEAST);
    app.show().expect("the testing backend shows a window");
    settle();
    app
}

fn resize(app: &AppWindow, width: f32) {
    app.window().set_size(slint::LogicalSize::new(width, TALL));
    settle();
}

/// Selects a pad and draws what it holds, as the daemon's state of it
/// would.
fn select_pad(app: &AppWindow, id: &str, steam: bool) {
    let pads = app.global::<Pads>();
    let at = pads
        .get_rows()
        .iter()
        .position(|row| row.id == id)
        .expect("the pad is listed");
    pads.set_selected_index(i32::try_from(at).expect("a short list"));
    app.global::<Live>().set_pad(id.into());
    live::draw(app, id, &held(steam));
    settle();
}

fn shown(app: &AppWindow, id: &str) -> bool {
    find_by_accessible_id(app, id).is_some()
}

/// Every focusable drawn past the window's left or right edge, by its
/// element and the last `accessible-id` the walk passed, in one walk of
/// what is shown.
fn outside(app: &AppWindow, width: f32) -> Vec<String> {
    let root = ElementQuery::from_root(app)
        .find_first()
        .expect("the window has a root");
    let mut named = String::new();
    let mut out = Vec::new();
    root.visit_descendants(|element: ElementHandle| {
        if let Some(id) = element.accessible_id().filter(|id| !id.is_empty()) {
            named = id.to_string();
        }
        let focusable = element
            .type_name()
            .is_some_and(|name| name == "FocusScope" || name == "TextInput");
        let left = element.absolute_position().x;
        let right = left + element.size().width;
        if focusable && (left < -0.5 || right > width + 0.5) {
            let element = element.id().unwrap_or_default();
            out.push(format!("{element} after {named} spans {left} to {right}"));
        }
        ControlFlow::<()>::Continue(())
    });
    out
}

/// The least window width at which the pane shows its list and its
/// detail side by side, with focus in the list: a probe of the pane's
/// own measure, which the window's tree doesn't carry.
fn threshold(app: &AppWindow, detail_probe: &str) -> f32 {
    let (mut one, mut two) = (LEAST, 1200.0_f32);
    resize(app, two);
    assert!(
        shown(app, detail_probe),
        "a wide window shows the detail beside the list"
    );
    while two - one > 1.0 {
        let middle = ((one + two) / 2.0).floor();
        resize(app, middle);
        if shown(app, detail_probe) {
            two = middle;
        } else {
            one = middle;
        }
    }
    two
}

/// In couch mode, at the least window, at the widest window that shows
/// one column and at the narrowest that shows two, every focusable of
/// the Pads pane and the Profiles pane is inside the window, the list
/// and the detail alike: a DualSense's and a Steam Controller's with
/// what they hold drawn, a running profile's and another's.
#[test]
fn nothing_focusable_is_drawn_outside_the_window_in_couch_mode() {
    let app = app();
    let nav = app.global::<Nav>();
    let mut wrong = Vec::new();
    let mut check = |app: &AppWindow, what: &str, width: f32| {
        for spans in outside(app, width) {
            wrong.push(format!("{what} at {width}: {spans}"));
        }
    };

    // The pads, from their list. The list is focused, so the switch is
    // found with the list shown in one column.
    app.invoke_focus_active_sidebar_item();
    press(&app, Key::RightArrow);
    select_pad(&app, DUALSENSE, false);
    let pads_at = threshold(&app, "pads-help-status");
    for (pad, steam) in [(DUALSENSE, false), (STEAM, true)] {
        for width in [LEAST, pads_at - 1.0, pads_at] {
            resize(&app, width);
            nav.invoke_request_column(1);
            select_pad(&app, pad, steam);
            check(&app, &format!("{pad}'s list"), width);
            nav.invoke_request_column(2);
            settle();
            assert!(shown(&app, "pads-live-pad"), "{pad} at {width}");
            check(&app, &format!("{pad}'s detail"), width);
        }
    }

    // The profiles.
    app.set_active_pane(Pane::Profiles);
    settle();
    app.invoke_focus_active_sidebar_item();
    press(&app, Key::RightArrow);
    let profiles_at = threshold(&app, "profiles-help-status");
    for name in ["couch", "desk"] {
        for width in [LEAST, profiles_at - 1.0, profiles_at] {
            resize(&app, width);
            nav.invoke_request_column(1);
            app.global::<Profiles>().invoke_select(name.into());
            settle();
            check(&app, &format!("{name}'s list"), width);
            nav.invoke_request_column(2);
            settle();
            assert!(shown(&app, "profiles-help-inputs"), "{name} at {width}");
            check(&app, &format!("{name}'s detail"), width);
        }
    }
    assert!(wrong.is_empty(), "{wrong:#?}");

    // One column is couch mode's least window's, and a desktop's least
    // window has room for both.
    assert!(
        pads_at > LEAST && pads_at <= DESK && profiles_at > LEAST && profiles_at <= DESK,
        "the pads switch at {pads_at}, the profiles at {profiles_at}"
    );
}

/// In one column a pad chosen from the list shows its detail in the
/// list's place, by Return or Right; Escape, Left at the row's start and
/// the way back in the header bring the list back with the same row
/// focused, and Escape closes a help bubble before it leaves.
#[test]
fn a_pad_s_detail_takes_the_list_s_place_and_the_keys_bring_the_list_back() {
    let app = app();
    let nav = app.global::<Nav>();
    let list = app.global::<Pads>();
    app.invoke_focus_active_sidebar_item();
    press(&app, Key::RightArrow);
    assert_eq!(nav.get_column(), 1);
    assert_eq!(nav.get_focus_id(), DUALSENSE_ROW);
    // The list alone: no detail beside it.
    assert!(!shown(&app, "pads-identify"));
    press(&app, Key::DownArrow);
    assert_eq!(nav.get_focus_id(), STEAM_ROW);
    assert!(!shown(&app, "pads-identify"));

    for open in [Key::Return, Key::RightArrow] {
        press(&app, open);
        assert_eq!(nav.get_column(), 2, "{open:?}");
        assert_eq!(nav.get_focus_id(), "pads-identify");
        assert!(!shown(&app, STEAM_ROW), "{open:?}: the list is hidden");
        assert!(shown(&app, "pads-back"));
        // Left at the start of the row, and Escape: the list, on the
        // same row.
        let back = if open == Key::Return {
            Key::Escape
        } else {
            Key::LeftArrow
        };
        press(&app, back);
        assert_eq!(nav.get_column(), 1, "{back:?}");
        assert_eq!(nav.get_focus_id(), STEAM_ROW);
        assert_eq!(list.get_selected_index(), 1);
        assert!(!shown(&app, "pads-identify"));
    }

    // The way back in the header: the first stop of its row, above the
    // STATUS group's, where the tile is in two columns.
    press(&app, Key::Return);
    press(&app, Key::UpArrow);
    assert_eq!(nav.get_focus_id(), "pads-help-status");
    press(&app, Key::UpArrow);
    assert_eq!(nav.get_focus_id(), "pads-back");
    press(&app, Key::Return);
    assert_eq!(nav.get_focus_id(), STEAM_ROW);
    assert!(shown(&app, STEAM_ROW) && !shown(&app, "pads-back"));

    // A help bubble pinned in the detail goes first, then the detail.
    press(&app, Key::Return);
    for _ in 0..4 {
        if nav.get_focus_id() == "pads-help-live" {
            break;
        }
        press(&app, Key::DownArrow);
    }
    assert_eq!(nav.get_focus_id(), "pads-help-live");
    press(&app, Key::Return);
    assert!(app.global::<Help>().get_shown());
    press(&app, Key::Escape);
    assert!(!app.global::<Help>().get_shown());
    assert_eq!(nav.get_column(), 2);
    press(&app, Key::Escape);
    assert_eq!(nav.get_focus_id(), STEAM_ROW);
    // And on to the sidebar.
    press(&app, Key::Escape);
    assert_eq!(nav.get_column(), 0);
    assert!(shown(&app, STEAM_ROW));
}

/// A pointer has neither Escape nor Left: a click on a row opens its
/// detail, and the button in the tile's place brings the list back.
#[test]
fn a_click_opens_a_detail_and_its_back_button_closes_it() {
    let app = app();
    let nav = app.global::<Nav>();
    crate::support::activate_shown(&app, DUALSENSE_ROW);
    assert_eq!(nav.get_column(), 2);
    assert!(shown(&app, "pads-identify") && !shown(&app, DUALSENSE_ROW));
    crate::support::activate_shown(&app, "pads-back");
    assert_eq!(nav.get_column(), 1);
    assert_eq!(nav.get_focus_id(), DUALSENSE_ROW);
    assert!(!shown(&app, "pads-identify"));

    // Two columns have the tile there, and no way back to take.
    resize(&app, DESK);
    assert!(shown(&app, "pads-identify") && !shown(&app, "pads-back"));
}

/// Resizing across the switch keeps the selection, and the side focus
/// is on is the side shown.
#[test]
fn crossing_the_switch_keeps_the_selection_and_shows_the_side_focus_is_on() {
    let app = app();
    let nav = app.global::<Nav>();
    let list = app.global::<Pads>();
    app.invoke_focus_active_sidebar_item();
    press(&app, Key::RightArrow);
    let at = threshold(&app, "pads-help-status");
    // Focus in the detail, in two columns, then one.
    resize(&app, at);
    press(&app, Key::DownArrow);
    press(&app, Key::RightArrow);
    assert_eq!(nav.get_focus_id(), "pads-identify");
    resize(&app, at - 1.0);
    assert_eq!(nav.get_focus_id(), "pads-identify");
    assert!(shown(&app, "pads-identify") && !shown(&app, STEAM_ROW));
    // Back to the list in one column, then two.
    press(&app, Key::Escape);
    assert_eq!(nav.get_focus_id(), STEAM_ROW);
    resize(&app, at);
    assert_eq!(nav.get_focus_id(), STEAM_ROW);
    assert!(shown(&app, "pads-identify") && shown(&app, STEAM_ROW));
    // Focus in the list, as the window narrows again: the list.
    resize(&app, at - 1.0);
    assert!(shown(&app, STEAM_ROW) && !shown(&app, "pads-identify"));
    assert_eq!(list.get_selected_index(), 1);
    // The keys go on from where focus was.
    press(&app, Key::Return);
    assert_eq!(nav.get_focus_id(), "pads-identify");
    // On the sidebar the pane shows its list.
    resize(&app, at);
    app.invoke_focus_active_sidebar_item();
    resize(&app, at - 1.0);
    assert!(shown(&app, STEAM_ROW) && !shown(&app, "pads-identify"));
}

/// The Profiles pane is the Pads pane's shape: a profile opened from
/// the list takes its place, and comes back on Escape; a pad's profile
/// opened from its detail lands in that profile's detail, and history
/// back lands on the pencil that opened it, in the pad's.
#[test]
fn a_profile_s_detail_takes_the_list_s_place_and_a_click_through_lands_in_one() {
    let app = app();
    let nav = app.global::<Nav>();
    app.invoke_navigate(Pane::Profiles);
    settle();
    app.invoke_focus_active_sidebar_item();
    press(&app, Key::RightArrow);
    assert_eq!(nav.get_focus_id(), "profiles-row-couch");
    assert!(!shown(&app, "profiles-name"));
    press(&app, Key::Return);
    assert_eq!(nav.get_focus_id(), "profiles-stop");
    assert!(shown(&app, "profiles-name") && !shown(&app, "profiles-new"));
    press(&app, Key::UpArrow);
    press(&app, Key::UpArrow);
    assert_eq!(nav.get_focus_id(), "profiles-back");
    // The header's row goes on from the way back.
    press(&app, Key::RightArrow);
    assert_eq!(nav.get_focus_id(), "profiles-duplicate");
    press(&app, Key::LeftArrow);
    assert_eq!(nav.get_focus_id(), "profiles-back");
    press(&app, Key::Escape);
    assert_eq!(nav.get_focus_id(), "profiles-row-couch");
    assert!(shown(&app, "profiles-new") && !shown(&app, "profiles-name"));

    // From a pad's detail to its profile's, and back.
    app.global::<Pads>().set_selected_index(0);
    nav.invoke_request_column(0);
    app.invoke_focus_active_sidebar_item();
    press(&app, Key::UpArrow);
    assert_eq!(app.get_active_pane(), Pane::Pads);
    press(&app, Key::RightArrow);
    press(&app, Key::Return);
    for _ in 0..8 {
        if nav.get_focus_id() == "pads-profile-couch" {
            break;
        }
        press(&app, Key::DownArrow);
    }
    assert_eq!(nav.get_focus_id(), "pads-profile-couch");
    press(&app, Key::Return);
    for _ in 0..4 {
        settle();
    }
    assert_eq!(app.get_active_pane(), Pane::Profiles);
    assert_eq!(nav.get_column(), 2);
    assert!(shown(&app, "profiles-name") && !shown(&app, "profiles-row-couch"));
    press_with_alt(&app, Key::LeftArrow);
    for _ in 0..4 {
        settle();
    }
    assert_eq!(app.get_active_pane(), Pane::Pads);
    assert_eq!(nav.get_focus_id(), "pads-profile-couch");
    assert!(!shown(&app, DUALSENSE_ROW));
}

/// The way back's arrow is the desktop theme's, as the window's other
/// glyphs are: drawn where the theme has one, and nothing where it has
/// none, the button's tip and label still saying what it does.
#[test]
fn the_way_back_is_drawn_with_the_theme_s_arrow() {
    let app = app();
    ctrlassist_gui::load_icons(&app);
    let themed = ctrlassist_icons::resolve(
        &["go-previous", "draw-arrow-back"],
        ctrlassist_icons::Variant::Symbolic,
    )
    .is_some();
    let drawn = app.global::<ctrlassist_gui::Icons>().get_back().size();
    assert_eq!(drawn.width > 0 && drawn.height > 0, themed, "{drawn:?}");
}
