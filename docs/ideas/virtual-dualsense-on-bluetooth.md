# A virtual DualSense that says it is on Bluetooth

A virtual DualSense presents itself as on a USB cable ([the PlayStation identity](../architecture.md#the-playstation-identity)). Steam shows a battery icon only for a pad it takes for wireless, so the virtual one has none there, whatever its report says of its battery. One that said Bluetooth would have the icon. It was tried for a day, on 2026-12-19, and what it would be worth was not found.

**What was seen,** on the maintainer's machine, Linux 7.3.9, Steam running, with a throwaway on the test crate's fake Bluetooth DualSense: a uhid device on bus 5 with a made-up address, bound by the kernel's `playstation` driver, sending report `0x31` with its checksum.

- **Steam draws a battery for it,** and none for a DualSense on USB, real or virtual. A real DualSense on a cable has no icon; one on Bluetooth has, charging or not.
- **Steam never reads its level.** The icon stayed full with the level at 5, 15, 25, 55 and 95, and going between two of them every few seconds, while the kernel, udev and UPower followed each.
- **A real DualSense on Bluetooth is drawn at its level just after its own connecting,** and its icon goes back to full whenever another pad comes or goes, until it next connects.
- **Nothing the fake sends was shown to matter.** Tried, each with the icon still full: the report's second byte with and without its low bit; a real pad's report sent back with the battery byte changed; the real pad's firmware report; the count in the second byte and the 32-bit packet count going up as a real pad's do; and last a relay, the real pad's own reports passed on as they came with the battery byte alone replaced and the checksum made again.
- **Nor what the fake is asked.** A capture of a real pad's Bluetooth traffic as it connected had the host ask it for the feature reports the fake was asked for, 9, 32 and 5, and send it the same kinds of output report. The real pad's two short reports before its first `0x31` come before Steam can have opened it. BlueZ publishes no battery for the pad.
- **So Steam goes by something outside the pad's reports.** Not looked into: the pad's address and where it says it is plugged in, which on a real pad name the Bluetooth adapter; whether Steam asks BlueZ about the pad it opens; and SDL's own reading of the fake, which by its source (`SDL_hidapi_ps5.c`) would have the level.
- **The kernel's driver with [the patch](../plans/pad-battery.md) that has it announce a battery's change** made no difference to Steam.

**What games make of a DualSense on Bluetooth,** by a read-only research agent's report of the same day; its sources were not read again here.

- **Sony's own rule is that haptics need a cable on a PC:** "The haptic feedback feature is available when supported by the game and requires a USB connection on PC", from [its support page](https://www.playstation.com/en-us/support/hardware/pair-dualsense-controller-bluetooth/). PCGamingWiki's DualSense page says the same of audio haptics, the speaker and the headset jack, and that adaptive triggers over Bluetooth vary by game, some games falling back to plain rumble.
- **Games tell the bus by the report's size or the device's path, and find the pad's sound by its container or its name.** Under Proton, Wine takes the bus from udev's `HID_ID`. Valve's Proton matches a pad to its sound card by the USB device above both, which a virtual pad has none of on either bus.
- **Projects that carry a real Bluetooth pad to a virtual one show games a USB pad, so that games keep their haptics:** vDS, DS5Dongle, DSX, edgemap, and GE-Proton since 11-13, which presents a DualSense on Bluetooth to a game as wired and writes the game's haptics and speaker sound to the pad's raw node itself. A virtual pad on bus 5 would be taken by that patch for a real one.
- **Projects that make a pad from nothing chose Bluetooth for other reasons:** inputtino and Handheld Daemon, because SDL 2 on Linux passes over a uhid pad on USB, having no USB device above it. InputPlumber has both, USB by default.
- **In the kernel's driver** a pad on Bluetooth has no headset jack and no routing of its sound by one, its feature reports and input reports are checked by checksum, and a report `0x01` there is unhandled, so a virtual one sends `0x31` from its first.

**What it would take:** the pad's Bluetooth descriptor, its input report as `0x31` with its tag and checksum, its feature reports checksummed, a game's output read in the Bluetooth layout, and making it without the answer the driver gives a pad on USB alone. The daemon already writes those layouts to real pads.

**Why deferred.** It buys an icon that stays full, and may cost a game's haptics and triggers, which Cyberpunk 2077 was seen to give the virtual pad on USB ([the audio plan](../plans/pad-audio.md)).

**Would bring it in.** Learning what Steam reads a wireless pad's level from; or a game or a launcher that takes a virtual pad on USB for nothing at all, as SDL 2 on Linux does.

**To see it again:** the throwaway is the local branch `spike/bluetooth-battery`, last at `73a1ea2`, not pushed and not for merging; it holds one real pad's firmware report and an input report. `CTRLASSIST_SPIKE_BATTERY=01 target/debug/ctrlassist-fixture fake-bluetooth-dualsense` holds the fake up saying 15%, and with `CTRLASSIST_SPIKE_RELAY` set to a real pad's raw node it passes that pad's reports on.
