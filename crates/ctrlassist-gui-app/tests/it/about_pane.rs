//! The About pane: its rows from what the window shows, and the pane
//! itself in the window.

use ctrlassist::Hiding;
use ctrlassist_gui::about::{Parts, refresh, rows};
use ctrlassist_gui::state::{Presence, Snapshot};
use ctrlassist_gui::{AboutComponentRow, AppWindow, Pane, ServiceHealth};
use ctrlassist_protocol::VERSION;

use crate::support::{daemon_state, find_by_accessible_id};

fn row<'a>(rows: &'a [AboutComponentRow], name: &str) -> &'a AboutComponentRow {
    rows.iter()
        .find(|row| row.name == name)
        .expect("the part has a row")
}

#[test]
fn with_nothing_running_every_part_but_the_window_is_absent() {
    let rows = rows(&Parts::default());
    let names: Vec<&str> = rows.iter().map(|row| row.name.as_str()).collect();
    assert_eq!(names, ["daemon", "hider", "tray", "gui", "cli"]);
    let daemon = row(&rows, "daemon");
    assert_eq!(daemon.health, ServiceHealth::Offline);
    assert_eq!((daemon.chip.as_str(), daemon.online), ("offline", false));
    assert_eq!(daemon.bus_address, "(ctrlassist/alive/daemon)");
    // Each part that is somewhere says where: the tray on the session
    // as the daemon is. Where the hiding service is, only the daemon
    // can say, and there is none.
    assert_eq!(
        row(&rows, "tray").bus_address,
        "(ctrlassist/alive/client/tray/**)"
    );
    assert_eq!(row(&rows, "hider").bus_address, "");
    assert_eq!(row(&rows, "cli").bus_address, "");
    // A folder button only for a part with files of the user's.
    let files: Vec<bool> = rows.iter().map(|row| row.files).collect();
    assert_eq!(files, [true, false, true, true, false]);
    assert_eq!(daemon.config_path, "");
    // Only the daemon can say how the hiding service is.
    assert_eq!(row(&rows, "hider").chip, "unknown");
    assert_eq!(row(&rows, "tray").chip, "unknown");
    let window = row(&rows, "gui");
    assert_eq!(window.health, ServiceHealth::Ok);
    assert_eq!(window.chip.as_str(), format!("v{VERSION}"));
    assert!(
        window.config_path.ends_with("/gui.toml"),
        "{}",
        window.config_path
    );
    let cli = row(&rows, "cli");
    assert_eq!(
        (cli.chip.as_str(), cli.health),
        ("not found", ServiceHealth::Offline)
    );
}

#[test]
fn a_running_daemon_says_its_version_its_files_and_how_pads_are_hidden() {
    let parts = Parts {
        daemon: ServiceHealth::Ok,
        daemon_version: VERSION.to_string(),
        daemon_config: "/home/someone/.config/ctrlassist".to_string(),
        daemon_realtime: true,
        hider: ServiceHealth::Ok,
        hider_version: VERSION.to_string(),
        hider_socket: "/run/ctrlassist/hider.sock".to_string(),
        tray: ServiceHealth::Ok,
        tray_version: VERSION.to_string(),
        tray_config: String::new(),
        cli_version: VERSION.to_string(),
    };
    let all = rows(&parts);
    let daemon = row(&all, "daemon");
    assert_eq!(daemon.chip.as_str(), format!("v{VERSION}"));
    assert_eq!(daemon.tip, "Same version as this window");
    assert_eq!(daemon.config_path, "/home/someone/.config/ctrlassist");
    assert!(!daemon.tip.contains("real-time"));
    assert_eq!(daemon.description, "Pads, setups and profiles.");
    assert_eq!(row(&all, "hider").chip.as_str(), format!("v{VERSION}"));
    assert_eq!(row(&all, "hider").friendly_name, "Hiding");
    // The hiding service is where the daemon says it reaches it.
    assert_eq!(
        row(&all, "hider").bus_address,
        "(/run/ctrlassist/hider.sock)"
    );
    assert_eq!(row(&all, "gui").friendly_name, "GUI");
    // Hiding through the service, its version not passed on.
    let unsaid = rows(&Parts {
        hider_version: String::new(),
        hider_socket: String::new(),
        ..parts.clone()
    });
    assert_eq!(row(&unsaid, "hider").chip, "—");
    assert_eq!(row(&unsaid, "hider").tip, "Version not read yet");
    assert_eq!(row(&all, "tray").chip.as_str(), format!("v{VERSION}"));
    assert_eq!(row(&all, "cli").health, ServiceHealth::Ok);

    // Its version not read yet: there, with nothing against it.
    let unread = rows(&Parts {
        daemon_version: String::new(),
        ..parts.clone()
    });
    assert_eq!(row(&unread, "daemon").chip, "—");
    assert!(row(&unread, "daemon").online);
    // The tray's likewise, between its start and its version's check.
    let unread = rows(&Parts {
        tray_version: String::new(),
        ..parts.clone()
    });
    let tray = row(&unread, "tray");
    assert_eq!(tray.chip, "—");
    assert_eq!(tray.tip, "Version not read yet");
    assert!(tray.online);

    // The daemon just started and still looking for the hiding service:
    // said so plainly, in the neutral health, and not as absent.
    let looking = rows(&Parts {
        hider: ServiceHealth::Looking,
        hider_version: String::new(),
        hider_socket: String::new(),
        ..parts.clone()
    });
    let hider = row(&looking, "hider");
    assert_eq!(hider.health, ServiceHealth::Looking);
    assert_eq!(hider.chip, "looking…");
    assert!(hider.tip.contains("still looking for the hiding service"));
    assert!(!hider.tip.contains("only grabbed"));

    // A daemon this window hasn't found yet: neither it nor what only
    // it can say of is said to be absent, and nothing is said of the
    // scheduling of a daemon that may not be there.
    let unfound = rows(&Parts {
        daemon: ServiceHealth::Looking,
        daemon_version: String::new(),
        daemon_realtime: false,
        hider: ServiceHealth::Looking,
        hider_version: String::new(),
        hider_socket: String::new(),
        tray: ServiceHealth::Looking,
        tray_version: String::new(),
        ..parts.clone()
    });
    for name in ["daemon", "hider", "tray"] {
        let part = row(&unfound, name);
        assert_eq!(part.health, ServiceHealth::Looking, "{name}");
        assert_eq!(part.chip, "looking…", "{name}");
        assert_eq!(part.version, "", "{name}");
    }
    assert_eq!(row(&unfound, "daemon").tip, "Being looked for");
    assert_eq!(row(&unfound, "tray").tip, "Being looked for");
    assert_eq!(
        row(&unfound, "hider").tip,
        "Only the daemon can say, and it is still being looked for"
    );
    // A daemon found at its socket with no tray on it, before the
    // window has the daemon's state: the tray isn't running.
    let no_tray = rows(&Parts {
        daemon: ServiceHealth::Looking,
        tray: ServiceHealth::Offline,
        tray_version: String::new(),
        ..parts.clone()
    });
    assert_eq!(row(&no_tray, "tray").chip, "offline");
    assert_eq!(row(&no_tray, "tray").tip, "Not running");

    // Pads only grabbed, no real-time scheduling, another install's
    // command on PATH, and a daemon this window can't talk to.
    let worse = rows(&Parts {
        daemon: ServiceHealth::Incompatible,
        daemon_version: "99.0.0".to_string(),
        daemon_realtime: false,
        hider: ServiceHealth::Offline,
        tray: ServiceHealth::Offline,
        tray_version: String::new(),
        cli_version: "99.0.0".to_string(),
        ..parts
    });
    assert!(row(&worse, "daemon").tip.contains("can't talk"));
    assert!(row(&worse, "daemon").tip.contains("real-time"));
    assert_eq!(row(&worse, "hider").chip, "offline");
    assert_eq!(row(&worse, "tray").chip, "offline");
    assert!(row(&worse, "hider").tip.contains("only grabbed"));
    let cli = row(&worse, "cli");
    assert_eq!(cli.health, ServiceHealth::Incompatible);
    assert!(cli.tip.starts_with("From a different install: 99.0.0"));
}

#[test]
fn the_pane_shows_the_rows_the_window_holds() {
    i_slint_backend_testing::init_no_event_loop();
    let app = AppWindow::new().expect("the window builds on the testing backend");
    refresh(&app);
    // Not shown: a shown window's tree leaves out what its scroll view
    // clips, and the notices link is at the pane's foot.
    app.set_active_pane(Pane::About);
    for id in [
        "about-brand-link",
        "about-version-chip",
        "about-issue-button",
        "about-diagnostics-button",
        "about-notices-button",
        "about-help-components",
    ] {
        assert!(find_by_accessible_id(&app, id).is_some(), "{id}");
    }
    // A card's "i" fits the band its title has with or without one, so
    // a card with help starts no lower than one without.
    let help = find_by_accessible_id(&app, "about-help-components").unwrap();
    assert!(help.size().height <= 24.0, "{:?}", help.size());
    use slint::Model as _;
    assert_eq!(app.get_about_components().row_count(), 5);

    // A snapshot of the daemon reaches the rows.
    Snapshot {
        presence: Presence::Up,
        version: Some(VERSION.to_string()),
        daemon: ctrlassist::Snapshot {
            hydrated: true,
            daemon: Some(daemon_state(
                Hiding::Service,
                Some(VERSION),
                "/somewhere",
                true,
            )),
            ..ctrlassist::Snapshot::default()
        },
        tray_presence: Presence::Up,
        tray: Some(VERSION.to_string()),
        ..Snapshot::default()
    }
    .show(&app);
    let rows: Vec<AboutComponentRow> = app.get_about_components().iter().collect();
    assert_eq!(row(&rows, "daemon").config_path, "/somewhere");
    assert_eq!(row(&rows, "hider").chip.as_str(), format!("v{VERSION}"));
    assert_eq!(row(&rows, "tray").health, ServiceHealth::Ok);
    assert_eq!(app.get_tray_health(), ServiceHealth::Ok);
}

/// The pane fits a narrow window as it fits a wide one: couch mode's
/// least, a desktop window tiled narrower than its own least (as KDE
/// Plasma tiles one), and the least a desktop declares. The header's
/// column and the notices link go below what they stand beside, a
/// part's address gives up its room first, and nothing is drawn past
/// the window's edge, nor a label past its button.
#[test]
fn the_pane_fits_a_narrow_window() {
    use ctrlassist_gui::Couch;
    use slint::ComponentHandle;

    use crate::support::{overruns, settle};

    i_slint_backend_testing::init_no_event_loop();
    let app = AppWindow::new().expect("the window builds on the testing backend");
    app.set_gui_version(VERSION.into());
    refresh(&app);
    // Every part running, each with its files, so that each row has all
    // it can show.
    Snapshot {
        presence: Presence::Up,
        version: Some(VERSION.to_string()),
        daemon: ctrlassist::Snapshot {
            hydrated: true,
            daemon: Some(daemon_state(
                Hiding::Service,
                Some(VERSION),
                "/home/someone/.config/ctrlassist",
                true,
            )),
            ..ctrlassist::Snapshot::default()
        },
        tray_presence: Presence::Up,
        tray: Some(VERSION.to_string()),
        tray_config: "/home/someone/.config/ctrlassist/tray.toml".to_string(),
        ..Snapshot::default()
    }
    .show(&app);
    app.set_active_pane(Pane::About);
    app.show().expect("the testing backend shows a window");
    for (couch, width) in [(true, 480.0), (false, 587.0), (false, 720.0)] {
        app.global::<Couch>().set_active(couch);
        // Tall enough that nothing scrolls out of the tree.
        app.window()
            .set_size(slint::LogicalSize::new(width, 1600.0));
        settle();
        assert_eq!(
            overruns(&app, width),
            Vec::<String>::new(),
            "couch {couch} at {width}"
        );
    }
}

/// A Copy the clipboard refuses says so, naming what wasn't copied. The
/// clipboard itself isn't driven here: it is the desktop's own.
#[test]
fn a_failed_copy_says_what_wasn_t_copied_and_why() {
    use ctrlassist_gui::about::copy_failed;
    assert_eq!(
        copy_failed("Pad ID", "no data-control protocol"),
        "Couldn't copy Pad ID: no data-control protocol"
    );
    assert_eq!(copy_failed("", "no seat"), "Couldn't copy: no seat");

    use ctrlassist_gui::about::copy_said;
    assert_eq!(copy_said("Pad ID", &Ok(())), "Copied Pad ID.");
    assert_eq!(copy_said("", &Ok(())), "Copied to clipboard.");
    assert_eq!(
        copy_said("Pad ID", &Err("no seat".to_string())),
        copy_failed("Pad ID", "no seat")
    );
}

/// Each change the window shows makes About's rows again in the model
/// Slint already has, so the Config buttons in them stay.
#[test]
fn the_rows_are_made_again_in_place() {
    use slint::Model as _;
    i_slint_backend_testing::init_no_event_loop();
    let app = AppWindow::new().expect("the window builds on the testing backend");
    refresh(&app);
    let before = app.get_about_components();
    Snapshot {
        presence: Presence::Up,
        daemon: ctrlassist::Snapshot {
            daemon: Some(daemon_state(Hiding::Looking, None, "/somewhere", false)),
            ..ctrlassist::Snapshot::default()
        },
        ..Snapshot::default()
    }
    .show(&app);
    assert!(app.get_about_components() == before);
    assert_eq!(
        before.row_data(0).map(|row| row.config_path),
        Some("/somewhere".into())
    );
}

/// A click on a chip that has only a tip gives it no focus, and so it
/// reports none: the keys go on from the stop that has it, in its
/// column.
#[test]
fn a_click_on_a_chip_that_only_has_a_tip_leaves_the_keys_where_they_were() {
    use ctrlassist_gui::Nav;
    use i_slint_backend_testing::ElementHandle;
    use slint::ComponentHandle;
    use slint::platform::{PointerEventButton, WindowEvent};

    use crate::support::settle;

    i_slint_backend_testing::init_no_event_loop();
    let app = AppWindow::new().expect("the window builds on the testing backend");
    refresh(&app);
    app.set_active_pane(Pane::About);
    // Tall enough that the parts' rows are in view.
    app.window()
        .set_size(slint::LogicalSize::new(1000.0, 1600.0));
    app.show().expect("the testing backend shows a window");
    app.invoke_focus_active_sidebar_item();
    settle();
    let nav = app.global::<Nav>();
    assert_eq!(nav.get_focus_id(), "sidebar-about");
    assert_eq!(nav.get_column(), 0);

    // The window's own row says its version on a chip with a tip.
    let chip = ElementHandle::find_by_accessible_label(&app, &format!("v{VERSION}"))
        .next()
        .expect("the window's row has a chip");
    let (at, size) = (chip.absolute_position(), chip.size());
    let position = slint::LogicalPosition::new(at.x + size.width / 2.0, at.y + size.height / 2.0);
    let button = PointerEventButton::Left;
    app.window()
        .dispatch_event(WindowEvent::PointerPressed { position, button });
    app.window()
        .dispatch_event(WindowEvent::PointerReleased { position, button });
    settle();
    assert_eq!(nav.get_focus_id(), "sidebar-about");
    assert_eq!(nav.get_column(), 0);
}
