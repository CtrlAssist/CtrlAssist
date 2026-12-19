# Flatpak

For a system where a package can't be installed, such as SteamOS, CtrlAssist can run as a Flatpak. It is experimental and does less than a package: read [what is missing](#what-the-flatpak-lacks) first. The rest of this guide is written for the packages; what differs here is on this page. On Bazzite, the [rpm](../getting-started/installation.md#bazzite--silverblue) is the whole of CtrlAssist and the better choice. Don't install it beside a package: the two would each take your controllers.

It comes as one file, a bundle, on the [releases page](https://github.com/CtrlAssist/CtrlAssist/releases), for x86_64 only, and nowhere else: it is not on Flathub.

```sh
{{#include ../generated/release-version.txt}}
export BASE=https://github.com/CtrlAssist/CtrlAssist/releases/download/v${VERSION}
wget ${BASE}/ctrlassist-${VERSION}-x86_64.flatpak
flatpak install --user ./ctrlassist-${VERSION}-x86_64.flatpak
```

Flatpak fetches the runtime it needs from Flathub as it installs, and the runtime has its own C library, so the glibc that [Requirements](../reference/requirements.md) asks for doesn't matter here. The bundle is signed, and [checked](../reference/security-supply-chain.md#checking-a-download) as a package is, with `ctrlassist-*.flatpak` for the file. It is built apart from the packages, by the Flatpak runtime's own compiler, so it has no bill of materials and its binaries carry no dependency list. Nothing updates a Flatpak installed from a file: for a newer release, install that release's bundle the same way, and restart the daemon and the tray.

<details>
<summary id="flatpak-from-source">Building the bundle yourself</summary>

From the source tree, with Nix and Flatpak installed:

```sh
nix develop -c just flatpak-bundle
flatpak install --user ./target/flatpak/ctrlassist-x86_64.flatpak
```

</details>

## What the Flatpak is allowed

A Flatpak runs apart from the rest of your system and is given only what it asks for. Four of the things CtrlAssist asks for are broad, and Flatpak, or a tool such as Flatseal, will show them to you, so this is what each is for:

- **All devices** (`--device=all`). Controllers are read from `/dev/input`, and virtual controllers are made through `/dev/uinput` and `/dev/uhid`. Flatpak has nothing narrower that allows making one.
- **The network** (`--share=network`). CtrlAssist connects to nothing over it. Linux announces a controller being plugged in, and a virtual controller being ready, in a way that reaches only programs sharing the system's network, so without this the daemon never hears of either.
- **`/run/udev`, to read** (`--filesystem=/run/udev:ro`). What your system has already worked out about each device: it is how the daemon tells a controller from a keyboard, and how it finds the controllers plugged in before it started.
- **Your sound** (`--filesystem=xdg-run/pipewire-0`). A profile's [audio](../guide/audio.md) is made in PipeWire, which carries all the sound of your session, and an app that can reach it can play and record any of it. CtrlAssist makes its own devices there and joins them to your controllers. Without it everything else works.

The daemon needs the first three to see a controller at all. If it says the Flatpak has no network share, or isn't shown `/run/udev`, one has been taken away, in Flatseal or with `flatpak override`; give it back and start the daemon again.

The rest are small, for the window, the tray and Steam's controller settings; the [Flatpak's manifest](https://github.com/CtrlAssist/CtrlAssist/blob/main/packaging/flatpak/io.github.ctrlassist.CtrlAssist.yml) lists every one with its reason. With all devices and the network allowed, the Flatpak keeps little from CtrlAssist that a package would have: trust it as you would the package.

## What your system must already allow

A Flatpak can't change the system it runs on, so what a package sets up is yours to check.

- **Making virtual controllers.** The daemon needs `/dev/uinput`. A system with Steam's own udev rules installed already gives you that, and the GUI's **Pads** page then offers the generic and Xbox virtual controllers.
- **A virtual DualSense** also needs `/dev/uhid` and the system's PlayStation controller driver loaded, which Steam's rules don't cover.
- **A [Steam Controller](../guide/steam-controller.md)** is read through its raw interface, which Steam's rules give you too. A virtual one also needs `/dev/uhid` and the system's Steam Controller driver loaded.

<details>
<summary id="flatpak-udev-rule">Adding the rule and the modules by hand</summary>

Where your system lets you write under `/etc`, these are the two files a package installs. Save the first as `/etc/udev/rules.d/70-ctrlassist.rules`:

```
{{#include ../../../../packaging/udev/70-ctrlassist.rules}}
```

and the second as `/etc/modules-load.d/ctrlassist.conf`:

```
{{#include ../../../../packaging/modules-load/ctrlassist.conf}}
```

Then restart, or load them now:

```sh
sudo modprobe -a uinput uhid hid-playstation hid-steam
sudo udevadm control --reload
sudo udevadm trigger --subsystem-match=misc --sysname-match=uinput --sysname-match=uhid
sudo udevadm trigger --action=change --subsystem-match=hidraw
```

</details>

## Starting it

Nothing starts the Flatpak's daemon or tray at login yet. Start each yourself, in a terminal of its own or from your desktop's autostart settings:

```sh
flatpak run --command=ctrlassist io.github.ctrlassist.CtrlAssist service daemon
flatpak run --command=ctrlassist io.github.ctrlassist.CtrlAssist service tray
```

Then open **CtrlAssist** from your application menu, or:

```sh
flatpak run io.github.ctrlassist.CtrlAssist
```

## Using the command

The Flatpak puts no `ctrlassist` on your path. The command is there under a longer name, with the same words after it:

```sh
flatpak run --command=ctrlassist io.github.ctrlassist.CtrlAssist status
```

Everything on the [Command Line](../guide/cli.md) page then reads the same, with that in place of `ctrlassist`. A shell alias shortens it, such as `alias ctrlassist='flatpak run --command=ctrlassist io.github.ctrlassist.CtrlAssist'`. It has no completions.

## What the Flatpak lacks

- **The hiding service.** A running profile's controllers are grabbed, not hidden, as [How It Works](../reference/how-it-works.md#hiding) describes for a system without the service: Steam can still read a PlayStation controller beside the virtual one. A virtual DualSense has no motion or touchpad from a real controller behind it, and a game's lights and trigger effects don't reach one. A game that speaks to a DualSense itself may [stutter](../operations/troubleshooting.md#a-game-stutters-when-i-press-a-button), and a DualSense's [haptics](../guide/audio.md#haptics-follow-rumble) end with the first rumble and, [over Bluetooth](../guide/audio.md#over-bluetooth), it has no sound at all.
- **A start at login, and a restart if the daemon stops.** You start it, as above.
- **Real-time scheduling** for the daemon, and **shell completion** for the command.
- **arm64.** The bundle is built for x86_64 only.

## When something is wrong

[Troubleshooting](../operations/troubleshooting.md) holds here too, but for its `systemctl` and `journalctl -u` lines: the Flatpak has no services for them to name. The daemon and the tray are whatever you [started](#starting-it), and stopping one is ending that command. Their logs are still in your journal, under their names:

```sh
journalctl --user -t ctrlassist-daemon -e
journalctl --user -t ctrlassist-tray -e
```

What differs otherwise:

- **"no daemon is running":** nothing starts the Flatpak's daemon for you. Start it.
- **"no virtual pad can be made":** the Flatpak installs no udev rule, so `/dev/uinput` is your system's to give: see [What your system must already allow](#what-your-system-must-already-allow).
- **A message that the Flatpak has no network share, or isn't shown `/run/udev`,** and no controllers listed: see [What the Flatpak is allowed](#what-the-flatpak-is-allowed).
- **The tray icon is missing:** the tray is a command you start too.
- **Hiding** is always `grab`: there is no hiding service to look for.
- **A game stutters when you press a button:** it sees the real controller as well, and [can't be kept from it](../operations/troubleshooting.md#a-game-stutters-when-i-press-a-button) here. Try another [Identity](../guide/profiles.md#identity) than DualSense, which may be enough for some games.
- **Audio** that is "off" in the Flatpak alone: its access to PipeWire has been taken away, in Flatseal or with `flatpak override`.
- **Real-time** is refused unless your system already allows it to what you start from a terminal: the Flatpak installs nothing that would.

## What has been tried

The daemon and the command have been run on NixOS, where a profile started and its virtual controller appeared. The window and the tray, real controllers through the Flatpak, and a Steam Deck or Bazzite have not been tried. Reports are welcome.

## Removing the Flatpak

```sh
flatpak uninstall --user --delete-data io.github.ctrlassist.CtrlAssist
```

Without `--delete-data` your profiles stay, under `~/.var/app/io.github.ctrlassist.CtrlAssist`.
