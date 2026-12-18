# Identify by light and sound

## Goal

`identify` buzzes a pad so a person can tell which one it is. A buzz is missed on a pad that lies on a table, and says nothing across a room. A pad that has lights flashes them as well, and one that has a speaker plays a tone, so that one Identify does everything the pad can. On a setup's virtual pad the same is done as a game would do it, which shows where the profile sends a game's lights and sound as it already shows where it sends rumble.

## What it does

Asked of the maintainer, 2026-12-17.

- **One Identify does all the pad has:** the buzz, its lights and its speaker. The tray, the window and the terminal interface gain no entry. `ctrlassist identify` gains a flag to pick fewer.
- **For a pad no setup uses as for one a setup holds.** Telling pads apart matters most before a profile is started.
- **A virtual pad is lit and played to as a game would,** its lights set and a tone played into its sink, and the profile sends each where it sends a game's.
- **Which pads' lights and speakers** is open: see [Which pads](#which-pads).

## What is there today

- **The rpc** takes a pad and a duration, `IdentifyRequest { pad, millis }`, and answers once the motors run.
- **A pad a setup holds** is buzzed by the input thread (`Command::Buzz`): for the duration the buzz outranks what the games want, and then the pad goes back to that.
- **A free pad** is buzzed through its event node by the reactor, a force-feedback effect of the kernel driver's. The reactor doesn't open a free pad's raw node, on the ground that it would take the pad's joystick from games; that is true of a Steam Controller and untried for a DualSense, whose driver stays bound while another program writes its raw node.
- **A virtual pad** is rumbled on its own event node.
- **A hidden DualSense's or DualShock 4's lights** are already the output writer's: it sends the games' and gives back the driver's, read from sysfs (`Kind::driver_lights`). A hidden DualSense's sound on Bluetooth is the audio thread's, by reports; on USB it is PipeWire's, by the pad's card.
- **A pad says whether it can be buzzed** in the daemon's state (`rumble`), and the clients show why not in place of Identify.

## Which pads

Read from the kernel's drivers (Linux master, 2026-12-17) and this machine; nothing here was tried on a pad.

| Family | Lights | The driver's own way | By its raw node | Speaker |
| --- | --- | --- | --- | --- |
| DualSense (`hid-playstation`) | A light bar in color, five player lights, the mute light | LED class: `<input>:rgb:indicator`, `<input>:white:player-1` to `5` | The output report CtrlAssist already writes | Yes: a card on USB, reports on Bluetooth |
| DualShock 4 (`hid-playstation`) | A light bar in color | LED class, with the kernel's blink | The output report CtrlAssist already writes | Yes, by another protocol, which the audio plan left out |
| Switch Pro, Joy-Cons (`hid-nintendo`) | Four player lights, a home light on some | LED class | A subcommand, not written by CtrlAssist today | None |
| DualShock 3 (`hid-sony`) | Four player lights | LED class, `::sony1` to `4`, with blink | An output report, not written today | None |
| Xbox 360 (`xpad`) | The ring of four | LED class, `xpad<n>`, with patterns that blink | None: no raw node | None |
| Xbox One and Series (`xpad`, `xpadneo`, `xone`) | The Xbox button, not the kernel's to set | None in `xpad` | — | None |
| Steam Controller (`hid-steam`) | The Steam button's brightness | None | A setting report | None of its own; the first model plays tunes on its haptics |
| Wii Remote (`hid-wiimote`) | Four player lights | LED class | — | A speaker the driver doesn't play |

- **The LED class is root's.** Every `brightness` file under `/sys/class/leds` here is `root:root 0644`, and `uaccess` doesn't reach sysfs attributes. Writing one takes a udev rule that hands the file to a group as it appears, as the hiding service's rule already does for a pad's `uevent`, and then the hiding service to write it or a group the seat user is in.
- **A raw node is the seat user's only where another package's rule says so.** CtrlAssist's rules give the seat user a Steam Controller's raw node and give a `playstation` pad's to the hiding service's group. This machine's DualSense is also the seat user's, by a rule that isn't CtrlAssist's (Steam's, most likely). So a free DualSense's raw node can be opened by the daemon on some machines and by the hiding service on all that have it.
- **What is cheap:** a DualSense's and a DualShock 4's lights, and a DualSense's speaker. The reports, the writer that gives the driver's lights back, the tone's way to the pad on both connections: all are built.
- **What costs a new way in:** every other family's lights, by the LED class and a udev rule, or by a raw-node report CtrlAssist doesn't write yet. None has a pad here to try it on but the Steam Controller.

## Decisions

- **One rpc, with what to use in the request.** `IdentifyRequest` gains the set of signals asked for, required, as every new wire field is; the clients ask for all. What a pad lacks is left out without an error; a pad that has none of what was asked is refused as one that can't be buzzed is today.
- **The reply goes once the first signal runs,** as now.
- **The lights' pattern and the tone are fixed,** not the caller's: a flash that reads as "this one" whatever color the pad had, and a short tone that is plainly not a game's. Both to be chosen on the maintainer's pad.
- **Everything goes back to what it was.** The lights to the games' or the driver's, the speaker to the game's sound, as the buzz gives way to the games' rumble.
- **No new timeout.** The duration is the caller's, as the buzz's is.
- **The tone is quiet and short by default.** A pad's speaker is close to a person's hands and may be in another room.

## Open

- **Which pads,** above: the DualSense and the DualShock 4 alone, or a way into the LED class for the rest.
- **A free pad's raw node:** whether writing a free DualSense's lights and sound through its raw node disturbs a game that reads it, its driver or Steam, and who opens the node where the seat user can't. A spike.
- **A free DualSense's tone on USB:** played into its card through PipeWire, which the daemon only records from today.
- **What the pad's state says:** whether `rumble` becomes what a pad can be identified by, so a client can say "flash" for a pad that can't buzz.

## Steps

To be written once the two spikes are in and which pads is decided.

1. This plan.
2. Spike: a free DualSense's lights and tone by its raw node, with a game and with Steam reading the pad. Stop for the maintainer.
3. Spike, if the rest are wanted: an LED-class light written by a group, on a fake pad and the kernel's own driver. Stop for the maintainer.

## State

Planned, 2026-12-17. Nothing is built. Next: the maintainer's choice of pads, then the first spike.

## Deviations

None yet.
