//! The window's help (docs/gui/contextual-help.md): the "i" after a
//! group's title or at a row's end, pinned by a click or by keys, and
//! the tip of an icon-only button. The element tree and the `Help`
//! global are what is read: the testing backend has no pointer timing
//! and no pixels, so the hover delay under a real pointer and where the
//! bubble is drawn are looked at by hand.

use ctrlassist_gui::{AppWindow, Help, Nav, Pads, Pane, Profiles};
use i_slint_backend_testing::ElementHandle;
use slint::platform::Key;
use slint::{ComponentHandle, SharedString};

use crate::support::{elapse, find_by_accessible_id, press, settle};

/// The window on the Pads pane with the pad a running profile has
/// selected, so every group of its detail is there.
fn on_a_pad() -> AppWindow {
    let app = crate::pads_pane::app();
    app.window()
        .set_size(slint::LogicalSize::new(1000.0, 1600.0));
    app.global::<Pads>().set_selected_index(1);
    settle();
    app
}

/// The window on the Profiles pane with `name` selected.
fn on_a_profile(name: &str) -> AppWindow {
    let app = crate::profiles_pane::app();
    app.global::<Profiles>().invoke_select(name.into());
    settle();
    app
}

fn help_button(app: &AppWindow, id: &str) -> ElementHandle {
    find_by_accessible_id(app, id).unwrap_or_else(|| unreachable!("no help button `{id}`"))
}

/// What the "i" of that id would show.
fn text_of(app: &AppWindow, id: &str) -> SharedString {
    help_button(app, id)
        .accessible_description()
        .unwrap_or_default()
}

fn focus(app: &AppWindow) -> SharedString {
    app.global::<Nav>().get_focus_id()
}

/// Each of those "i"s is in the tree as a button named for what it
/// does, with its text as its description, which is what a screen
/// reader says of it; and no two of them say the same thing.
fn each_is_a_button_that_carries_its_text(app: &AppWindow, ids: &[&str]) {
    let mut texts = Vec::new();
    for id in ids {
        assert_eq!(
            help_button(app, id).accessible_label().as_deref(),
            Some("Show help"),
            "{id}"
        );
        let text = text_of(app, id);
        assert!(!text.is_empty(), "{id} has nothing to say");
        texts.push(text);
    }
    texts.sort();
    texts.dedup();
    assert_eq!(texts.len(), ids.len(), "two of {ids:?} say the same");
}

#[test]
fn a_pad_s_groups_and_its_visibility_each_have_an_i() {
    each_is_a_button_that_carries_its_text(
        &on_a_pad(),
        &[
            "pads-help-status",
            "pads-help-visibility",
            "pads-help-live",
            "pads-help-profiles",
            "pads-help-info",
        ],
    );
}

/// A preset has an "i" on each of its cards and on Managed; while it
/// runs as a toggle, on who has control too.
#[test]
fn a_profile_s_cards_and_its_rows_of_state_each_have_an_i() {
    let app = on_a_profile("couch");
    each_is_a_button_that_carries_its_text(
        &app,
        &[
            "profiles-help-status",
            "profiles-help-managed",
            "profiles-help-inputs",
            "profiles-help-outputs",
            "profiles-help-preset",
        ],
    );
    app.global::<Profiles>().invoke_select("quick".into());
    settle();
    each_is_a_button_that_carries_its_text(
        &app,
        &["profiles-help-managed", "profiles-help-node-mux"],
    );
}

#[test]
fn the_groups_of_settings_and_about_each_have_an_i() {
    let app = crate::pads_pane::app();
    app.window()
        .set_size(slint::LogicalSize::new(1000.0, 1600.0));
    app.set_active_pane(Pane::Settings);
    settle();
    each_is_a_button_that_carries_its_text(&app, &["settings-help-notify", "settings-help-couch"]);
    app.set_active_pane(Pane::About);
    settle();
    each_is_a_button_that_carries_its_text(&app, &["about-help-components"]);
}

/// A click pins the bubble, a second on the same "i" takes it away, and
/// a click on another "i" hands the bubble over.
#[test]
fn a_click_pins_a_second_unpins_and_another_i_takes_over() {
    let app = on_a_pad();
    let help = app.global::<Help>();
    assert!(!help.get_shown(), "nothing shows before anything is asked");

    let status = help_button(&app, "pads-help-status");
    status.invoke_accessible_default_action();
    assert!(help.get_shown() && help.get_pinned());
    assert_eq!(help.get_text(), text_of(&app, "pads-help-status"));
    status.invoke_accessible_default_action();
    assert!(!help.get_shown(), "the same \"i\" again closes it");

    status.invoke_accessible_default_action();
    help_button(&app, "pads-help-info").invoke_accessible_default_action();
    assert!(help.get_shown() && help.get_pinned());
    assert_eq!(help.get_text(), text_of(&app, "pads-help-info"));
}

/// Going to another pane takes a pinned bubble away: the "i" that owns
/// it is gone with its pane, and can't.
#[test]
fn a_change_of_pane_closes_the_bubble() {
    let app = on_a_pad();
    let help = app.global::<Help>();
    help_button(&app, "pads-help-status").invoke_accessible_default_action();
    assert!(help.get_shown());
    app.set_active_pane(Pane::About);
    settle();
    assert!(!help.get_shown());
}

/// By keys to the Managed row of `couch`, whose stops are its switch
/// and its "i".
fn on_the_managed_row() -> AppWindow {
    let app = on_a_profile("couch");
    crate::profiles_pane::focus_by_keys(&app, "profiles-managed");
    app
}

/// An "i" is a stop of its row, the last: Return pins its help, which
/// stays while focus is on that row and goes when focus leaves it, at a
/// second Return, and at Escape, which leaves focus where it is.
#[test]
fn return_on_an_i_pins_its_help_until_focus_leaves_the_row() {
    let app = on_the_managed_row();
    let help = app.global::<Help>();

    press(&app, Key::RightArrow);
    assert_eq!(focus(&app), "profiles-help-managed");
    press(&app, Key::Return);
    assert!(
        help.get_shown() && help.get_pinned(),
        "Return pinned the help"
    );
    assert_eq!(help.get_text(), text_of(&app, "profiles-help-managed"));
    // Back along the row to its switch: still there. On to another row:
    // gone.
    press(&app, Key::LeftArrow);
    assert_eq!(focus(&app), "profiles-managed");
    assert!(help.get_shown(), "the help stays while focus is on its row");
    press(&app, Key::DownArrow);
    assert!(!help.get_shown(), "leaving the row closed it");

    press(&app, Key::UpArrow);
    press(&app, Key::RightArrow);
    assert_eq!(focus(&app), "profiles-help-managed");
    press(&app, Key::Return);
    press(&app, Key::Return);
    assert!(!help.get_shown(), "a second Return closes it");
    press(&app, Key::Return);
    press(&app, Key::Escape);
    assert!(!help.get_shown(), "Escape closes it");
    assert_eq!(
        focus(&app),
        "profiles-help-managed",
        "and leaves focus on the \"i\""
    );
}

/// The "i" is its row's last stop, so Right from it looks for a next
/// one and comes back: that must not take for focus leaving the row.
#[test]
fn right_at_the_end_of_a_row_keeps_its_pinned_help() {
    let app = on_the_managed_row();
    let help = app.global::<Help>();
    press(&app, Key::RightArrow);
    press(&app, Key::Return);
    assert!(help.get_shown() && help.get_pinned());
    press(&app, Key::RightArrow);
    assert_eq!(focus(&app), "profiles-help-managed");
    assert!(
        help.get_shown(),
        "the look past the row's end closed nothing"
    );
    press(&app, Key::DownArrow);
    assert!(!help.get_shown());
}

/// Menu, a gamepad's Square, shows the help of the row focus is on from
/// any of its stops, and takes it away again, without moving focus. On
/// a row with no help it does nothing.
#[test]
fn menu_toggles_the_focused_row_s_help_without_moving_focus() {
    let app = on_the_managed_row();
    let help = app.global::<Help>();

    press(&app, Key::Menu);
    assert!(
        help.get_shown() && help.get_pinned(),
        "Menu pinned the row's help"
    );
    assert_eq!(help.get_text(), text_of(&app, "profiles-help-managed"));
    assert_eq!(
        focus(&app),
        "profiles-managed",
        "focus stayed on the switch"
    );
    press(&app, Key::Menu);
    assert!(!help.get_shown(), "Menu again closed it");

    // Start, on the row above, says what it does beside itself and has
    // no "i".
    press(&app, Key::UpArrow);
    assert_eq!(focus(&app), "profiles-start");
    press(&app, Key::Menu);
    assert!(!help.get_shown());
}

/// A row of a card has no "i" of its own: its card's title has. Menu on
/// such a row shows that card's help, and no other card's, and it goes
/// when focus leaves the row.
#[test]
fn menu_on_a_card_s_row_shows_that_card_s_help() {
    let app = on_a_profile("couch");
    let help = app.global::<Help>();
    for (row, card) in [
        ("profiles-field-primary", "profiles-help-inputs"),
        ("profiles-field-identity", "profiles-help-outputs"),
        ("profiles-field-rumble", "profiles-help-preset"),
    ] {
        crate::profiles_pane::focus_by_keys(&app, row);
        press(&app, Key::Menu);
        assert!(help.get_shown() && help.get_pinned(), "{row}");
        assert_eq!(help.get_text(), text_of(&app, card), "{row}");
        assert_eq!(focus(&app), row, "focus stayed on the row's control");
        press(&app, Key::Menu);
        assert!(!help.get_shown(), "{row}: Menu again closed it");
        press(&app, Key::Menu);
        press(&app, Key::UpArrow);
        assert!(!help.get_shown(), "{row}: leaving the row closed it");
    }
}

/// Menu on a card's own "i" shows that card's help: the cards' titles
/// are rows apart, so one doesn't answer for another.
#[test]
fn menu_on_a_card_s_i_shows_its_own_help() {
    let app = on_a_profile("couch");
    let help = app.global::<Help>();
    for card in [
        "profiles-help-inputs",
        "profiles-help-outputs",
        "profiles-help-preset",
    ] {
        crate::profiles_pane::focus_by_keys(&app, card);
        press(&app, Key::Menu);
        assert!(help.get_shown() && help.get_pinned(), "{card}");
        assert_eq!(help.get_text(), text_of(&app, card), "{card}");
        press(&app, Key::Menu);
        assert!(!help.get_shown(), "{card}: Menu again closed it");
    }
}

/// Escape takes a bubble away before it does anything else, however
/// the bubble came: focus stays, and the next Escape is the one that
/// goes back to the list.
#[test]
fn escape_closes_a_bubble_before_it_moves_focus() {
    let app = on_the_managed_row();
    let help = app.global::<Help>();
    let nav = app.global::<Nav>();
    press(&app, Key::Menu);
    assert!(help.get_shown());
    press(&app, Key::Escape);
    assert!(!help.get_shown(), "Escape closed the bubble");
    assert_eq!(focus(&app), "profiles-managed", "and focus stayed");
    assert_eq!(nav.get_column(), 2);
    press(&app, Key::Escape);
    assert_eq!(nav.get_column(), 1, "the next Escape left the detail");
}

/// An icon-only button says what it does once keyboard focus has rested
/// on it, as it does under a pointer, which is all that explains a
/// glyph to someone with a remote. Not the moment focus lands, and no
/// longer once focus has moved on.
#[test]
fn an_icon_button_shows_its_tip_once_focus_has_rested_on_it() {
    let app = crate::pads_pane::app();
    let help = app.global::<Help>();
    crate::pads_pane::focus_by_keys(&app, 1, "pads-profile-desk");
    assert!(!help.get_shown(), "no tip the moment focus lands");
    elapse(800);
    assert!(help.get_shown(), "the tip shows once focus has rested");
    assert!(!help.get_pinned(), "and isn't pinned");
    assert_eq!(help.get_text(), "Open desk");
    press(&app, Key::DownArrow);
    assert!(!help.get_shown(), "focus moving on hides it");
}

/// Menu in a text field, which has no help, shows nothing and opens no
/// menu of the field's own: the shell takes the key, and the field
/// keeps focus and takes what is typed next.
#[test]
fn menu_in_a_text_field_shows_nothing_and_typing_goes_on() {
    let app = on_a_profile("couch");
    app.show().expect("the testing backend shows a window");
    crate::support::activate_shown(&app, "profiles-duplicate");
    let name = || {
        find_by_accessible_id(&app, "dialog-name")
            .and_then(|field| field.accessible_value())
            .unwrap_or_default()
    };
    // The offered name is selected whole, so the first letter typed
    // takes its place.
    crate::support::press_text(&app, SharedString::from("x"));
    assert_eq!(name(), "x");
    let seen = ctrlassist_gui::keys::key_seen(&app);
    press(&app, Key::Menu);
    assert_eq!(
        ctrlassist_gui::keys::key_seen(&app),
        seen + 1,
        "the shell saw the Menu key"
    );
    assert!(!app.global::<Help>().get_shown());
    crate::support::press_text(&app, SharedString::from("y"));
    assert_eq!(name(), "xy", "typing went on in the field");
}
