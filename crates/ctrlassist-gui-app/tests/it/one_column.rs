//! One column (docs/gui/remote-navigation.md): where a pane's list and
//! its detail don't fit side by side, the pane shows one of the two, in
//! couch mode and on a desktop alike. Where the switch falls, that
//! nothing is drawn outside the window on either side of it, and the
//! keys, a pointer and a resize between the two, in couch mode's least
//! window and in a desktop window tiled narrower than its own least.

use ctrlassist::{
    Identity, NotificationSettings, Pad, PadSnapshot, Phase, Profile, Setup, SetupNode, SetupSink,
    SetupSource, SnapshotButton, SnapshotContact, SnapshotMotion,
};
use ctrlassist_gui::state::{Presence, Snapshot};
use ctrlassist_gui::{
    AppWindow, Couch, Help, Live, Nav, Pads, Pane, Profiles, keys, live, nav, pads, profiles,
};
use slint::platform::Key;
use slint::{ComponentHandle, Model as _};

use crate::support::{find_by_accessible_id, overruns, press, press_with_alt, settle};

const DUALSENSE: &str = "address:0a:1b:2c:3d:4e:14";
const DUALSENSE_ROW: &str = "pads-row-address-0a-1b-2c-3d-4e-14";
const STEAM: &str = "serial:28de:1302:FX12345678";
const STEAM_ROW: &str = "pads-row-serial-28de-1302-FX12345678";
const XBOX: &str = "address:1a:2b:3c:4d:5e:da";
const XBOX_ROW: &str = "pads-row-address-1a-2b-3c-4d-5e-da";

/// The least window couch mode allows.
const LEAST: f32 = 480.0;
/// The least window a desktop declares.
const DESK: f32 = 720.0;
/// A desktop window narrower than it declares it can be, as KDE Plasma
/// tiles one: the width it was seen at.
const TILED: f32 = 587.0;
/// Tall enough that no detail scrolls: what a scroll view clips isn't
/// in the tree the walk reads.
const TALL: f32 = 1600.0;

/// The narrowest window of a mode: couch mode's least, or a desktop
/// window tiled narrower than its own.
fn narrowest(couch: bool) -> f32 {
    if couch { LEAST } else { TILED }
}

fn pad(id: &str, name: &str, (vendor, product): (u16, u16), setup: Option<&str>) -> Pad {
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

/// A DualSense and a Steam Controller in `couch`, running and changed
/// since it started, with a choice of who has control; a free Xbox pad;
/// `desk`, kept and not running.
fn snapshot() -> Snapshot {
    let source = |name: &str, pad: &str| SetupSource {
        name: name.to_string(),
        pad: Some(pad.to_string()),
        present: true,
        no_card: false,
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
        version: Some(env!("CARGO_PKG_VERSION").to_string()),
        tray_presence: Presence::Up,
        notifications: Some(NotificationSettings::default()),
        daemon: ctrlassist::Snapshot {
            hydrated: true,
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
                    battery: None,
                    name: "game".to_string(),
                    identity: "dualsense".to_string(),
                    bluetooth: false,
                    node: Some("/dev/input/event27".to_string()),
                    speakers: Vec::new(),
                    microphones: Vec::new(),
                    haptics: Vec::new(),
                }],
                nodes: vec![SetupNode {
                    name: "mux".to_string(),
                    choices: vec!["primary".to_string(), "assist".to_string()],
                    selected: 0,
                }],
                stale: true,
                behind: None,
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
            preset_form: ctrlassist::PresetForm::Served(ctrlassist_protocol::form::fields()),
            ..ctrlassist::Snapshot::default()
        },
        ..Snapshot::default()
    }
}

/// What a pad held in someone's hands sends: a Steam Controller's with
/// its second trackpad, so its whole drawing shows.
fn held(steam: bool) -> PadSnapshot {
    PadSnapshot {
        left: [0.5, -0.25],
        right: [0.0, 1.0],
        triggers: [0.0, 0.75],
        buttons: vec![SnapshotButton::South],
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
        second_touchpad: steam.then(|| [SnapshotContact::default(), SnapshotContact::default()]),
    }
}

/// The window in couch mode or not, at a width, on the Pads page, with
/// the links between the two panes wired.
fn app(couch: bool, width: f32) -> AppWindow {
    i_slint_backend_testing::init_no_event_loop();
    profiles::forget_held();
    let app = AppWindow::new().expect("the window builds on the testing backend");
    let handles = nav::wire(&app);
    keys::bind_key_router(&app);
    profiles::bind_local(&app, &handles);
    pads::bind_links(&app, &handles);
    snapshot().show(&app);
    app.global::<Couch>().set_active(couch);
    resize(&app, width);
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

/// In couch mode and on a desktop, at the mode's narrowest window, at
/// the widest window that shows one column and at the narrowest that
/// shows two, nothing of the Pads pane and the Profiles pane is drawn
/// outside the window, the list and the detail alike: a DualSense's and
/// a Steam Controller's with what they hold drawn, a running profile's
/// and another's. The switch is the window's width alone, at the same
/// width in both modes, and a desktop's declared least has room for
/// both columns.
#[test]
fn nothing_is_drawn_outside_a_narrow_window_on_either_side_of_the_switch() {
    let app = app(true, LEAST);
    let nav = app.global::<Nav>();
    let mut wrong = Vec::new();
    let mut check = |app: &AppWindow, what: &str, width: f32| {
        for spans in overruns(app, width) {
            wrong.push(format!("{what} at {width}: {spans}"));
        }
    };

    let mut switches = Vec::new();
    for couch in [true, false] {
        app.global::<Couch>().set_active(couch);
        let narrowest = narrowest(couch);

        // The pads, from their list. The list is focused, so the switch
        // is found with the list shown in one column.
        app.set_active_pane(Pane::Pads);
        settle();
        app.invoke_focus_active_sidebar_item();
        press(&app, Key::RightArrow);
        select_pad(&app, DUALSENSE, false);
        let pads_at = threshold(&app, "pads-help-status");
        for (pad, steam) in [(DUALSENSE, false), (STEAM, true)] {
            for width in [narrowest, pads_at - 1.0, pads_at] {
                resize(&app, width);
                nav.invoke_request_column(1);
                select_pad(&app, pad, steam);
                check(&app, &format!("couch {couch}, {pad}'s list"), width);
                nav.invoke_request_column(2);
                settle();
                assert!(shown(&app, "pads-live-pad"), "{pad} at {width}");
                check(&app, &format!("couch {couch}, {pad}'s detail"), width);
            }
        }

        // The profiles.
        app.set_active_pane(Pane::Profiles);
        settle();
        app.invoke_focus_active_sidebar_item();
        press(&app, Key::RightArrow);
        let profiles_at = threshold(&app, "profiles-help-status");
        for name in ["couch", "desk"] {
            for width in [narrowest, profiles_at - 1.0, profiles_at] {
                resize(&app, width);
                nav.invoke_request_column(1);
                app.global::<Profiles>().invoke_select(name.into());
                settle();
                check(&app, &format!("couch {couch}, {name}'s list"), width);
                nav.invoke_request_column(2);
                settle();
                assert!(shown(&app, "profiles-help-inputs"), "{name} at {width}");
                check(&app, &format!("couch {couch}, {name}'s detail"), width);
            }
        }
        switches.push((pads_at, profiles_at));
    }
    assert!(wrong.is_empty(), "{wrong:#?}");

    let [(pads_at, profiles_at), desktop] = switches[..] else {
        unreachable!("a switch measured in each mode")
    };
    assert_eq!(
        desktop,
        (pads_at, profiles_at),
        "couch mode's, then a desktop's"
    );
    assert!(
        pads_at > TILED && pads_at <= DESK && profiles_at > TILED && profiles_at <= DESK,
        "the pads switch at {pads_at}, the profiles at {profiles_at}"
    );
}

/// A desktop window at the least width it declares, or wider, shows
/// each pane's list and detail side by side, for every real pad and
/// every profile.
#[test]
fn a_desktop_window_at_its_declared_least_or_wider_never_switches() {
    let app = app(false, DESK);
    for width in [DESK, 1000.0] {
        resize(&app, width);
        app.set_active_pane(Pane::Pads);
        settle();
        for (pad, row, steam) in [
            (DUALSENSE, DUALSENSE_ROW, false),
            (STEAM, STEAM_ROW, true),
            (XBOX, XBOX_ROW, false),
        ] {
            select_pad(&app, pad, steam);
            assert!(
                shown(&app, row) && shown(&app, "pads-help-status"),
                "{pad} at {width}"
            );
        }
        app.set_active_pane(Pane::Profiles);
        settle();
        for name in ["couch", "desk"] {
            app.global::<Profiles>().invoke_select(name.into());
            settle();
            assert!(
                shown(&app, &format!("profiles-row-{name}")) && shown(&app, "profiles-help-status"),
                "{name} at {width}"
            );
        }
    }
}

/// A desktop window tiled narrower than its declared least (Plasma
/// tiles one so, whatever it declares) shows each pane in one column,
/// as couch mode's narrow window does, with nothing past its edge: the
/// list alone, and a row's detail alone once it is opened.
#[test]
fn a_desktop_window_tiled_narrower_than_its_least_shows_one_column() {
    let app = app(false, TILED);
    let nav = app.global::<Nav>();
    app.invoke_focus_active_sidebar_item();
    press(&app, Key::RightArrow);
    assert_eq!(nav.get_focus_id(), DUALSENSE_ROW);
    assert!(!shown(&app, "pads-help-status"));
    assert_eq!(overruns(&app, TILED), Vec::<String>::new());
    press(&app, Key::Return);
    assert_eq!(nav.get_focus_id(), "pads-identify");
    assert!(!shown(&app, DUALSENSE_ROW) && shown(&app, "pads-back"));
    assert_eq!(overruns(&app, TILED), Vec::<String>::new());

    app.invoke_navigate(Pane::Profiles);
    settle();
    app.invoke_focus_active_sidebar_item();
    press(&app, Key::RightArrow);
    assert_eq!(nav.get_focus_id(), "profiles-row-couch");
    assert!(!shown(&app, "profiles-help-status"));
    assert_eq!(overruns(&app, TILED), Vec::<String>::new());
    press(&app, Key::Return);
    assert_eq!(nav.get_focus_id(), "profiles-stop");
    assert!(!shown(&app, "profiles-row-couch") && shown(&app, "profiles-back"));
    assert_eq!(overruns(&app, TILED), Vec::<String>::new());
}

/// In one column a pad chosen from the list shows its detail in the
/// list's place, by Return or Right; Escape, Left at the row's start and
/// the way back in the header bring the list back with the same row
/// focused, and Escape closes a help bubble before it leaves.
fn a_pad_s_detail_takes_the_list_s_place_by_keys(couch: bool) {
    let app = app(couch, narrowest(couch));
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

#[test]
fn a_pad_s_detail_takes_the_list_s_place_by_keys_in_couch_mode() {
    a_pad_s_detail_takes_the_list_s_place_by_keys(true);
}

#[test]
fn a_pad_s_detail_takes_the_list_s_place_by_keys_on_a_tiled_desktop() {
    a_pad_s_detail_takes_the_list_s_place_by_keys(false);
}

/// A pointer has neither Escape nor Left: a click on a row opens its
/// detail, and the button in the tile's place brings the list back.
fn a_click_opens_a_detail_and_its_back_button_closes_it(couch: bool) {
    let app = app(couch, narrowest(couch));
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

#[test]
fn a_click_opens_a_detail_and_its_back_button_closes_it_in_couch_mode() {
    a_click_opens_a_detail_and_its_back_button_closes_it(true);
}

#[test]
fn a_click_opens_a_detail_and_its_back_button_closes_it_on_a_tiled_desktop() {
    a_click_opens_a_detail_and_its_back_button_closes_it(false);
}

/// Resizing across the switch keeps the selection, and the side focus
/// is on is the side shown.
fn crossing_the_switch_keeps_the_selection_and_shows_the_side_focus_is_on(couch: bool) {
    let app = app(couch, narrowest(couch));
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

#[test]
fn crossing_the_switch_keeps_the_selection_and_shows_the_side_focus_is_on_in_couch_mode() {
    crossing_the_switch_keeps_the_selection_and_shows_the_side_focus_is_on(true);
}

#[test]
fn crossing_the_switch_keeps_the_selection_and_shows_the_side_focus_is_on_on_a_tiled_desktop() {
    crossing_the_switch_keeps_the_selection_and_shows_the_side_focus_is_on(false);
}

/// The Profiles pane is the Pads pane's shape: a profile opened from
/// the list takes its place, and comes back on Escape; a pad's profile
/// opened from its detail lands in that profile's detail, and history
/// back lands on the pencil that opened it, in the pad's.
fn a_profile_s_detail_takes_the_list_s_place_and_a_click_through_lands_in_one(couch: bool) {
    let app = app(couch, narrowest(couch));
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

#[test]
fn a_profile_s_detail_takes_the_list_s_place_and_a_click_through_lands_in_one_in_couch_mode() {
    a_profile_s_detail_takes_the_list_s_place_and_a_click_through_lands_in_one(true);
}

#[test]
fn a_profile_s_detail_takes_the_list_s_place_and_a_click_through_lands_in_one_on_a_tiled_desktop() {
    a_profile_s_detail_takes_the_list_s_place_and_a_click_through_lands_in_one(false);
}

/// The way back's arrow is the desktop theme's, as the window's other
/// glyphs are: drawn where the theme has one, and nothing where it has
/// none, the button's tip and label still saying what it does.
#[test]
fn the_way_back_is_drawn_with_the_theme_s_arrow() {
    let app = app(true, LEAST);
    ctrlassist_gui::load_icons(&app);
    let themed = ctrlassist_icons::resolve(
        &["go-previous", "draw-arrow-back"],
        ctrlassist_icons::Variant::Symbolic,
    )
    .is_some();
    let drawn = app.global::<ctrlassist_gui::Icons>().get_back().size();
    assert_eq!(drawn.width > 0 && drawn.height > 0, themed, "{drawn:?}");
}
