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

/// Finds the first of `names` a theme has, in `form` first, and has
/// `set` put it on the window: now on a desktop, whose themes are
/// files, and when it comes in a browser. Nothing is set where no
/// theme has any, or what it has can't be loaded.
fn find(app: &AppWindow, form: IconForm, names: &[&str], set: Set) {
    let weak = app.as_weak();
    platform::with_icon(names, form, move |found| {
        if let (Some(app), Some(found)) = (weak.upgrade(), found) {
            set(&app, found.image);
        }
    });
}

/// Loads the sidebar's icons and the action glyphs the panes share.
pub(crate) fn load(app: &AppWindow) {
    use IconForm::{Color, Symbolic};
    // CtrlAssist's own icon, the tray's too: in Breeze one pad in color
    // and symbolic, where the other two names' forms differ.
    find(
        app,
        Symbolic,
        &["applications-games", "input-gaming", "input-gamepad"],
        AppWindow::set_pads_icon,
    );
    find(
        app,
        Symbolic,
        &["view-list-details", "document-properties", "text-x-generic"],
        AppWindow::set_profiles_icon,
    );
    find(
        app,
        Symbolic,
        &["configure", "settings-configure", "preferences-system"],
        AppWindow::set_settings_icon,
    );
    find(
        app,
        Symbolic,
        &["help-about", "dialog-information"],
        AppWindow::set_about_icon,
    );

    // In color, for the About pane's header: the icon the desktop entry
    // and the tray carry.
    find(
        app,
        Color,
        &["applications-games", "input-gaming"],
        AppWindow::set_app_logo,
    );

    find(app, Symbolic, &["document-edit", "edit"], |app, icon| {
        app.global::<Icons>().set_edit(icon);
    });
    find(
        app,
        Symbolic,
        &["document-open-folder", "folder-open"],
        |app, icon| app.global::<Icons>().set_folder_open(icon),
    );
    // The same icon the tray would use for the same action.
    find(app, Symbolic, &["view-refresh"], |app, icon| {
        app.global::<Icons>().set_reload(icon);
    });
    find(app, Symbolic, &["edit-copy"], |app, icon| {
        app.global::<Icons>().set_copy(icon);
    });
    find(app, Symbolic, &["edit-delete"], |app, icon| {
        app.global::<Icons>().set_delete(icon);
    });
    // The name KDE's own help button uses first.
    find(
        app,
        Symbolic,
        &["help-contextual", "documentinfo", "dialog-information"],
        |app, icon| app.global::<Icons>().set_info(icon),
    );
    find(
        app,
        Symbolic,
        &[
            "open-link",
            "external-link",
            "emblem-symbolic-link",
            "internet-web-browser",
            "applications-internet",
        ],
        |app, icon| app.global::<Icons>().set_open_link(icon),
    );
    find(
        app,
        Symbolic,
        &["applications-games", "input-gaming", "input-gamepad"],
        |app, icon| app.global::<Icons>().set_gamepad(icon),
    );
    find(
        app,
        Symbolic,
        &["edit-reset", "edit-undo", "view-refresh"],
        |app, icon| app.global::<Icons>().set_reset(icon),
    );
    find(app, Symbolic, &["media-playback-start"], |app, icon| {
        app.global::<Icons>().set_start(icon);
    });
    find(app, Symbolic, &["media-playback-stop"], |app, icon| {
        app.global::<Icons>().set_stop(icon);
    });
    find(app, Symbolic, &["media-playback-pause"], |app, icon| {
        app.global::<Icons>().set_pause(icon);
    });
    find(
        app,
        Symbolic,
        &[
            "notifications",
            "preferences-desktop-notification-bell",
            "audio-volume-high",
        ],
        |app, icon| app.global::<Icons>().set_identify(icon),
    );
    find(
        app,
        Symbolic,
        &["go-previous", "draw-arrow-back"],
        |app, icon| app.global::<Icons>().set_back(icon),
    );
    // A profile's tile. Breeze's names and no other's: a theme without
    // them leaves the tile bare.
    find(app, Symbolic, &["kr_combine"], |app, icon| {
        app.global::<Icons>().set_join(icon);
    });
    find(app, Symbolic, &["split"], |app, icon| {
        app.global::<Icons>().set_split(icon);
    });
    find(app, Symbolic, &["view-private", "actor"], |app, icon| {
        app.global::<Icons>().set_relay(icon);
    });
    find(app, Symbolic, &["view-list-text"], |app, icon| {
        app.global::<Icons>().set_written(icon);
    });
    find(app, Symbolic, &["edit-copy"], |app, icon| {
        app.global::<Clipboard>().set_copy_icon(icon);
    });
}
