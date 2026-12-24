# GUI & Tray

CtrlAssist has two faces on a desktop. The **GUI** shows every controller and every profile, and is where a profile is made and changed. The **tray** is for the everyday: start, stop, hand over, and see what is running. Both only show what the daemon reports and pass on what you ask, so closing either changes nothing that runs.

## The CtrlAssist GUI

Open it from your application menu, or with **Settings** in the tray's menu, or a left click on the tray's icon. A second launch brings the open window to the front.

A sidebar on the left has the GUI's pages. Under them, each profile that is running has a line of its own, whichever page is open: a green ▶ while it runs, a blue ⏸ while it waits for a controller that left, a red ■ if it failed, and a dim ⟳ in the moment it is starting. Click one to open that profile. Under those, **Reload** has the daemon read its profiles again, and the tray its settings, for when a file was edited outside the GUI. The dots at the bottom say whether the **Daemon**, the **Hiding** service and the **Tray** are running: filled for one that is, hollow for one that isn't, and dotted gray for one the GUI is still looking for, as in the moment it opens. [About](#about) says more of each.

The GUI follows your desktop's light or dark theme and its accent color. An **ⓘ** beside a section's title or at the end of a row explains it. A name too long for its place is cut short with an ellipsis; point at it, or move to it with the keys, and it slides to show the rest. The mouse wheel changes a number only while you're in its field, having clicked into it or pressed OK (Enter) on it; anywhere else the wheel scrolls the page, even with the pointer over a number.

### Pads

![The Pads page, on a controller that a running profile is using](../docs/screenshots/pads_pane.png)

Every controller CtrlAssist knows is listed, the connected ones and those it remembers from before, and under **VIRTUAL** the virtual controllers that exist now. The two lists scroll apart, so a long first never hides the second. Pick one to see it.

- The chips at the top say how it is: **Connected** or **Disconnected**; the name of the running profile that is using it, as **couch**; **Free**; **No access**, for a connected controller you may not open, as one that belongs to another user of the computer, which no profile of yours can use; **Remembered**; or **Virtual**.
- Its **battery** is the icon beside how it is, in the list and under its name here, where the level is said too: `65%`, or `25%, charging` and `100%, full` on a charger. The icon is amber when the battery is low and red when it is all but empty, and gray for a controller that isn't connected. A controller with no battery to report has a controller's icon there. A virtual controller shows what it tells games: the lowest of the batteries behind it, and charging only when every one of them is charging or full. A virtual controller with the **Generic** or **Xbox** identity has no battery to tell of.
- **Identify** buzzes, blinks and beeps the controller so you can tell two apart. On a virtual controller it does so to the controllers behind it, showing where its profile sends each.
- **LIVE** draws the controller as it is held, while a running profile is using it: its sticks, triggers and buttons, and its touchpad and motion sensors if it has them and CtrlAssist reads them. A DualSense or a DualShock 4 is drawn as one, its directional pad high at the left and its two sticks low, with the PS button between them; a DualSense's mute button isn't drawn, as its driver keeps that button to itself to mute the controller's microphone. A [Steam Controller](./steam-controller.md) is drawn as one, with both its trackpads and its four back buttons; a stick or grip a hand rests on without pressing is shaded, where a press is lit. Its quick access button and its triggers' clicks aren't drawn. Any other controller is drawn as an Xbox controller is laid out. On a virtual controller it shows what games are given, drawn as what it presents itself as, which is how to see what a profile makes of two controllers at once. A controller that no running profile is using isn't read, so the group says to start a profile with it. It is only to look at.
- **Visibility** says whether games can see this controller beside a virtual one: **Hidden**, **Grabbed** or **Visible**. The profile that is running with it decides, but for a [Steam Controller](./steam-controller.md#visibility), which is never **Visible** while a profile uses it; see [Profiles](./profiles.md#visibility).
- **PROFILES** lists every profile that names this controller, the part it plays there, and whether that profile is running. The pencil opens the profile.
- **INFO** has what tells this controller from others, with a button to copy each. A profile names a controller by its **Pad ID**, for this one and no other, or by its **Model**, for any of that kind.
- The trash can in the page's header, **Forget pad**, drops a controller that isn't connected from the list, after asking. It is known again the next time it connects.

![The page with room for a controller's whole detail, the controller drawn as it is held: a stick pushed, a trigger pulled, a finger on the touchpad](../docs/screenshots/pads_pane_live.png)

![The same page on a virtual controller](../docs/screenshots/pads_pane_virtual.png)

A virtual controller is made by a profile while it runs, and games read it in place of the controllers behind it.

### Profiles

![The Profiles page, on a running profile](../docs/screenshots/profiles_pane.png)

Profiles are listed with the running ones first. The **+** at the top makes a new one, and the buttons under a profile's name, beside its mode, rename it, duplicate it, show its file and delete it. **default ✓** is always there and can't be renamed or deleted.

- **STATUS** has **Start** or **Stop**, with a line saying what games see. **Managed** has CtrlAssist start the profile itself whenever its controllers are connected.
- **INPUTS** is who plays which part. A controller that is unplugged, or busy in another running profile, can still be picked. The profile waits for one that is unplugged, and can't start with one another running profile has until that profile lets it go. The pencil shows that controller on the Pads page.
- **OUTPUTS** is the virtual controller, and what it presents itself as to games.
- **PRESET** is how the controllers are combined: the mode, who feels rumble, whose motion a game gets, and how the real controllers are kept from games. For a profile written by hand it reads **PROFILE**.
- **AUDIO**, in a mode of two controllers or in Disguise, is whose speaker plays a game's sound and whose microphone it hears: see [Audio](./audio.md).

What you pick is kept at once, and a profile that is running takes it up at once too, by a restart where it must ([Profiles](./profiles.md#changing-a-running-profile)). A profile changed some other way while it runs, as by a command, goes on as it was, and its page says the profile has changed since it started: **Update…** then says what taking the change up costs, and takes it up when you agree. [Profiles](./profiles.md) says what each choice means.

![A running profile in Toggle mode](../docs/screenshots/profiles_pane_running.png)

A profile in **Toggle** mode adds **Has control** while it runs: who plays now, and a pick to hand over.

A profile written by hand in the [full form](./configuration.md#the-full-form) shows none of these fields: the GUI lists it, starts and stops it, and shows its file.

### Settings

![The Settings page](../docs/screenshots/settings_pane.png)

**NOTIFY ME WHEN** has a switch for each kind of [notification](#notifications), and **Send a test notification** shows one now, whatever the switches say, to see that your desktop shows notifications at all. These are the tray's settings, so the tray has to be running to change them.

**COUCH MODE** is for using this GUI from across the room; see [below](#from-a-remote-or-a-gamepad).

### About

![The About page](../docs/screenshots/about_pane.png)

Each part of CtrlAssist, whether it is running, and the version it runs. A chip that isn't green says that part runs another version than this GUI, usually one left running from before an upgrade: restart it. **Config** opens the folder where a part keeps its files. **Diagnostics** copies a report of the versions, the system, the controllers and the profiles, for a bug report; controller addresses in it are shortened.

### From a remote or a gamepad

The GUI can be driven without a mouse: from a keyboard, or from a TV remote or a gamepad under a TV shell that turns their buttons into keys, as Plasma Bigscreen does. An accent-colored ring marks the control the keys act on. It appears with the first key press and hides again when you use the mouse.

| Key | What it does |
|---|---|
| **↑ ↓** | Move along the sidebar, down a list, or between the rows of a page. The sidebar switches pages as you move, and a list shows the controller or profile under the ring. In a number you've entered with OK, they change it. |
| **← →** | Move along a row, from its control to the buttons beside it, and between the sidebar, the list and the page. |
| **OK** / **Enter** | Activate: press a button, flip a switch, open a choice, start typing in a field or changing a number. |
| **Back** / **Esc** | One level out: close a help bubble, stop editing, leave the page for its list and the list for the sidebar. On the sidebar it returns from a jump you made with a pencil. |
| **Menu** | Help for the row under the ring, the same as its **ⓘ**. |
| **Tab** / **Shift+Tab** | The next or previous control; in couch mode, the next or previous page. |

Under Plasma Bigscreen, a gamepad's D-pad, Cross and Circle are the arrows, OK and Back, Square is Menu, and the shoulder buttons are Tab and Shift+Tab. CtrlAssist itself doesn't read a gamepad to steer its window: a running profile may have hidden the very controller in your hands.

**Numbers.** The ring on a number only marks it: the arrows go on moving, and nothing changes. Press OK, or click into it, to change it: **↑** and **↓** step it, **←** and **→** move the cursor, and typing replaces it. OK keeps what you typed, and Back puts the number back; either way the ring stays on it. Each step is saved as you make it.

**Couch mode.** On a TV across the room the GUI opens maximized and scaled up, and the keys are arranged for a remote: a text field waits for OK before it takes the arrows, as a number does everywhere, Tab and Shift+Tab step between the pages, and Back on the sidebar closes the GUI. It turns on by itself under Plasma Bigscreen. To use it on an ordinary desktop driving a TV, or to keep it off, set **Couch mode** on the Settings page; **Scale** makes everything larger or smaller on top of the display's own scale. It changes this GUI only: not the tray, and not what a profile does.

When the GUI is too narrow for a list and its page side by side, as on a small TV at a large scale or in a window tiled to a narrow part of the screen, the Pads and Profiles pages show one at a time, as a phone does: OK on a controller or a profile opens its page in place of the list, and Back, **←** from the start of a row, or the arrow in place of its picture takes you back to the list.

## The tray

The tray starts with your graphical session. Its icon says what is going on at a glance, by a mark at its corner: a green ▶ while an arrangement runs, a blue ⏸ while one waits for a controller that left, a red ■ if one has failed, and an amber plug when the daemon isn't running or is a version the tray can't talk to. With several running it shows the one that most wants a look: failed before waiting, waiting before starting, which has no mark, and starting before running. With nothing running it is the plain controller. Hovering over it lists what runs: each arrangement with its mode, its controllers, a ● beside the one that has control, and its virtual controller. After them come the profiles that are ready to start, and when nothing runs, how many controllers are connected.

A **left click** on the icon opens the [CtrlAssist GUI](#the-ctrlassist-gui), and a **right click** opens [the menu](#the-menu), as KDE Plasma's tray has them. With GNOME's AppIndicator extension a double click opens the GUI: a single left click opens the menu there, after the moment the desktop waits for a second click.

A **middle click** on the icon starts or stops one profile without opening the menu: the one marked ► in that list. That is the profile you last started or stopped, and scrolling the **mouse wheel** over the icon moves the mark to another. The icon and the menu's icons come from your desktop's icon theme. The menu's are in its flat single-color style where the theme has one, so they follow a light or dark panel; the tray's own icon is the theme's controller in color, with its mark.

![The tray's icon with a profile running, and the tip the desktop shows over it](../docs/screenshots/system_tray_hover.png)

### The menu

![The tray's menu, open on a running profile](../docs/screenshots/system_tray_menu.png)

Profiles come first: each one you have kept, and anything running. **default ✓** is first: CtrlAssist always keeps it, so there is always a profile to fill in, and it can't be deleted or renamed.

- A profile that isn't running offers **Start**. One whose controllers aren't chosen yet says so instead.
- A running one shows its state in brackets and offers **Stop**, and for a toggle, **Has control**: who plays now, and a click to hand over. A controller that isn't connected can't be handed to.
- One that has failed says why. **Stop** clears it.
- Under those are the profile's settings, the same as the GUI's profile page: its controllers, what its virtual controller presents itself as, its mode, who feels rumble, whose motion a game gets, whose speaker and microphone it uses, how many virtual controllers it makes, how the real controllers are hidden, and whether it is managed. A profile written by hand in the full form has no settings here; while it runs its menu lists its controllers.

What you pick is kept at once. While the profile runs it also takes effect at once, by a restart where it must: [Profiles](./profiles.md#changing-a-running-profile) says which changes a game notices. A controller that is unplugged or busy in another arrangement can't be picked. Picking the one the other part has swaps the two, so the player and the helper change places in one click. The controller you pick identifies itself as it is kept, so you can check it is the one you meant. The [Quick Start](../getting-started/quick-start.md) walks through it.

**Pads** lists every controller CtrlAssist knows, connected or remembered, and after them the virtual controllers that exist now. A controller's icon there is its battery, where it reports one, as [in the GUI](#pads).

- **Identify** buzzes a connected controller for a moment, so you can tell two apart. If a game is rumbling it, the buzz takes over briefly.
- A DualSense or a DualShock 4 also blinks its lights, and a DualSense plays two short notes from its speaker. While no profile uses the controller, only a DualSense's small player lights blink and its light bar is left as it is, since a game may have set it.
- **Identify** on a virtual controller does all three to the controllers behind it: a quick check of who is mapped to it, who feels rumble and where its sound goes. Lights follow the **Rumble** choice.
- **Forget** drops a controller that isn't connected from the list.

The line after it, just above **Settings**, says how controllers are being hidden (`service` or `grab`, or `looking for the service…` for a moment after the daemon starts, while it hasn't yet heard from the hiding service) and whether the daemon got real-time scheduling. [How It Works](../reference/how-it-works.md) explains both.

**Settings** opens the [CtrlAssist GUI](#the-ctrlassist-gui), or brings it to the front if it is open. A left click on the tray's icon does the same.

## Notifications

CtrlAssist tells you when:

- an arrangement **started** or **stopped** without your asking for it from the tray: a managed one starting by itself, or one started or stopped from the GUI or the command line. What you start or stop from the tray you can already see there;
- an arrangement **restarted** with a new virtual controller: because a change you picked needed one, or because it was restarted from the GUI or the command line;
- an arrangement is **held** because a controller disconnected, and when it is **running again**;
- an arrangement **failed**;
- the **daemon stopped**, which removes every virtual controller, or came back;
- an arrangement started with controllers that are **only grabbed, not hidden**, or with one that **can't rumble**;
- a controller that no arrangement uses **connected** or **disconnected**;
- something you asked for from the menu **couldn't be done**, with the reason.

Each kind can be turned off on the GUI's [Settings](#settings) page. The switches are kept in a [file of the tray's own](../reference/how-it-works.md#what-is-kept-where), and everything is on until you turn it off:

```toml
schema = 1
target = "default"
setup_started = true
setup_trouble = true
pad_connection = true
refused = true
```

- `setup_started`: an arrangement started or stopped.
- `setup_trouble`: held, failed, only grabbed, no rumble, the daemon stopped.
- `pad_connection`: a controller connected or disconnected.
- `refused`: something asked from the menu couldn't be done.
- `target`: the profile a middle click acts on, which the tray keeps there itself as the mark moves, so it is where it was after the tray restarts.

The tray reads the file when it starts, and again whenever the daemon comes back. After editing it by hand, **Reload** in the GUI takes the edit up, or says what is wrong with the file; until then the tray leaves a file it can't read as it is. The tray writes the file plain, so comments in it don't last.

## Starting and stopping the tray

The tray starts with your graphical session, as a service of yours, and opening the GUI starts it where it isn't running. Stopping it leaves the daemon and anything running as they are; its notifications stop with it.

```sh
systemctl --user status ctrlassist-tray
systemctl --user restart ctrlassist-tray
```
