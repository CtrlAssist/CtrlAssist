//! The window's icons, resolved against the user's freedesktop icon
//! theme by name, with fallbacks, so the window looks at home under
//! Breeze, Adwaita, Yaru and the rest without shipping glyphs of its
//! own. A name no theme has leaves an empty image, which Slint draws as
//! nothing: the label beside it still shows.

use slint::ComponentHandle;

use crate::platform::{self, IconForm};
use crate::{AppWindow, Clipboard, Icons};

/// Where an icon goes once it is found.
type Set = fn(&AppWindow, slint::Image);

/// An action or chrome glyph: the monochrome form first, which the
/// window tints.
const SYMBOLIC: IconForm = IconForm::Symbolic;

/// The sidebar's icons and the action glyphs the panes share: each in
/// the form wanted first, under the names a theme may have it by, with
/// where it goes.
const ICONS: &[(IconForm, &[&str], Set)] = &[
    // CtrlAssist's own icon, the tray's too: in Breeze one pad in color
    // and symbolic, where the other two names' forms differ.
    (
        SYMBOLIC,
        &["applications-games", "input-gaming", "input-gamepad"],
        |app, icon| app.set_pads_icon(icon),
    ),
    (
        SYMBOLIC,
        &["view-list-details", "document-properties", "text-x-generic"],
        |app, icon| app.set_profiles_icon(icon),
    ),
    (
        SYMBOLIC,
        &["configure", "settings-configure", "preferences-system"],
        |app, icon| app.set_settings_icon(icon),
    ),
    (
        SYMBOLIC,
        &["help-about", "dialog-information"],
        |app, icon| app.set_about_icon(icon),
    ),
    // In color, for the About pane's header: the icon the desktop entry
    // and the tray carry.
    (
        IconForm::Color,
        &["applications-games", "input-gaming"],
        |app, icon| app.set_app_logo(icon),
    ),
    (SYMBOLIC, &["document-edit", "edit"], |app, icon| {
        app.global::<Icons>().set_edit(icon);
    }),
    (
        SYMBOLIC,
        &["document-open-folder", "folder-open"],
        |app, icon| app.global::<Icons>().set_folder_open(icon),
    ),
    // The same icon the tray would use for the same action.
    (SYMBOLIC, &["view-refresh"], |app, icon| {
        app.global::<Icons>().set_reload(icon);
    }),
    (SYMBOLIC, &["edit-copy"], |app, icon| {
        app.global::<Icons>().set_copy(icon);
    }),
    (SYMBOLIC, &["edit-delete"], |app, icon| {
        app.global::<Icons>().set_delete(icon);
    }),
    // The name KDE's own help button uses first.
    (
        SYMBOLIC,
        &["help-contextual", "documentinfo", "dialog-information"],
        |app, icon| app.global::<Icons>().set_info(icon),
    ),
    (
        SYMBOLIC,
        &[
            "open-link",
            "external-link",
            "emblem-symbolic-link",
            "internet-web-browser",
            "applications-internet",
        ],
        |app, icon| app.global::<Icons>().set_open_link(icon),
    ),
    (
        SYMBOLIC,
        &["applications-games", "input-gaming", "input-gamepad"],
        |app, icon| app.global::<Icons>().set_gamepad(icon),
    ),
    (
        SYMBOLIC,
        &["edit-reset", "edit-undo", "view-refresh"],
        |app, icon| app.global::<Icons>().set_reset(icon),
    ),
    (SYMBOLIC, &["media-playback-start"], |app, icon| {
        app.global::<Icons>().set_start(icon);
    }),
    (SYMBOLIC, &["media-playback-stop"], |app, icon| {
        app.global::<Icons>().set_stop(icon);
    }),
    (SYMBOLIC, &["media-playback-pause"], |app, icon| {
        app.global::<Icons>().set_pause(icon);
    }),
    (
        SYMBOLIC,
        &[
            "notifications",
            "preferences-desktop-notification-bell",
            "audio-volume-high",
        ],
        |app, icon| app.global::<Icons>().set_identify(icon),
    ),
    (
        SYMBOLIC,
        &["go-previous", "draw-arrow-back"],
        |app, icon| app.global::<Icons>().set_back(icon),
    ),
    // A profile's tile. Breeze's names and no other's: a theme without
    // them leaves the tile bare.
    (SYMBOLIC, &["kr_combine"], |app, icon| {
        app.global::<Icons>().set_join(icon);
    }),
    (SYMBOLIC, &["split"], |app, icon| {
        app.global::<Icons>().set_split(icon);
    }),
    (SYMBOLIC, &["view-private", "actor"], |app, icon| {
        app.global::<Icons>().set_relay(icon);
    }),
    (SYMBOLIC, &["view-list-text"], |app, icon| {
        app.global::<Icons>().set_written(icon);
    }),
    (SYMBOLIC, &["edit-copy"], |app, icon| {
        app.global::<Clipboard>().set_copy_icon(icon);
    }),
];

/// Looks for each of the window's icons and puts it on the window: now
/// on a desktop, whose themes are files, and when it comes in a
/// browser. Nothing is set where no theme has an icon, or what it has
/// can't be loaded.
pub(crate) fn load(app: &AppWindow) {
    for &(form, names, set) in ICONS {
        let weak = app.as_weak();
        platform::with_icon(names, form, move |found| {
            if let (Some(app), Some(found)) = (weak.upgrade(), found) {
                set(&app, found.image);
            }
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Whatever themes the machine has, each icon has somewhere to go.
    #[test]
    fn every_icon_found_is_put_where_the_window_shows_it() {
        i_slint_backend_testing::init_no_event_loop();
        let app = AppWindow::new().unwrap();
        let svg = b"<svg xmlns=\"http://www.w3.org/2000/svg\" viewBox=\"0 0 7 7\"/>";
        let icon = slint::Image::load_from_svg_data(svg).unwrap();
        for &(_, names, set) in ICONS {
            assert!(!names.is_empty());
            set(&app, icon.clone());
        }
        let icons = app.global::<Icons>();
        for shown in [
            app.get_pads_icon(),
            app.get_profiles_icon(),
            app.get_settings_icon(),
            app.get_about_icon(),
            app.get_app_logo(),
            icons.get_edit(),
            icons.get_folder_open(),
            icons.get_reload(),
            icons.get_copy(),
            icons.get_delete(),
            icons.get_info(),
            icons.get_open_link(),
            icons.get_gamepad(),
            icons.get_reset(),
            icons.get_start(),
            icons.get_stop(),
            icons.get_pause(),
            icons.get_identify(),
            icons.get_back(),
            icons.get_join(),
            icons.get_split(),
            icons.get_relay(),
            icons.get_written(),
            app.global::<Clipboard>().get_copy_icon(),
        ] {
            assert_eq!(shown.size().width, 7);
        }
    }
}
