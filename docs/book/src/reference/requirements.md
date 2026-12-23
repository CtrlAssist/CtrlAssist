# Requirements

| | |
|---|---|
| System | Linux with systemd and its udev, systemd 248 or newer, x86_64 or arm64. |
| C library | glibc 2.39 or newer for the packages and the AppImage: Ubuntu 24.04, Debian 13, current Fedora and Arch. NixOS builds its own. |
| Kernel | Linux 4.13 or newer, with the `uinput` module, for virtual controllers, and `uhid` and `hid-playstation`, for a virtual DualSense. Mainstream kernels ship all three, and the packages and the NixOS module load them. A Steam Controller (2026), a real one or a virtual one, needs Linux 7.3 or newer, the first release whose `hid-steam` driver knows it. |
| Desktop | Any, for the daemon and the command. The tray icon needs a StatusNotifier host: KDE Plasma has one; GNOME needs the AppIndicator extension. The GUI needs a Wayland session: it is built for Wayland only, and doesn't open in an X11 session. |
| Controllers | Anything the kernel presents as a gamepad. Xbox and PlayStation controllers are read through their own drivers, a [Steam Controller](../guide/steam-controller.md) through its own raw interface, and others through the community controller database. |
| [Audio](../guide/audio.md) | PipeWire, with WirePlumber, as current desktops have; without them everything but the audio works. A DualSense: on a USB cable, with Linux 6.18 or newer, the first release that moves its sound between the speaker and the headphones; or over Bluetooth, with the hiding service and PipeWire's PulseAudio server (`pipewire-pulse`). |

## What has been tried

CtrlAssist is developed and tested on NixOS with KDE Plasma, and this is what has been tried beyond its own tests. If something behaves otherwise for you, on these or on anything else, please [say so](https://github.com/CtrlAssist/CtrlAssist/issues).

- **Systems.** NixOS, with systemd 262. The least versions of systemd and Linux above were worked out from when each feature CtrlAssist uses arrived. The packages for Debian, Ubuntu, Fedora and Arch are installed and tried in clean containers of each, which shows they install and run there, but not that every desktop on each behaves the same.
- **Desktops.** KDE Plasma. What a click on the tray's icon does with GNOME's AppIndicator extension is from reading the extension, not from clicking.
- **Controllers.** A DualSense, a DualShock 4 and an Xbox One controller. Each of the [recipes](../guide/recipes.md) was tried with these and read back with a controller tester, not in a game, but for two: the adaptive controller's, which nobody here has one to try with, and one controller as another, whose mode was tried only with a DualSense over Bluetooth as a DualSense with its rumble on, and not as another kind or with its rumble off.
- **A [Steam Controller](../guide/steam-controller.md).** Never a real one. It was built and tested against a stand-in that the kernel's own driver takes for the controller on a USB cable; its Puck and Bluetooth only in part, by stand-ins whose shape is a guess. As an identity it was tried with Steam on Linux, with no game played through it.
- **[Audio](../guide/audio.md).** A DualSense on USB and over Bluetooth: the speaker, headphones, both microphones on USB, the hand-over between them as a headset is plugged in, and Cyberpunk 2077 under Proton with its sound, haptics and adaptive triggers. Not two DualSenses at once, a DualSense Edge, other games, or any other controller with a sound card of its own.

## Compatibility between releases

The daemon, the tray, the GUI and the command must be from the same release line: the same first two numbers, so `0.5.1` works with `0.5.3` and not with `0.6.0`. Installing a package upgrades them all together; a daemon still running from before the upgrade needs a restart.

Profiles carry a schema version, and from 1.0 a release reads profiles written for its own schema and older ones. Until then a release may change a word of a profile without a new schema: where 0.5.0 wrote `both` for `rumble`, `speaker` or `microphone`, a profile now says `all`, and one that still says `both` is listed as wrong until the word is changed.

This is a clean rewrite of CtrlAssist. Configuration from 0.4 and earlier is not read.
