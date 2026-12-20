# Started by the bus

## Goal

Opening the settings window brings up the daemon and the tray where neither is running, in every channel, and the Flatpak gains a start at login. Today the Flatpak's desktop icon opens a window with nothing behind it: a Flatpak exports no systemd unit, so its daemon and tray are started by hand, in a terminal each, which is not something to ask of the people the Flatpak is for. Seen by the maintainer on 2026-12-20, from a bundle installed on the development machine: the window opened, the journal had its entries, and nothing else had been started.

## What it does

- **The session bus starts the daemon and the tray, by name,** as it already starts the window. Each takes a name under the app ID, `io.github.ctrlassist.CtrlAssist.Daemon` and `io.github.ctrlassist.CtrlAssist.Tray`, and each has a bus service file. A package's file names the user unit (`SystemdService=`), so there the bus starts the unit, with its restart and its journal; the Flatpak's names the command, and the bus runs it as a transient service, as it was seen to run the window.
- **A client that finds no daemon asks the bus for one,** silently: the window, the tray, and the command for a verb that acts. A verb that only reads, such as `status`, says there is no daemon and starts none. The daemon takes its name only once its socket listens, so the bus's answer is the moment to connect, and nothing polls or waits on a clock.
- **The window asks for the tray once, as it opens,** where the daemon says there is none.
- **In the Flatpak the window's Settings has "Start at login",** which asks the Background portal to start the tray at login; the tray then finds no daemon and asks the bus for it.

## Decisions

Asked of the maintainer on 2026-12-20, in three rounds, each with what was set aside.

- **The daemon is started without asking.** Set aside: a button in the window's empty state, which is one more click on every first launch. So a daemon stopped on purpose comes back when a client opens; `systemctl --user mask ctrlassist-daemon.service` is how a package's user keeps it down, and the guide says so.
- **In every channel, not the Flatpak alone.** One rule everywhere, as [the architecture](../architecture.md#in-a-flatpak) prefers to a branch only a sandbox takes. Set aside: a service file only the manifest installs, which would leave the daemon taking a name for nobody in a package, or branching on the sandbox.
- **The window starts the tray too.** The complaint was that the icon starts neither. Set aside: leaving the tray to the start at login alone, which leaves it missing until the next login.
- **"Quit tray" lasts until a window next opens,** the daemon's rule. Nothing is remembered, so nothing goes stale. Set aside: a marker for the session, and a "Show the tray" setting. It follows that a client asks once, as it starts, and not each time it sees the tray gone: quitting the tray with the window open would otherwise bring it straight back.
- **"Start at login" is shown only where no unit does it,** which today is the Flatpak. A package's user units are enabled for every user; a second control over the same thing would disagree with `systemctl`. Where the window is in a sandbox is read as the daemon reads it, from `/.flatpak-info`.
- **The Flatpak is for desktop sessions, tried on the development machine.** A Steam Deck's Gaming Mode stays open in [the concern](../concerns/flatpak-untried.md), with no tray and no autostart entries to go by.
- **Only a verb that acts starts the daemon:** `start`, `update`, `select`, `tui` and the like. `status`, `pads`, `setups` and `identities` say there is none, so a script can ask whether the daemon is up without bringing it up. Set aside: every verb, and the command never.
- **No restart for the Flatpak.** A transient service the bus starts isn't restarted when it fails; the next client to open asks again. Set aside: the tray asking again as it sees the daemon go, which would start a daemon that dies at its start in a loop; and a verb that prints the user units. A supervisor of the project's own would need a delay between tries, which is a new timeout. The guide's user units remain the answer for someone who wants a restart.
- **The tray is started where no StatusNotifier host is, too.** It already runs without one, for its notifications and the window's switches, and registers its icon if a host appears. Set aside: asking the bus for a watcher first.
- **One pull request,** held until the portal's finding and the bundle's run are in. Set aside: activation first and the start at login after.

Chosen as this was written, for the maintainer to keep or change:

- **Bus activation over the Flatpak portal's `Spawn`,** which needs no name but has nothing to hold a second daemon off, no unit, and no documented word on how long what it starts outlives its caller.
- **The tray's new name is for activation alone.** Its icon stays registered under the connection's own name, which is what [the architecture](../architecture.md#in-a-flatpak) records and a Plasma 6 panel was seen to draw. That record's reason, that a sandbox may own only names under its app's, is why this name is under the app ID. The architecture's line that the tray owns no well-known name is rewritten.
- **The daemon and the tray run without a session bus,** as now: a daemon started by lingering or over SSH has none. Not reaching the bus is logged once and is no error.
- **`zbus` directly, not a portal crate,** for the one portal call: the workspace has `zbus` already.

## Steps

Each is a commit or a few, with how it is checked.

1. **The daemon takes its name,** after its socket listens, and gives it up as it stops; with no bus it runs as before. A second daemon finds the name taken: what it does today on finding the socket taken is read first, and the two are made one refusal. Checked by tests on a bus of their own, as the window's are.
2. **The daemon's bus service file,** in `packaging/systemd/`, installed by the packages, the Nix package and the manifest, which drops the `SystemdService=` line and rewrites the path as it does for the window's. Checked by `just package-test` and a VM check: the unit stopped, `ctrlassist status` run, the unit active again and the command answered.
3. **A client asks the bus where it finds no socket,** in one place the window, the tray and the command share, and logs that it did: the window says nothing today of finding no daemon. The command asks only for a verb that acts. Checked by tests with a stand-in owner of the name, and by the VM check above.
4. **The tray takes its name and has its service file;** the window asks for it once as it opens. Checked as the daemon's is, and in the VM check: the tray's unit stopped, the window opened, the unit active.
5. **What the Background portal does on Plasma, observed and written down** before anything is built on it: whether it asks the person, what file it writes and with what command, what it answers a second request, how the switch can know its own state when the autostart file is outside the sandbox, and whether an instance with no window is reported or killed. A finding, so the work stops here for the maintainer's review.
6. **"Start at login" in the Flatpak's window,** as the finding allows. `just i18n-extract`, both templates committed.
7. **The bundle installed and gone through on the development machine:** the icon clicked with nothing running, the daemon and the tray up, a profile started, the tray quit and brought back by the window, the switch set and a login. What was seen goes into the architecture and the concern.
8. **The docs, and the plan retired:** the architecture's Flatpak section and its line on the tray's name; the guide's Flatpak page, which loses "Starting it" as a chore and keeps what the Flatpak lacks; troubleshooting, for `mask`; `packaging/README.md`; [the idea](../ideas/flatpak-start-at-login.md), cut to what remains, a restart and Gaming Mode.

## What the Background portal does on Plasma

Asked on 2026-12-20 from inside the installed bundle's sandbox, with `gdbus` and the session bus watched from outside: NixOS, Plasma 6 on Wayland, xdg-desktop-portal-kde 6.8.4. `RequestBackground` with `autostart` true and the command line `ctrlassist service tray`.

- **It was granted at once,** `background` and `autostart` both true, and the portal's permission store then held `background: yes` for the app. Plasma showed the maintainer nothing: no dialog and no notification.
- **It wrote `~/.config/autostart/io.github.ctrlassist.CtrlAssist.desktop`,** with `Exec=flatpak run --command=ctrlassist io.github.ctrlassist.CtrlAssist service tray`: the command line as given, the three words whole. One file for the app, named by its ID, so one command and no second entry.
- **Asked again the same, it answered the same** and left the file as it was.
- **Asked with `autostart` false, it removed the file** and answered `autostart` false, `background` still true.
- **There is nothing to ask the state of.** A request sets what it asks for, so the only way to learn whether the entry is there is to write or remove it. The file is outside the sandbox, and the person can remove it in System Settings.
- **Nothing was said of, or done to, the instances with no window,** the daemon and the tray, in the time they ran, before the permission was there or after.

Not seen: a login, so whether Plasma runs the entry, and as what unit; any other desktop.

**What was decided of it,** asked of the maintainer the same day. The switch keeps its own setting, in the window's preferences, and the window asks the portal for what the setting says each time it is changed and each time the window opens: the setting is then what is true, and an entry removed elsewhere comes back at the next open while the switch is on. Set aside: asking only on a change, and two buttons that show no state. It is on until turned off, as a package's units are enabled for every user, so the first open of the window writes the entry; set aside: off, which the recommendation was. It is in the Settings pane, beside the tray's settings, and only in the Flatpak. The one command is the tray, which asks the bus for the daemon.

## State

Written 2026-12-20. The daemon takes its name, and every channel installs its bus service file: in a virtual machine the bus started the stopped unit and the command answered at once. The window, the tray and the terminal interface ask the bus for a daemon once as they start, and the command for a verb that acts: in the virtual machine `reload` brought a stopped unit up and `status` and `pads` left it down. The Flatpak's copy of the service file is written and not yet built or run. The tray takes its name and has its service file in every channel, and the window asks the bus for it once as it opens: in the window's virtual machine check, opening the window where no tray ran brought the tray's unit up. The bundle was run by the maintainer: the icon brought both up. A later bundle, with the PulseAudio socket and the hiding service's directory, played every tone and hid the pads through the host's service. The Background portal was asked on Plasma and what it did is written above. The finding was reviewed, and "Start at login" is built: a switch in the Flatpak's Settings, kept in the window's preferences and asked of the portal at each change and each open. Seen from a bundle: the switch wrote and removed the entry, and at a login Plasma ran it. That login left two trays, which was fixed; at the next login, from a bundle built since and with the package's user units masked, the entry's tray came up alone, took its name, asked the bus for the daemon, which found the host's hiding service, and the panel had one icon, the window never opened. Next: the docs and the plan's retirement.

## Deviations

- **The name is taken only by a daemon on the user's own socket,** which the plan didn't say. A daemon told to listen elsewhere, as every test's is, isn't the one a client asking the bus would then connect to, and would otherwise take the name on the session bus of whoever runs the tests.
- **No refusal was added for a second daemon.** One on the same socket is already refused as it opens the socket, before it reaches for the name. Where the name is held all the same, as by a package's daemon beside the Flatpak's, which have a socket each, the second says so in its log and runs without it: refusing there would make the two fail differently from how they already collide over the pads.
- **After asking, a client reads who holds the name, and doesn't go by the bus's answer to the start.** The reference bus refuses to start a name it has no service file for even where a daemon holds it, seen in a test on a bus of its own.
- **A client asks only where nothing serves the socket, and only for the user's own socket.** A daemon can run without the name, as one started where no bus was; asking then would have the bus start a second beside it, which the socket refuses, and a package's unit would restart that for as long as it failed.
- **The terminal interface asks too,** as the window does, once as it starts; its crate now depends on the daemon's, where the asking is, as the window's and the tray's already did for the logging.
- **What the window, the tray and the terminal interface do with no daemon has no test of its own:** each is a few lines that wait for the client's answer and call the one function, which is tested. The command's is in the daemon's VM check. Opening the window with the unit stopped is for the bundle's run and a package's.
- **The tray takes its name once it is up, and only on the user's own socket,** by the code the daemon takes its own with. A second tray finds the name held, says so, and runs without it, as two trays run today.
- **The window asks for the tray after it has asked for the daemon,** in one task: the tray's answer of "none" can come from there being no daemon, and a tray that was up and waiting for one holds its name, so the bus starts no second.
- **The NixOS module's `tray = false` still means only that no tray starts with the session:** the window starts one all the same, as it does for a package's user who disabled the unit. Its description is to say so with the docs.
- **The bundle was run before the portal was looked at,** by the maintainer, on 2026-12-20: the icon clicked with nothing running brought the daemon and then the tray up, each by the bus and each taking its name, and a profile of two DualSense pads ran. It also showed that a tone couldn't be played from the sandbox, to a DualSense on USB or into a virtual pad's sink: the daemon plays it through PipeWire's PulseAudio server, whose socket the manifest never asked for. The manifest asks for it now, not yet seen to work from a bundle built since. A free DualSense on USB was also reported not to blink, which the journal says nothing of: a raw node that can't be opened is passed over silently. Not looked into yet.
- **The manifest shares the hiding service's directory,** which the plan didn't cover and the maintainer asked for once it was seen to work: on 2026-12-20 the Flatpak's daemon, shown the build tree's service by an override, was admitted and hid a profile's pads, and then a bundle built with the permission found the installed service as its socket was started and did the same. With the PulseAudio socket and the pads hidden, every pad and the virtual pad buzzed, blinked and beeped. Where the host has no service nothing changes.
- **The portal is asked through `ashpd`, not `zbus` directly:** the workspace had it already, for the accent color, which the plan was written without knowing. Its `background` feature adds no crate.
- **A `gui.toml` from before the key is set aside,** to `gui.toml.edited`, and the window opens with its defaults: `start_at_login` is a plain, required key, as new keys are, so a file without it doesn't parse. A person who had set couch mode sets it once more.
- **With the switch off the window asks too, as it opens,** which removes an entry left behind, so the setting is what is true in both directions.
- **What the switch does has one test, of where it is offered,** and the preference's keeping has its own. Asking the portal has none: it answers only an app in a sandbox. It is for the bundle's run.
- **A second tray ends, where the plan had it run without the name.** Seen at the maintainer's login on 2026-12-20, with the switch on: Plasma ran the autostart entry, as `app-io.github.ctrlassist.CtrlAssist@autostart.service`, and its tray came up beside the one the bus had started before the logout, which had outlived the session since the user lingers. Each registered an icon. The tray now takes its name before anything else and ends where another holds it. A daemon still runs on without the name, its socket having let it.
