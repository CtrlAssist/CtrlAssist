# A pad's battery, carried to its virtual pad and shown

## State

Written 2026-12-19, on `feat/pad-battery`. Nothing is built but a throwaway, `spike/bluetooth-battery`. Its findings are under What was found: Steam draws a battery for a fake DualSense on Bluetooth and never reads its level, and the kernel's patch announces a change as it should. A virtual DualSense on Bluetooth is held back from the build until one more look: a capture of a real DualSense's Bluetooth traffic as it connects with Steam open, set beside what the fake was asked and sent. If that doesn't say what Steam reads, it leaves this plan for an idea, with the research into what games make of a DualSense on Bluetooth, which is not written here. Next action: that capture, by the maintainer as root; then the maintainer's read of this plan before any code. The rest of the build, from the second step, waits on neither.

## Goal

A virtual pad says what its pads' batteries say, where a player looks for it, Steam's list among them, and CtrlAssist shows each pad's battery itself.

Today a virtual DualSense's report says a full battery on a USB cable whatever is behind it, so a game's low-battery warning, Steam's battery icon and the desktop's own list are wrong or missing for the pad a person is in fact playing on. A player who only sees the virtual pad learns their pad is empty when it switches off.

## What was found

**On the maintainer's machine, 2026-12-19,** Linux 7.3.9, two DualSenses on Bluetooth in the default profile, Visible, with a virtual DualSense as its identity and Steam running. The kernel had three batteries, which UPower listed the same:

| Pad | `status` | `capacity` |
|---|---|---|
| The virtual DualSense (`02:ca:55:…`, bus 3) | Full | 100 |
| A real one (bus 5) | Discharging | 15 |
| The other (bus 5) | Discharging | 95 |

Steam showed a battery icon for each real pad and none for the virtual one.

**Steam shows a battery only for a pad it takes for wireless,** by what the maintainer then tried: one DualSense moved to a USB cable into the machine, the other left on Bluetooth and put on a charger that carries no data, and the profile restarted. Steam showed an icon for the one on Bluetooth alone: none for the real pad on its cable, and none for the virtual one. So a real DualSense on USB is treated as the virtual one is, and charging doesn't hide the icon. The maintainer also recalls, from a Moonshine stream (#120), Steam showing a battery for the stream's own DualSenses, a client's pads over Moonlight, and none for the virtual pad CtrlAssist made beside them; that is a recollection, not a run recorded.

**Steam shows a battery for a made-up DualSense that says it is on Bluetooth,** tried the same day with a throwaway on the local branch `spike/bluetooth-battery` (`c8ebb2a`): the test crate's fake Bluetooth DualSense, through uhid on bus 5 with a made-up address, sending report `0x31` as a pad at rest does with its checksum and a battery byte of our choosing. The kernel's driver bound it and said what the byte said, Discharging at 15 and then at 55. Steam opened its raw node at once. With every real pad disconnected and the fake at 55, Steam showed one battery icon, which the maintainer read as high; with the fake ended, and only the virtual DualSense on USB left, it showed none. So the icon follows the bus the pad says it is on, and nothing of the pad being real. Not established: how closely the icon follows the level (with the fake at 15 and a real pad on Bluetooth charging at 25, the maintainer saw one icon low and one high, and which was which wasn't told apart); what a game or SDL's probe makes of the fake; and anything of a virtual pad the daemon makes that way, which was not built.

**The kernel's silence was seen too.** With udev listened to for four minutes, the maintainer plugged a charger with no data into a DualSense on Bluetooth and pulled it, several times: the kernel's `status` for it went between Charging and Discharging five times, and udev sent no event for it. The only battery events were the fake's, as it was made and removed.

**That silence is known, and mended for the PlayStation driver from Linux 7.5,** by a read-only research agent's report of 2026-12-19. A patch, "HID: playstation: notify power supply core of battery changes" (Sean Seymour, posted 2026-12-01, [on patchwork](https://patchwork.kernel.org/project/linux-input/patch/20261130-playstation-battery-uevent-v1-1-717657f5ea2b@seanjseymour.com/), which was read here), has the driver compare each report's level and state with the last and call `power_supply_changed` when they differ, for a DualSense and a DualShock 4. By the agent's reading, not checked here, the lists being closed to this machine: Sony's maintainer approved it, it was applied to the HID tree as `36c784fd44` on `for-7.5/playstation`, it carries no tag for the stable kernels, and it is not in mainline as of 7.4-rc7. `hid-sony` and `hid-nintendo` stay silent, with no patch seen. The power supply core has no other way to tell a listener: no `sysfs_notify`, so a `poll` on `capacity` never wakes.

**The patch does it, on the maintainer's machine,** 2026-12-19: `hid-playstation.ko` built alone with the patch against the running 7.3.9 and loaded by hand in the stock module's place, every PlayStation pad disconnected first, since udev loads the stock one again the moment a pad loses its driver. A DualSense connected over Bluetooth then gave two change events 5 ms apart, the core's own at registering and the driver's for its first reading; and a charger with no data put in and pulled five times gave five change events, each within the two seconds between this record's readings of `status` going between Charging and Discharging. The stock module gave none for the same. The build is in the maintainer's drafts, outside this repository.

**Steam draws the fake's battery and never reads its level,** which corrects what the first look seemed to say. Through an afternoon of looks the fake's icon was full: at 5, 15, 25 and 55; with a real pad's whole report sent back and only the battery byte changed; with the real pad's firmware report; with the count in the report's second byte and its 32-bit packet count going up as a real pad's were read to; and with the level going between 15 and 85 every 20 s, which the kernel followed. A real DualSense on Bluetooth was drawn at its level just after its own connecting, each time; its icon went back to full whenever another pad came or went, and was put right again by its next connecting or, once, perhaps by its level moving. What is left unlike between the two, of what was read: eight bytes near the end of a real pad's report, 57 to 64, wholly different in each, which the fake repeats; they are not shown to matter. Not looked at: what Steam writes to a real pad, which would take a capture of its Bluetooth traffic; and SDL's probe on the fake, which by SDL's source would read its level. The throwaway is `cd8a220` on `spike/bluetooth-battery`.

**How others learn of a level,** by the same report. UPower reads such a battery every 30 s (`UP_DAEMON_SHORT_TIMEOUT`, set for a supply of a device in `src/linux/up-device-supply.c`) and at udev's change events; KDE has its batteries from UPower alone. SDL's evdev backend knows no battery: a DualSense's comes only from its HIDAPI driver reading the raw report, sent on when it changes. Steam is closed, and is taken to read the raw report as SDL does, which the fake's raw node opened by Steam fits.

**A DualSense's report carries its battery in one byte,** `status[0]`, byte 53 of the USB report: the level in the low four bits, 0 to 10, and the charging state in the high four (0 discharging, 1 charging, 2 full, `0xa` and `0xb` not charging for voltage or temperature, `0xf` an error). The kernel's driver (`dualsense_parse_report` in `drivers/hid/hid-playstation.c`) and SDL (`SDL_hidapi_ps5.c`) read it alike: a level is `level * 10 + 5` percent, 100 at most, and full is 100. The virtual pad sends `0x2a`, full at level 10 (`input_report` in `crates/ctrlassist-device/src/dualsense.rs`). SDL reports a battery for a DualSense on USB as on Bluetooth.

**Every gamepad driver that knows a battery registers a `power_supply`** under the pad's HID device, readable by anyone, hidden pad or not: `playstation` for a DualSense and a DualShock 4, `hid-steam` for a Steam Controller, and the generic HID code (`hid-input.c`) for any pad whose descriptor declares one, an Xbox pad on Bluetooth among them. A pad through uinput has none, and nothing lets one be made for it.

**Not every driver says when it changes.** `hid-steam` and the generic HID code call `power_supply_changed`, which udev passes on as a change event. `playstation` never does: it keeps the latest level and answers when asked, so nothing tells a listener that a DualSense's level moved. UPower polls for it.

**The daemon already reads the report the level is in,** for a PlayStation pad it has the raw node of: a hidden one's, for motion and the touchpad (`crates/ctrlassist-device/src/motion.rs`). And it already parses a held Steam Controller's battery report (`Battery` in `crates/ctrlassist-device/src/steam.rs`) and drops it. A virtual Steam Controller declares the battery report and never sends one.

## Decisions

Each is the maintainer's, of 2026-12-19, unless marked proposed.

1. **A virtual pad says the lowest of its pads' levels:** the pad nearest empty is the one that will drop out first, so the warning is for it. It says charging only when every one of its pads with a battery is charging or full, and full only when all are full.
2. **A pad with no battery is left out of that.** A setup none of whose pads has one says what a virtual pad says today, full on a cable. (Proposed.)
3. **In scope:** a virtual DualSense's battery; a virtual Steam Controller's; the level read from any real pad the kernel gives a battery; and each pad's battery shown by CtrlAssist itself. A virtual DualSense that says it is on Bluetooth was taken in on 2026-12-19, on the first look at Steam, and is held back since the looks that followed: it stays only if Steam is found to read its level.
4. **A virtual pad made through uinput has no battery,** the generic and Xbox identities, and none can be given it. The guide says so. (Proposed.)
5. **The kernel's `power_supply` is the one place a level is read from,** for every kind of pad: one reader, and the driver's own reading of each pad's report. A PlayStation pad's raw report and a Steam Controller's battery report, where a setup has them, are used only as the cue that the level changed, and the value is still the kernel's. (Proposed; see the first open question for the pads with no cue.)
6. **The daemon works the level out, not the input thread.** A level changes a few times an hour. The control side reads each pad's, publishes it, takes the lowest for each setup and hands that to the setup's virtual pad as it hands any setting, to go in the next report. Nothing is read from sysfs on the input thread. (Proposed.)
7. **On the wire a pad's battery is a field of the published pad,** `battery`, a percentage and a state (discharging, charging, full, not charging), or nothing for a pad without one; plain and always present, as new fields are. (Proposed.)
8. **Where it is shown:** the Pads page of the window, the terminal interface's Pads, and `ctrlassist pads` with its `--json`, and the tray's **Pads** submenu, each beside the pad it is of. A virtual pad listed there shows what it says. (Proposed; see the open questions.)
9. **A level is read when udev says it changed, and at the moments that already happen:** as a pad connects, as a setup with it starts or changes, and as a client asks. No period of the daemon's own and no UPower. For a PlayStation pad no setup holds, that leaves a kernel before 7.5 with a level as old as the last of those moments, which the maintainer accepts: older kernels are not a concern here, and the driver's patch is to be tried on the maintainer's machine.
10. **The drivers that never announce,** `hid-nintendo` and `hid-sony`, get the same and a concern filed with the build; nobody here has such a pad.

## Open questions

For the maintainer. The first, second and fourth are answered; the sixth decides the shape of the build.

1. **Answered, 2026-12-19: at udev's change events and the moments that already happen** (the ninth decision). The ways weighed:
   - *Read at the moments that already happen:* as the pad connects, as a setup with it starts or changes, and as a client asks. Between those the level is as old as the last one. No timer.
   - *Listen to UPower,* which polls and says when a level moved. No timer of CtrlAssist's own, but the daemon gains a D-Bus connection and a level that goes stale where UPower isn't running.
   - *A period of the daemon's own,* a read of one small file a pad every so many minutes. The simplest, and a new duration, which the conventions call a smell.
   - *Open the raw node of such a pad just to watch it,* where the seat user can. That is a second reader of a pad nobody asked to be read.
2. **Answered, 2026-12-19: Steam's icon won't come from the level alone.** Steam shows no battery for a DualSense on USB, real or virtual (above). A right level in the report reaches a game, SDL, the kernel and the desktop, and not Steam's icon. The way to that would be a virtual DualSense that says it is on Bluetooth: another descriptor, another report with a checksum, and another route for its sound, a plan of its own. The maintainer chose to try that first and took it into this plan (the third decision) on the first look, which said Steam would show it; the looks since say it would show an icon that stays full (above), so whether it stays in the plan is open again.
3. **The desktop will warn twice; to be decided after the trial.** KDE lists the virtual pad's battery beside the real ones', by the kernel's device ([the PlayStation identity](../architecture.md#the-playstation-identity) names it a side effect). At the lowest pad's level it will say low for the real pad and again for the virtual one. Accept it, or look for a way to mark the virtual one's as not a battery of its own.
4. **Answered, 2026-12-19: nothing is said here when a pad in a running setup gets low;** a notification from the tray is filed as an idea, with the build.
5. **A level over the wire each time it moves,** or only its tens? A DualSense's own moves in tens; a Steam Controller's and a generic HID pad's in ones. Proposed: as the kernel says it, the published pad changing at most as often as the kernel's value.
6. **When does a virtual DualSense say Bluetooth?** Always; when a pad behind it is on its battery, and USB when all are on cables; or by a key of the profile. What decides it is what a game makes of a DualSense on Bluetooth: by what is commonly said, and not checked here, PC games offer a DualSense's audio haptics, and some its adaptive triggers, only on a cable, and Cyberpunk 2077 under Proton was seen to give the virtual one on USB its sound, haptics and triggers ([the audio plan](pad-audio.md)). The first step tries it. The pad's own sound is not at issue: a virtual pad's speaker and microphone are PipeWire nodes the daemon makes, whatever bus the pad says.
7. **Whose descriptor does it present?** The one shipped is a retail DualSense's over USB; over Bluetooth a pad's is another. Either one read from the maintainer's pad over Bluetooth is shipped beside it, or one is written that declares the same reports, as the test crate's fake does, which the kernel's driver and Steam both took.

## Steps

Each is a commit or a few, verified as said. The first is trials and ends in findings for the maintainer before anything is built on them.

1. **What a pad on Bluetooth gains and costs, tried by hand,** with throwaways on `spike/bluetooth-battery`. Done, and under What was found: Steam's icon for the fake at several levels, and the driver's patch on the maintainer's kernel. Left: a capture of a real DualSense's Bluetooth traffic with Steam open (`btmon`), for what Steam asks of it and sends it. Not done, and done only if a virtual DualSense on Bluetooth stays: the daemon's own virtual DualSense made to say Bluetooth, and Cyberpunk 2077 played on it. Not merged.
2. **A pad's battery, read and published.** The device crate finds the `power_supply` under a pad's HID device and reads it; the daemon reads it as a pad connects and at udev's change events for it, and publishes it in the pad. Verified by a test on a `FakeDualSense`, whose report the kernel's driver reads the level from, and on a fake pad with none; the protocol's and the SDK's tests for the field.
3. **The cue from a held pad.** The input thread says when a PlayStation pad's battery byte, or a Steam Controller's battery report, differs from the last, and the daemon reads the level again then. Verified on a `FakeDualSense` whose level is changed as a setup holds it, the published pad following.
4. **The moments that already happen,** for a pad with no cue: its level read again as a setup with it starts or changes and as a client asks for the pads. Verified by a test that changes a fake's level with no event and asks.
5. **A setup's level in a virtual DualSense's report.** The lowest by the first decision, handed to the virtual pad and written in byte 53 of each report from then on. Verified by unit tests of the byte for each state, and end to end on fakes: the virtual pad's own `power_supply`, read back, says the level and state of the lower of two `FakeDualSense`s behind it.
6. **A virtual DualSense on Bluetooth, only if it stays in this plan** (the third decision), and then as the sixth open question is decided: its descriptor, its input report as `0x31` with its tag and checksum, its feature reports checksummed, a game's output report read in the Bluetooth layout beside the USB one, and making it without the answer the driver gives a pad on USB alone. Verified by the device crate's tests of each report against the kernel's driver bound to it, by SDL's probe in the virtual machine check, and on hardware by Steam's icon.
7. **A virtual Steam Controller's battery report.** Sent as the level changes and as the pad is made, in the layout the driver reads. Verified where the Steam Controller tests run, by the virtual pad's `power_supply`.
8. **The clients.** `ctrlassist pads` and its JSON, the window's Pads page, the terminal interface's Pads, the tray's Pads submenu; the strings extracted. Verified by each client's tests and a picture of the page.
9. **The guide and the architecture.** What a virtual pad says of its battery and where a level is seen; the PlayStation identity's bullet; what wasn't tried, as concerns.

### On hardware

Owed after the build, on the maintainer's DualSenses: a pad run down as it plays behind a virtual one, the level following in Steam or a game; a pad put on its cable mid-game; and a Steam Controller, which nobody here has.

## Deviations

None yet.
