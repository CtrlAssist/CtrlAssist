# A virtual DualSense on Bluetooth, for a game's haptics

## State

- **Status:** planned with the maintainer on 2026-12-27, by question and answer; the decisions below are theirs. Steps one to seven are done, and the ninth, through a stream and at the desk: GE-Proton's sources and Valve's read (below); the Bluetooth descriptor, the emulator's Bluetooth form and its reading of a game's haptics, in the device crate; the profile's choices, `bluetooth` and `haptics-source`, in the schema, every client's form and the daemon; and the game's haptics sent on to the Bluetooth pads behind, merged in each pad's writer with the sink's sound by the choice. The Moonshine harness's `server` check has the game's haptics through a stream.
- **Branch:** the plan on `docs/virtual-dualsense-bluetooth-plan`, from `main` as of [#157](https://github.com/CtrlAssist/CtrlAssist/pull/157)'s merge; the code on `feat/virtual-dualsense-bluetooth`, on the plan's branch.
- **Next action:** the eighth step's docs, on the code branch, brought here with its next merge; then the review.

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
- **GE-Proton is the target, said so in the guide,** with Steam Input off for the game, as GE-Proton needs to pair a pad itself. Valve's Proton pairs a DualSense on USB and not on Bluetooth, as seen on 2026-12-27; it has none of GE-Proton's way (below), and a change in Wine stays a route in the concern.
- **Where the actuators' haptics come from is a profile's choice,** `haptics-source`, "Haptics source" in every client's form, as the maintainer chose on 2026-12-27: `auto`, the default, labeled "Auto", the game's own haptics while it writes them and the setup's sound otherwise; `game`, the game's alone; `sound`, the setup's sound alone, its rear pair as now, audio-to-haptics; and `both`, the two summed. It is for the Bluetooth pads behind, whose reports the daemon writes: a pad on USB has its sound by PipeWire's links, which it leaves as they are.
- **Haptics only, first.** The speaker's sound GE-Proton writes in the same reports (`0x93`, Opus) is left; the profile's Speaker choice keeps working through the setup's sink. Carrying it too is [an idea](../ideas/virtual-dualsense-game-speaker.md).

## Found in GE-Proton's sources and Valve's

Read on 2026-12-27 in GE-Proton's repository (`GloriousEggroll/proton-ge-custom`, its `README.md` and `patches/wine-hotfixes/pending`) and Valve's Wine (`ValveSoftware/wine`, branches `bleeding-edge` as of 2026-12-22 and `experimental_10.0`).

- **What a pad needs, to be paired:** `winepulse` looks through `/sys/class/hidraw/*/device/uevent` for `HID_ID` on bus `0005`, Sony's vendor and product `0ce6` (or the Edge's `0df2`), and a `HID_UNIQ` that reads as an address. Nothing of the pad's sysfs parent is asked. Both sides make the container from the vendor, product, `0x4254` and the address (`set_bluetooth_dualsense_container_id` in `winebus`, `bt_dualsense_container_id` in `winepulse`), so two pads with one address would share an endpoint.
- **What it writes:** `winepulse` opens `/dev/hidrawN` for reading and writing and sends report `0x32` (the actuators alone, 64 bytes at 3 kHz and eight bits) or, while the speaker plays, `0x36` (the same and a 200-byte Opus frame), paced in real time. `winebus` sends the game's USB output report `0x02` as Bluetooth `0x31`, with its sequence, tag and CRC, coalesced to one each 33 ms at most, and never forwards feature report `0x08`, after which a real pad drops its connection. The game's feature reports get the Bluetooth CRC. The pad's input `0x31` is passed to the game as USB `0x01`, and its short report before the change of mode is expanded.
- **When:** `PROTON_DUALSENSE_BT_AS_USB` and `PROTON_DUALSENSE_BT_HAPTICS` are both on by default, whenever Steam Input is off for the game; either at `0` turns the way off. `PROTON_USE_PIPEWIRE` is not needed: `winepulse`, the default, has the way, and `winepipewire` has it too.
- **Whose it is:** GE-Proton's own, written by its maintainer and kept as pending patches over Valve's Wine since GE-Proton 11-13. Valve's Wine has none of it on either branch: its `winepulse` names no DualSense, and pairs a pad with its card only by the USB device above both. Proton's issue on a DualSense's features, [#5900](https://github.com/ValveSoftware/Proton/issues/5900), has been open since 2022.

So a virtual DualSense on bus 5 with its own address is paired as a real one would be, and has to read both `0x32` and `0x36` for the actuators, and output `0x31` as GE-Proton writes it.

## To find out

- **What the kernel's driver asks of a pad on Bluetooth:** its feature reports with their CRC, the input report `0x31` with its CRC, and the change from the pad's simple report to the full one. Mostly answered in [the idea](../ideas/virtual-dualsense-on-bluetooth.md) and by the test crate's fake; Moonshine's virtual DualSense, which is one, is another reading of the same.

## Steps

1. **Read GE-Proton's sources and Valve's.** Done on 2026-12-27; the findings are above.
2. **The Bluetooth descriptor,** `data/dualsense-bluetooth.hex`, copied from a real pad on Bluetooth, and `DualSenseData` taking a pad on either bus. Verified by a unit test that the descriptor declares the reports a DualSense on Bluetooth exchanges, as the USB one's test does.
3. **The emulator's Bluetooth form:** bus 5, the Bluetooth descriptor, its input report `0x31` and feature reports with their CRC, and output report `0x31` read for rumble, lights and trigger effects as `0x02` is, with or without the kernel's tag byte. Verified by the device crate's tests that make pads, with the kernel's driver binding it and a rumble, a light and a trigger effect read back. They make real uhid pads, so they run in CI or a virtual machine.
4. **The profile's choice,** in the profile schema and every client that edits a profile, refused with any identity but `dualsense`. Verified by the schema's tests and each client's.
5. **The game's haptics read:** the emulator reads output reports `0x32` to `0x39`, `0x32` and `0x36` as GE-Proton writes them, and hands the daemon each `0x92` packet. Verified by a unit test with each report as GE-Proton writes it.
6. **The game's haptics sent on,** with the choice: the emulator keeps what each audio report has the actuators play, as a virtual Steam Controller keeps its haptic reports, and the input thread passes it to the pads its feedback goes to, which the Rumble choice says. A Bluetooth pad's writer then has two sources, the game's and the setup's sink's, each paced by its own clock, and writes one report for each block of whichever comes, never one of each: a game's block that comes with no block of the sink's written since the last of the game's is written as it is; one that comes while the sink's are coming waits for the next of them and goes into it, by the choice, a few at most waiting, the oldest let go. The sink's speaker sound goes with it unchanged. Nothing waits on a clock. Verified by the writer's tests, both sources fed in turn under each choice, and the choice in the schema's and each client's tests.
7. **Through a stream:** a check in the Moonshine harness (`packaging/nix/moonshine`) where a setup's Bluetooth virtual DualSense is written a haptics report and Moonshine's session test prints the client's `0x550A` for the pad behind it.
8. **The guide, the architecture and the concern:** the choice, GE-Proton with Steam Input off, and what a game gives each form.
9. **On hardware:** Cyberpunk 2077 under GE-Proton, Steam Input off, a DualSense on Bluetooth behind a setup's Bluetooth virtual DualSense, at the desk; then the same through a Moonshine stream to Moonlight V+.

## Not in it

- A game's haptics to a pad on USB behind the virtual DualSense: [the idea](../ideas/virtual-dualsense-haptics-to-usb-pads.md).
- The speaker's sound a game writes to the virtual DualSense: [the idea](../ideas/virtual-dualsense-game-speaker.md).
- Valve's Proton, past reading whether it has the way.

## On hardware

On 2026-12-27, the maintainer's machine on this branch as of `764280a5`, Moonshine on the fork's `vplus-haptics`, Cyberpunk 2077 under GE-Proton11-17 with Steam Input off, streamed to Moonlight V+ on a Galaxy Tab S8 Ultra with "DualSense system Bluetooth output" and "Allow experimental haptic protocols" on, each DualSense on the tablet's Bluetooth:

- **One DualSense, a disguise with "On Bluetooth": trigger effects and the game's haptics felt.** Moonshine logged the client's request for PCM. Turned on with the game running, from the USB form, which got none, the haptics came without a restart, GE-Proton taking the new pad as it came.
- **What GE-Proton made of the virtual pad,** by its log (`PROTON_LOG=+winebus,+hid,+mmdevapi`): "exposing Bluetooth DualSense 054c:0ce6 as a USB DualSense" for its raw node, a container from its address, `{0ce6054c-4254-02ca-55ca-e06d…}`, and an endpoint with it; 926 of the game's output reports translated to Bluetooth `0x31` in a minute; feature report `0x08` held back. The daemon's writer for each pad behind wrote some 93 haptics reports a second, by its thread's counts.
- **Two DualSenses on the tablet: neither felt anything, trigger effects included,** on either form. Moonshine logged no request for PCM in a session begun with two, though every hop to Moonshine's pads was seen to carry the game's reports. A second joining a session begun with one turned the first's haptics back into rumble, and gave the second nothing. The cause was Moonlight V+'s: its system Bluetooth output finds which paired device a DualSense is by an address Android shows only to an app with the legacy `BLUETOOTH` permission, which it can't hold, and without one took "the one DualSense"; with two, none. The org's fork matches each `InputDevice` to its paired device by its descriptor, the SHA-1 of its numbers and address ([CtrlAssist/moonlight-vplus#2](https://github.com/CtrlAssist/moonlight-vplus/pull/2)).
- **Two DualSenses on the tablet with that fork's build: trigger effects and the game's haptics felt on both.** Moonshine logged the request for PCM in a session begun with two, and both pads with their whole capabilities (`0x80bf`); the client logged authored PCM going to both.
- **At the desk, with no stream,** on 2026-12-28: a DualSense on Bluetooth to the computer, hidden by the hiding service, behind a disguise on Bluetooth, Cyberpunk 2077 under GE-Proton11-17 with Steam Input off: trigger effects and the game's haptics felt. GE-Proton exposed the virtual pad as a USB DualSense, made its container from the virtual pad's address, and translated 1268 of the game's output reports to `0x31`.

## Deviations

- **Another identity passes over `bluetooth`, where step 4 had it refused,** as the maintainer chose on 2026-12-27. A form writes every field whatever the identity, so a refusal would have made every form with another identity and the switch on a profile the daemon refuses. The Gyro choice is the same: only an identity with motion takes it.
- **`DualSenseData` is as it was, and the Bluetooth descriptor is always the shipped one,** where step 2 had the data take a pad on either bus. The copied data is kept on disk as a pad's on USB, and the firmware report it carries is the same on Bluetooth but for the checksum the emulator adds.
- **The virtual pad keeps its name on Bluetooth,** the one a DualSense has on USB, where a real one on Bluetooth is `DualSense Wireless Controller`. GE-Proton goes by the bus, the numbers and the address, not the name.
- **Steps two to five are one commit,** the change to how a virtual DualSense is made reaching from the device crate through the profile to the daemon at once.
- **A game's haptics are kept by the virtual pad and taken by the input thread,** as a virtual Steam Controller's haptic reports are, where step 5 had them handed out as a request: the input thread passes them on with where the profile has them come from, at its own turn.
- **Another haptics source is another start,** the virtual pad remade, as another bus is: the choice is given to the virtual pad as it is made, and the graph a running setup takes has nowhere to carry it.
- **The code branch is merged into the Moonshine plan's, [#120](https://github.com/CtrlAssist/CtrlAssist/pull/120),** as the maintainer chose on 2026-12-27, so that its harness, which is there, could check step 7, and the maintainer's machine, which builds that branch, could try it. Step 7's check is on that branch.
- **Step 3's test that makes a pad was run on the maintainer's machine, with their leave,** on 2026-12-27, Linux 7.3.9: the kernel's driver bound the Bluetooth form, its `uevent` said bus 5 and its address, a rumble came through `0x31` and a game's haptics through `0x32`.
