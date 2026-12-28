# Troubleshooting

## Where to look first

The GUI's **About** page says which parts of CtrlAssist are running and the version each runs, and its **Diagnostics** button copies a report to paste into a bug report. Where the GUI doesn't open, `ctrlassist diagnostics` in a terminal prints the same report, with or without the daemon running. The dots at the foot of the GUI's sidebar say the same at a glance.

From a terminal, which is where the logs are:

```sh
ctrlassist status          # is the daemon there, which version, is there audio, and what is connected to it
ctrlassist pads            # which controllers it sees
ctrlassist setups          # what is running, and what each is waiting for
journalctl --user -u ctrlassist-daemon -e
journalctl --user -u ctrlassist-tray -e
journalctl -u ctrlassist-hider -e
```

## "no daemon is running"

The daemon is a service of your user, started at login. A command that only reads, such as `status` or `pads`, says this and leaves it stopped; opening the GUI, or a command that acts, such as `start`, starts it.

```sh
systemctl --user status ctrlassist-daemon
systemctl --user enable --now ctrlassist-daemon
```

Right after installing, log out and back in once.

To keep it stopped, see [what gets installed](../getting-started/installation.md#what-gets-installed).

## "XDG_RUNTIME_DIR isn't set to an absolute path"

The daemon listens on a socket in your runtime directory, which only you can open, and which a login session names in `XDG_RUNTIME_DIR`. A command started outside your session may run without that variable: under `sudo`, from a cron job, after `su`, or from another program's hook. The command, the daemon, the tray and the GUI then refuse to start rather than look for the daemon anywhere another user could be answering.

Run the command as yourself, in your session. Where that isn't possible, name the socket:

```sh
ctrlassist --socket /run/user/$(id -u)/ctrlassist/zenoh.sock status
```

## A controller isn't listed

`ctrlassist pads` lists what the system reports as a gamepad. If yours is missing, check that the system sees it at all (`ls /dev/input/js*`). A controller hidden by another running arrangement is still listed, with that arrangement's name. A Steam Controller isn't listed while Steam has it ([Steam Controller](../guide/steam-controller.md#steam)), nor on a kernel too old to know it ([Requirements](../reference/requirements.md)).

## The game sees the real controllers as well as the virtual one

Look at the tray menu's **Hiding:** line, just above **Settings**, or the daemon's log from when it started.

- **Hiding: service** means controllers are truly hidden while an arrangement runs. If the game still shows one, it was probably started before the arrangement; restart the game.
- **Hiding: grab** means the hiding service hasn't been reachable, so controllers are only grabbed. Most games then see just the virtual controller, but a program that reads controllers its own way still sees the real ones. Steam does this for PlayStation controllers. Check `systemctl status ctrlassist-hider.socket`. The daemon looks for the service again whenever its socket appears, and hides what it had only grabbed once the service is there, so nothing needs restarting. While a controller is only grabbed, CtrlAssist also asks Steam to leave its model alone, by adding it to Steam's controller blacklist for as long as the arrangement holds it so, a controller that joins later included; Steam reads that list only as it starts, so restart Steam once the arrangement has its controllers.
- **Hiding: looking for the service…** means the daemon has only just started and hasn't heard from the hiding service yet. It changes to `service` or `grab` as soon as it has; an arrangement started meanwhile waits for that answer.

## A game stutters when I press a button

The picture and the sound stall at each press, and not when the profile is stopped. It happens in a game with its own support for the DualSense, when the real one isn't hidden: the game has the real controller and the virtual one, and gets every press from both.

The GUI's **Profiles** page, the tray's menu and `ctrlassist tui` each say so on the running profile: "isn't hidden: some games see it twice and stutter". To hide it:

- if the hiding service isn't running, which the GUI's sidebar and `ctrlassist status` show, start it: `sudo systemctl start ctrlassist-hider.socket`;
- otherwise set the profile's **Visibility** to **Hidden**.

Then restart the game.

## No sound from the controller

`ctrlassist status` says whether there is audio, and `ctrlassist setups` where it goes.

- **"not in use":** no running profile has **Speaker** or **Microphone** set. See [Audio](../guide/audio.md#turning-it-on).
- **"off", and why:** PipeWire isn't running, or isn't installed. CtrlAssist tries again by itself when PipeWire comes.
- **"(no sound card)" beside a controller:** it has none here. A DualSense has one on its USB cable, and [over Bluetooth](../guide/audio.md#over-bluetooth) needs to be hidden instead.
- **"on", and still silent:** the game is playing somewhere else. Choose the device called **CtrlAssist** and the profile's name, in the game or in your desktop's sound settings, and check its volume there.
- **Only one side is heard:** the controller's speaker plays the right side alone. Headphones have both. Over Bluetooth it plays both together.
- **No haptics, or not for long:** they follow **Rumble**, and need the controller [hidden](../guide/audio.md#haptics-follow-rumble).
- **Haptics that follow the music and voices, not what happens in the game:** CtrlAssist's device is your default output, and a game under Proton sends a virtual DualSense on USB no haptics of its own; the controllers vibrate to its whole sound, [audio-to-haptics](../guide/audio.md#haptics-follow-rumble). Under GE-Proton, make it [On Bluetooth](../guide/profiles.md#identity), and the DualSenses behind it on Bluetooth feel the game's own ([Haptics source](../guide/audio.md#haptics-source)).

## The game sees two controllers with a Steam Controller

The hiding service takes a Steam Controller only on its USB cable. Behind its Puck or over Bluetooth, Steam, and games that read it through SDL's own driver for it, still see it beside the virtual controller. [Steam Controller](../guide/steam-controller.md#visibility) says why and what can be done.

## A Steam Controller's raw interface "isn't yours to open"

A profile with a Steam Controller fails to start, or is held, saying so. CtrlAssist reads the controller through its raw interface, which CtrlAssist's udev rule gives to the person at the machine. The packages and the NixOS module install the rule and apply it to controllers already connected, so after installing either, this means one of these:

- **You aren't the person at the machine:** logged in over SSH, or another user's session is the one in front. The rule serves only the session in front of the seat.
- **CtrlAssist was installed some other way,** without its udev rule. Install the rule, then unplug the controller and plug it in again.

<details><summary id="raw-interface-from-a-terminal">From a terminal</summary>

```sh
ls -l /dev/hidraw*     # the controller's raw interface has a + after its mode: yours to open
loginctl               # is your session the one in front of seat0?
```

</details>

If it says the raw interface "can't be opened" or "can't be read" instead, unplug the controller and plug it in again; the daemon's log has the details.

## A controller has no raw interface at all

A profile with a Steam Controller fails, saying the kernel's driver "made the pad no raw node"; or a game finds no virtual DualSense or Steam Controller through its raw interface, and so loses its haptics and trigger effects; or a controller plugged in has no raw interface. The machine has 64 raw interfaces in all, and each is free again only once every program that opened it has closed it. A program that keeps them open after their controllers are gone uses them up, and a controller that comes after gets none, with no error.

Chrome does this: once a page in it has asked for controllers through the Gamepad API, it keeps the raw interfaces of controllers that come and go together, as when profiles are changed often ([Chromium issue 601128241](https://issues.chromium.org/issues/601128241)). Firefox doesn't. Quitting Chrome, every window of it, frees all it kept at once; then unplug the controller and plug it in again, or restart the profile.

<details><summary id="raw-interfaces-kept-from-a-terminal">From a terminal</summary>

```sh
journalctl -k | grep ': : USB HID'      # controllers given no raw interface: "hidrawN" is missing before "USB HID"
for p in $(pgrep -x chrome); do ls -l /proc/$p/fd | grep -c 'hidraw.*(deleted)'; done   # how many Chrome kept of controllers gone
```

</details>

## "no virtual pad can be made"

Virtual controllers are made through `/dev/uinput`, which the packaged udev rule gives to whoever is at the machine.

```sh
ls -l /dev/uinput
ctrlassist identities      # the AVAILABLE column
```

If it isn't writable for you: log out and back in, and check the `uinput` module is loaded (`lsmod | grep uinput`). Over SSH you are not "at the machine", and the rule doesn't apply.

## An arrangement is "held"

A controller it needs isn't connected. `ctrlassist setups` says which. Reconnect it and the arrangement resumes; nothing needs restarting.

## The tray icon is missing

On GNOME, install and enable the AppIndicator extension. The tray is still running without it, for notifications: `systemctl --user status ctrlassist-tray`.

## The GUI doesn't open

It needs a Wayland session, and doesn't open in an X11 one. Started from a terminal, `ctrlassist-gui` says why it couldn't open.

## Input feels delayed when the machine is busy

The daemon asks for real-time scheduling for the one thread that carries input, and runs without it if refused. The tray menu's **Real-time:** line and the daemon's log say which.

```sh
journalctl --user -u ctrlassist-daemon | grep -i real-time
```

If it was refused, the limit that allows it hasn't reached your session: log out and back in after installing. On NixOS, check `services.ctrlassist.realtime` is on.

## "runs version … can't talk to"

The daemon and the command (or the tray) are from different release lines, usually just after an upgrade while the old daemon is still running. Restart it:

```sh
systemctl --user restart ctrlassist-daemon ctrlassist-tray
```

## After the daemon stops

Stopping the daemon, or it crashing, removes every virtual controller and gives the real ones back, hidden or not. A game will see its controller disconnect. Arrangements with `managed` come back when the daemon does.
