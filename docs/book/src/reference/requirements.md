# Requirements

| | |
|---|---|
| System | Linux with systemd and its udev, systemd 248 or newer, x86_64 or arm64. |
| C library | glibc 2.39 or newer for the packages: Ubuntu 24.04, Debian 13, current Fedora and Arch. NixOS builds its own. |
| Kernel | Linux 4.13 or newer, with the `uinput` module, for virtual controllers, and `uhid` and `hid-playstation`, for a virtual DualSense. Mainstream kernels ship all three, and the packages and the NixOS module load them. A Steam Controller (2026), a real one or a virtual one, needs Linux 7.3 or newer, the first release whose `hid-steam` driver knows it. |
| Desktop | Any, for the daemon and the command. The tray icon needs a StatusNotifier host: KDE Plasma has one; GNOME needs the AppIndicator extension. The GUI needs a Wayland session: it is built for Wayland only, and doesn't open in an X11 session. |
| Controllers | Anything the kernel presents as a gamepad. Xbox and PlayStation controllers are read through their own drivers, a [Steam Controller](../guide/steam-controller.md) through its own raw interface, and others through the community controller database. |
| [Audio](../guide/audio.md) | PipeWire, with WirePlumber, as current desktops have; without them everything but the audio works. A DualSense on a USB cable, and Linux 6.18 or newer, the first release that moves its sound between the speaker and the headphones. |
| The Flatpak | x86_64 only, with Flatpak and Flathub for its runtime. It brings its own C library, so the line above on glibc doesn't apply to it. The kernel modules, and your access to them, are your system's to provide: see [Installation](../getting-started/installation.md#what-your-system-must-already-allow), which also has [what it lacks](../getting-started/installation.md#what-the-flatpak-lacks). |

## What has been tried

CtrlAssist is developed and tested on NixOS with KDE Plasma. The least versions of systemd and Linux above were worked out from when each feature CtrlAssist uses arrived; it has been tested on systemd 262 only. The packages for Debian, Ubuntu, Fedora and Arch are installed and tried in clean containers of each, which shows they install and run there, but not that every desktop on each behaves the same. The Flatpak is experimental: its daemon and command have been run on NixOS, where a profile started and its virtual controller appeared; its window and tray, real controllers through it, and a Steam Deck or Bazzite have not been tried. The Steam Controller has been tried only against a stand-in, never a real one ([Steam Controller](../guide/steam-controller.md)). Reports from other setups are welcome.

## Compatibility between releases

The daemon, the tray, the GUI and the command must be from the same release line: the same first two numbers, so `0.5.1` works with `0.5.3` and not with `0.6.0`. Installing a package upgrades them all together; a daemon still running from before the upgrade needs a restart.

Profiles carry a schema version. A release reads profiles written for its own schema and older ones.

This is a clean rewrite of CtrlAssist. Configuration from 0.4 and earlier is not read.
