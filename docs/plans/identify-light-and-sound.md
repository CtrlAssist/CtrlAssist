# Identify by light and sound

## Goal

`identify` buzzes a pad so a person can tell which one it is. A buzz is missed on a pad that lies on a table, and says nothing across a room. A pad that has lights flashes them as well, and one that has a speaker plays a tone, so that one Identify does everything the pad can. On a setup's virtual pad the same is done as a game would do it, which shows where the profile sends a game's lights and sound as it already shows where it sends rumble.

## What it does

Asked of the maintainer, 2026-12-17.

- **One Identify does all the pad has:** the buzz, its lights and its speaker. The tray, the window and the terminal interface gain no entry. `ctrlassist identify` gains `--only`, a list of `buzz`, `light` and `sound`, to pick fewer.
- **For a pad no setup uses as for one a setup holds.** Telling pads apart matters most before a profile is started.
- **A free pad's player lights blink and its light bar is left alone;** a DualShock 4, having the bar alone, flashes that. A game or Steam can set a free pad's lights past its driver, and what the driver doesn't know can't be given back. A pad a setup holds flashes both, the output writer knowing what the games want of each.
- **The tone is two rising notes the daemon makes.** The desktop theme's sound in its place was chosen first and then [set aside](../ideas/identify-theme-sound.md), the made tone being good enough.
- **A virtual pad is lit and played to as a game would,** its lights set and a tone played into its sink, and the profile sends each where it sends a game's.
- **A DualSense's light bar, player lights and speaker, and a DualShock 4's light bar.** Every other pad keeps the buzz alone; [the rest](#which-pads) cost a new way in and are left for an idea doc when this plan retires.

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
- **The lights' pattern and the tone are fixed,** not the caller's: four blinks, as tried, a held pad's light bar in white, and two rising notes, 880 Hz and 1175 Hz in a third of a second, which the maintainer heard clean on both connections.
- **A free pad's raw node is taken open, from whoever can give it.** Today that is the daemon opening it by its path, which the seat user may do only where a rule says so, as Steam's does. The hiding service was chosen for where the daemon can't, and no rule of CtrlAssist's that gives the seat user the node, since every program of theirs would have it. It waits for the Moonshine work (#120), whose stream pads are closed to everyone and handed to the daemon open, raw node and all: a third giver, and the two are to be built as one. Until then a free pad the daemon can't open keeps the buzz, and the tone on USB.
- **A free DualSense's tone goes the way a setup's sound does:** into its card through PipeWire on USB, by reports on Bluetooth.
- **Everything goes back to what it was.** The lights to the games' or the driver's, the speaker to the game's sound, as the buzz gives way to the games' rumble.
- **No new timeout.** The duration is the caller's, as the buzz's is.
- **The tone is quiet and short.** A pad's speaker is close to a person's hands and may be in another room.

## Open

- **A game reading a free pad meanwhile:** untried. Neither the driver nor Steam was disturbed.
- **Playing into a card through PipeWire:** the daemon only records from its PulseAudio server today; the `pulseaudio` crate is to be tried for playing.
- **What the hiding service's request is:** a node handed over, as for a pad to hide, or the report written by the service.
- **What the pad's state says:** whether `rumble` becomes what a pad can be identified by, so a client can say "flash" for a pad that can't buzz.

## Findings

### A free DualSense on USB, lit and played to

2026-12-17, the maintainer's DualSense on USB, used by no setup, on Linux 7.3.8, with Steam running and a setup running with other pads. Throwaway programs, kept nowhere.

- **Its lights flash by its raw node.** Output report `0x02` with the light bar and the player lights claimed (`0x14` in the second flag byte), white and all five, then off, four times: the maintainer saw both flash.
- **Its driver isn't disturbed.** `playstation` stayed bound, the pad kept its four input devices under the same numbers, and its input reports went on arriving. Steam showed nothing.
- **The driver doesn't see the write.** Its LED class said afterwards what it said before (the light bar off, player lights 2 and 4). Written back by the same report, the pad looked to the maintainer as it had: the lights are given back as the output writer gives a hidden pad's back.
- **A tone into its card is heard.** 0.35 s of 880 Hz at a quarter of full scale, played into the card's sink by `pw-play`: clear, and loud enough. No setup had the pad, so nothing else was playing to it.
- **The node was the seat user's by another package's rule,** not CtrlAssist's; without that rule the hiding service's group alone has it.

Not tried: a game reading the pad meanwhile; a pad whose lights Steam or a game had set, which the driver's LED class wouldn't say and which couldn't then be given back; Bluetooth; a machine where the seat user can't open the node; a DualShock 4.

### A free DualSense on Bluetooth, lit and played to

2026-12-17, a second DualSense of the maintainer's, on Bluetooth, free once the setup that had it was stopped; the node again the seat user's by another package's rule.

- **Its player lights blink by its raw node, the light bar left alone.** Output report `0x31` with the player lights alone claimed (`0x10` in the second flag byte), all five and then none, four times, and then the driver's (the middle one): the maintainer saw them blink and go back, the light bar as it was, and found it clear enough to tell the pad by.
- **A tone by reports is heard clean.** The pad routed to its speaker by the report the output writer sends, then 34 reports `0x36` 10.67 ms apart, each a frame from the daemon's encoder: 880 Hz and then 1175 Hz, 0.35 s in all, at a quarter of full scale. Both notes, clean, at a good volume.
- **Its driver isn't disturbed** here either: bound, the same three input devices, its input reports arriving.
- **The route is left as it was set,** the speaker at the volume the report gave, as a setup leaves it: the driver keeps no state of it to put back.

### Sound themes

The maintainer asked whether the tone could be a desktop's own sound. Desktops ship them: the freedesktop sound theme specification, with themes under `share/sounds/<theme>/stereo/` and names from the sound naming specification (`bell`, `device-added`, `message`). This machine has `freedesktop` and KDE's `ocean`, each sound an Ogg Vorbis file at 48 kHz.

- **For:** a sound the person already knows, in the desktop's own style, and none of CtrlAssist's to make or license.
- **Against:** a Vorbis decoder is a new dependency; which theme is in use is each desktop's own setting (KDE's `kdeglobals`, GNOME's `gsettings`), and a daemon with no desktop has none; the sound differs by machine and may be long or faint; and the Flatpak sees the runtime's theme, not the host's.
- **A made tone** needs none of that and is the same everywhere.
- **Chosen by the maintainer:** the theme's where it is found, the made tone where it isn't; and then, the made tone heard, [the theme's set aside](../ideas/identify-theme-sound.md).

## Steps

Each with its tests; what only a pad can show is the maintainer's at the end.

1. This plan, and the spike: a free DualSense's lights and tone by its raw node, on [USB](#a-free-dualsense-on-usb-lit-and-played-to) and [Bluetooth](#a-free-dualsense-on-bluetooth-lit-and-played-to). Done.
2. **The request.** `IdentifyRequest` with the signals asked for; the clients ask for all, `ctrlassist identify` has its flag, the reference regenerated. The daemon still only buzzes. Built.
3. **A held pad's lights.** The input thread's buzz becomes an identify: for its duration the output writer blinks a DualSense's light bar and player lights and a DualShock 4's light bar over what the games want, then goes back to that. Built.
4. **The made tone, to a held pad and a virtual pad.** Two notes made in the daemon and played into a setup's sink as a game's sound, so that the profile routes it; a virtual pad's lights set as a game sets them. Built.
5. **A free pad's lights.** Its raw node opened by the daemon, or asked of the hiding service; the player lights blinked and the driver's given back; a DualShock 4's light bar. Built where the daemon can open the node; asking the hiding service is owed.
6. **A free pad's tone.** Into its card on USB, by reports on Bluetooth, with the route its speaker needs. Built.
7. **What a pad says it can be identified by,** in the daemon's state, and the tray's, the window's and the terminal interface's words for it; the templates extracted. Built.
8. The architecture, the guide, and the idea doc for the other families' lights. The maintainer's look and listen on both pads, in and out of a setup, and with a game reading a free pad. Done, with [the idea doc](../ideas/identify-lights-of-other-pads.md); the maintainer saw and heard it on both pads.

## State

Built, 2026-12-18, and every gate and the whole test suite passed with it: lights and the tone for a pad in a running setup, a virtual pad and a free pad, each given back as it was, seen and heard by the maintainer on a DualSense on USB and on Bluetooth; a pad's published `identify` and the clients' words, which they read; the architecture, the guide and its pictures; and a pad picked for a part of a profile identified as the pick is kept, tested with a fake pad's motors in the tray and the terminal interface. The plan is held open by one thing: who gives the daemon a free pad's raw node where it can't open it. That waits for the Moonshine work to merge, by the maintainer's choice, and is built with it.

One pull request, a draft once a held pad's lights work.

## Known limits

From the review of the change, left by the maintainer's choice on 2026-12-18.

- **Two identifies of one pad at once share an end.** A pad has one end for its buzz and its blinking, which the later identify sets: a virtual pad told apart while a pad behind it is being told apart cuts that pad's buzz short, or stretches it. Putting it right is an end for each, in the input thread.
- **The tone is played as far as it can be, and isn't waited for.** `identify` answers once the first of what it does has begun; the tone goes on a thread of its own, and one that can't be played, as with no PulseAudio server of PipeWire's, is said in the log. A pad told by its speaker alone is then answered as told, in silence, and a DualSense with no rumble is said to have something to be told by on the strength of it.
- **Which of a virtual pad's pads blink isn't known to the daemon.** Asked by its lights alone it is refused where its setup has no pad hidden whose lights are written; where it has one that its feedback doesn't reach now, as with the rumble sent to neither, it is answered as told and nothing blinks.

## Deviations

- **A fed pad plays one tone at a time, and one asked for while another plays takes its place,** the one playing fading out over a block and two of silence, some 30 ms, before the next begins. Each tone is encoded as one sound from its start, and two given to a pad at once reached it as blocks of two sounds in turn, which broke up: heard by the maintainer on a DualSense on Bluetooth on 2026-12-18, once a pick identified its pad and tones came closer together. A tone into a sink is left as it was, PipeWire mixing those that overlap.
- **A pad picked for a part of a profile is identified as the pick is kept,** in the window, the tray and the terminal interface, added by the maintainer on 2026-12-18 so that a pick can be checked against the pad in hand, two pads of one name above all. It is the clients' doing, by the `identify` they already ask, for the button's 600 ms: the pad picked alone where the pick made two change places, and only one that is connected and has something to be told by; one that then won't be identified is no failure of the pick. A pad in another running setup is signaled all the same. The command line has no pick of a pad to do it on: `select` moves a running setup's node, and a profile is kept there as a whole file. [Saying each pad's part](../ideas/identify-by-role.md) is an idea.
- **What tells a virtual pad's pads apart is the Moonshine work's command,** `BuzzSink`, with a level that may be none and whether to blink, and the daemon opens a free pad's event node and its raw node each in a function of its own: so that work, which buzzes a stream's pads by what was handed over, has one place to add that to each. Reconciled on 2026-12-18, this merging first.
- **The theme's sound is set aside** as an idea, by the maintainer on 2026-12-18, once the made tone was heard on every kind of pad.
- **The blinks are 150 ms on and 150 ms off for the caller's duration,** where the spike's were four of 250 ms: the clients ask for 600 ms, the buzz's length, which is two blinks at that pace and one at the spike's.
- **A refusal of its own,** `nothing-to-identify-by`, for a pad that has none of what was asked; `pad-without-rumble` stays for one asked by its buzz that has neither a buzz nor lights.
- **A virtual pad's lights aren't set as a game sets them:** the input thread blinks the pads its feedback goes to, which is where a game's lights go, each given back what it had. A report written to the virtual pad as a game's would have stayed as the games' lights after.
- **A free pad whose raw node is open is buzzed there too,** and not by its driver's effect: a DualSense takes a report without rumble as the rumble's end, so the first blink would have cut the driver's buzz short.
- **A tone for a pad a setup feeds is given to the pad's feed beside the game's sound,** block for block, and not mixed with it: while a game plays through the pad the two break each other up for the third of a second.
- **A pad on USB is found its sink by its sound card's number,** asked of PipeWire's PulseAudio server, which also plays it: no PipeWire session of the daemon's runs while no setup has audio.
- **Whether a held pad has lights is taken from its model and its being hidden,** not from the pad: a hidden DualSense whose raw node couldn't be opened, which is warned of, is said to blink and doesn't. What a pad says it can be identified by, a later step, is where the pad itself is asked.
