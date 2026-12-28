# A virtual DualSense on Bluetooth, for a game's haptics

## State

- **Status:** planned with the maintainer on 2026-12-27, by question and answer; the decisions below are theirs. Nothing built.
- **Branch:** `docs/virtual-dualsense-bluetooth-plan`, from `main` as of [#157](https://github.com/CtrlAssist/CtrlAssist/pull/157)'s merge.
- **Next action:** the first step, reading GE-Proton's sources.

## Goal

A game under Proton gives a setup's virtual DualSense rumble and trigger effects, and never its authored haptics, the waveform it writes for the pad's actuators. Proton finds a DualSense's sound card by the USB device above the pad and its card, and a uhid pad has none ([the concern](https://github.com/CtrlAssist/CtrlAssist/pull/163)). GE-Proton has a second way, for a pad on Bluetooth: it shows the game a USB pad, makes it a haptics endpoint of its own by the pad's address, and writes what the game plays there to the pad as Bluetooth reports. Seen on 2026-12-27, it pairs a uhid pad so: Moonshine's virtual DualSense, on Bluetooth in a stream, got the game's haptics through to the client's pad.

This plan gives a setup's virtual DualSense that Bluetooth form, on request, and passes the haptics a game writes to it on to the Bluetooth pads behind it: a real DualSense on Bluetooth, or a Moonshine stream's pad, which carries them to the client.

## What is there now

- **The virtual DualSense** (`ctrlassist-device`, `dualsense.rs`) is a uhid pad on the USB bus (`create2`, `BUS_USB`), with the report descriptor of a pad on USB: one copied from a connected pad (`DualSenseData::read`, which refuses a pad on Bluetooth) or the shipped one (`data/dualsense-usb.hex`). It has an address of its own, in `uniq` and its pairing report, and its `phys` ends as a real pad's fourth interface does. It reads output report `0x02` for rumble, lights and trigger effects.
- **A game's sound for a setup** goes to the setup's sink, a PipeWire node of four channels, which the desktop or the game must be pointed at. PipeWire links it to a USB pad's card. For a pad on Bluetooth the daemon takes the sink's rear pair, brings it to 3 kHz at eight bits (`audio/felt.rs`), and writes it to the pad as report `0x32`, with the speaker's Opus beside it as `0x36` (`sound.rs`, on DS5Dongle's layouts). So the actuators play the game's mix, audio-to-haptics, when the sink is the desktop's default output, and nothing otherwise.
- **Haptics follow Rumble:** the profile's Rumble choice says which pads feel them.
- **A Bluetooth form was tried before, for Steam's battery icon,** and set aside on 2026-12-19 ([the idea](../ideas/virtual-dualsense-on-bluetooth.md)): a uhid pad on bus 5, the kernel's driver binding it, report `0x31` with its checksum. Its notes hold what this needs: what the kernel's driver asks of a pad on Bluetooth, what games and the projects that carry pads make of one, and that GE-Proton would take a virtual pad on bus 5 for a real one. The test crate's `FakeBluetoothDualSense` is one, and the throwaway `spike/bluetooth-battery` (local, `f4cd08f`) holds a real pad's firmware report and input report. It was set aside partly as it might cost a game's haptics, which Cyberpunk 2077 seemed to give the USB form; what was felt there was the game's mix through the setup's sink, and under GE-Proton it is the Bluetooth form that gets a game's own.

## Decided

- **The Bluetooth form is a profile's choice,** beside `identity = "dualsense"`, and USB stays the default. Steam, SDL and the kernel's driver see no new kind of pad unless a profile asks, and the two forms can be compared on hardware.
- **The game's haptics go to the Bluetooth pads behind first:** a real DualSense on Bluetooth and a Moonshine stream's pad. The game's `0x92` packet is what their `0x32` report carries already, at the same rate and depth, so it passes with no resampling. A pad on USB would need the daemon to play samples into its card, which it never does now; that is [an idea](../ideas/virtual-dualsense-haptics-to-usb-pads.md).
- **GE-Proton is the target, said so in the guide,** with Steam Input off for the game, as GE-Proton needs to pair a pad itself. Valve's Proton pairs a DualSense on USB and not on Bluetooth, as seen on 2026-12-27; whether it has or will take GE-Proton's way is read for in the first step, and a change in Wine stays a route in the concern.
- **Haptics only, first.** The speaker's sound GE-Proton writes in the same reports (`0x93`, Opus) is left; the profile's Speaker choice keeps working through the setup's sink. Carrying it too is [an idea](../ideas/virtual-dualsense-game-speaker.md).

## To find out

- **What GE-Proton needs of a Bluetooth DualSense,** read in its sources: the bus, the address (`HID_UNIQ`), anything of the pad's sysfs parent, the descriptor; which reports it writes, `0x31` and `0x32` to `0x39`; whether `PROTON_DUALSENSE_BT_HAPTICS` is on by default; whether `PROTON_USE_PIPEWIRE=1` is needed for the endpoint, as it was set in the test.
- **Where GE-Proton's way came from,** and whether it was offered to Valve's Wine or to Wine: the patch's author and history, Valve's Wine branches (`experimental_10.0`, `bleeding-edge`) and Proton's issues.
- **What the kernel's driver asks of a pad on Bluetooth:** its feature reports with their CRC, the input report `0x31` with its CRC, and the change from the pad's simple report to the full one. Mostly answered in [the idea](../ideas/virtual-dualsense-on-bluetooth.md) and by the test crate's fake; Moonshine's virtual DualSense, which is one, is another reading of the same.

## Steps

1. **Read GE-Proton's sources and Valve's,** for the two questions above. The findings here, in this plan. No code.
2. **The Bluetooth descriptor,** `data/dualsense-bluetooth.hex`, copied from a real pad on Bluetooth, and `DualSenseData` taking a pad on either bus. Verified by a unit test that the descriptor declares the reports a DualSense on Bluetooth exchanges, as the USB one's test does.
3. **The emulator's Bluetooth form:** bus 5, the Bluetooth descriptor, its input report `0x31` and feature reports with their CRC, and output report `0x31` read for rumble, lights and trigger effects as `0x02` is, with or without the kernel's tag byte. Verified by the device crate's tests that make pads, with the kernel's driver binding it and a rumble, a light and a trigger effect read back. They make real uhid pads, so they run in CI or a virtual machine.
4. **The profile's choice,** in the profile schema and every client that edits a profile, refused with any identity but `dualsense`. Verified by the schema's tests and each client's.
5. **The game's haptics read:** the emulator reads output reports `0x32` to `0x39` and hands the daemon each `0x92` packet. Verified by a unit test with a report as GE-Proton writes one.
6. **The game's haptics sent on:** to the Bluetooth pads the Rumble choice names, in the reports the daemon writes them, in place of the sink's rear pair while the game sends. Verified by the daemon's audio tests, a fake pad on Bluetooth reading back the game's samples.
7. **Through a stream:** a check in the Moonshine harness (`packaging/nix/moonshine`) where a setup's Bluetooth virtual DualSense is written a haptics report and Moonshine's session test prints the client's `0x550A` for the pad behind it.
8. **The guide, the architecture and the concern:** the choice, GE-Proton with Steam Input off, and what a game gives each form.
9. **On hardware:** Cyberpunk 2077 under GE-Proton, Steam Input off, a DualSense on Bluetooth behind a setup's Bluetooth virtual DualSense, at the desk; then the same through a Moonshine stream to Moonlight V+.

## Not in it

- A game's haptics to a pad on USB behind the virtual DualSense: [the idea](../ideas/virtual-dualsense-haptics-to-usb-pads.md).
- The speaker's sound a game writes to the virtual DualSense: [the idea](../ideas/virtual-dualsense-game-speaker.md).
- Valve's Proton, past reading whether it has the way.

## Deviations
