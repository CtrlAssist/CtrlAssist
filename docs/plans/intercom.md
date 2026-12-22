# An intercom between players

## State

- **Status:** asked for by the maintainer on 2026-12-21, researched, decided and approved that day, and its spike run the same day on one DualSense on USB, the maintainer listening and handling the pad. Nothing is built, and **the build is held**, the maintainer's choice that day, until the delay the spike found is chased: a pad's microphone reaches its own headphones through PipeWire in 220 ms at the default quantum and 156 at the least, most of it the pad's own ([a concern](../concerns/dualsense-audio-delay-on-usb.md)). The same spike found, by the factory's test commands, that the pad can play its microphone into its own headphones in 12.6 ms, and has its microphone some 70 ms sooner than it gives it to a host ([an idea](../ideas/dualsense-sidetone-by-factory-command.md)). Thirty-three findings are written below, each as it was made; the first eleven and the two of the night's run were accepted by the maintainer that day.
- **Next action:** the maintainer's review of the last eleven findings, [the loop without the rule, heard](#heard-on-2026-12-22-the-loop-without-the-rule-and-the-pads-buffer-stepped-down-once-67-ms-still-late-and-clean), [the pops are the WirePlumber rule's](#found-on-2026-12-22-the-pops-are-the-wireplumber-rules-not-the-pads-with-apialsadisable-batch-pipewire-slips-samples-two-or-three-times-a-second), [the break made under PipeWire](#found-on-2026-12-22-the-break-made-under-pipewire-by-pausing-the-pads-node-the-whole-loop-at-43-ms-better-again-slightly-late-and-a-pop-every-ten-seconds), [the pad's 33 ms](#found-on-2026-12-22-the-pad-holds-33-ms-of-what-is-played-and-a-short-break-in-the-stream-empties-it-its-43-ms-become-12-at-will-with-no-factory-command), [the delay taken apart](#found-on-2026-12-22-the-delay-taken-apart-by-wire-and-on-the-usb-wire-the-host-some-4-ms-the-pad-43-out-and-24-in-by-its-soonest-microphone), [a WirePlumber rule](#found-on-2026-12-22-a-wireplumber-rule-takes-12-to-16-ms-off-the-hosts-part-the-loop-at-70-ms-with-apialsadisable-batch), [`80` on the pad's capture](#found-on-2026-12-22-80-on-the-pads-capture-is-the-microphone-75-ms-sooner-and-a-loop-through-pipewire-with-it-is-81-to-87-ms-late-but-tolerable), [the feature report `0x21`](#found-on-2026-12-22-the-feature-report-0x21-sets-the-microphones-gain-and-the-headphones-level-until-a-restart-and-no-target-of-it-is-a-sidetone), [no unnamed bit of the ordinary output report](#found-on-2026-12-22-no-unnamed-bit-of-the-pads-ordinary-output-report-is-a-sidetone), [the nineteenth place's mix measured](#found-on-2026-12-22-the-nineteenth-places-mix-measured-what-is-played-comes-back-chopped-at-125-hz-and-cut-near-115-khz-and-it-is-on-the-capture-too) and [the four sources from `44` to `4a`](#found-on-2026-12-22-the-four-sources-from-44-to-4a-are-no-microphone-in-an-ear-and-4as-quick-repeat-didnt-come-again): the table of routes is searched as far as is worth it and has no clean way to a voice with what is played; the codec's registers are closed. Then the delay over Bluetooth, with the branch of its microphone and this one in one tree, how to be settled first (a merge of that branch into this one is proposed; a rebase of the pushed branch would want a force-push); and the maintainer's two decisions below.
- **Open, for the maintainer:** whether the intercom is worth building for one room at the delay found, and whether sidetone is built at all, both to be decided from what is heard; a note for the kernel's driver's maintainers is drafted outside the repository for the maintainer to send or not.
- **As the machine was left on 2026-12-22:** the installed daemon, tray and window stopped since the spike began; the pad on a motherboard port with the tester between, restarted and whole, and the headset in its jack with its microphone in its earcups; that card's auto-mute off, its output on the line output at 15% and its input on the line input at 10%, where they were on, the headphones and the front microphone at 70%; a rule at `/run/udev/rules.d/72-dualsense-spike.rules`, gone at a reboot.
- **Owed on hardware:** the rest of [the spike](#spike-two-pads-on-usb): everything that wants two pads and two people, a second pad and another firmware for all of the above, and a headset other than the one used.
- **The spike's programs** are under `spikes/intercom/` on this branch, with a note of each run, and are removed by a commit of their own before the branch merges ([a deviation](#deviations)).

## Goal

Two players share one game, each with a pad in their hands and headphones in its jack, hearing the game through them. With closed headphones on, they can't hear each other across the room: the helper says "go left" and the player hears the game.

After this, a profile can open an intercom between its pads: each player's microphone is heard in the other's headphones, over the game's sound, for as long as the setup runs. Each player sets how loud the other is in their own ears, by a slider in the window that a running setup takes at once. And, if a spike shows it sounds right, each can turn up a sidetone, their own voice in their own ears, which closed headphones otherwise muffle.

For pads on USB first. A pad on Bluetooth is later steps, behind [its microphone](pad-audio.md#state).

## Decided

Each was the maintainer's choice on 2026-12-21, among options put to them.

- **The intercom is pad to pad, by the pads' own jacks.** A player's headphones are the ones in their pad, as [a pad's sound follows its jack](pad-audio.md#decided). A headset of its own on USB or Bluetooth is [another kind of end](#set-aside), not this plan.
- **It is designed for one room.** The players hear each other through the air too, a little, so a voice arrives twice; and one player's speaker can reach the other's microphone, which is [what the guard is for](#the-jack-guards-against-howl).
- **USB first, then Bluetooth as later steps of this plan,** as a pad's audio was built.
- **It is a key of its own, apart from `microphone`.** Who the game hears and who the players hear are two questions: a profile whose game hears only the primary still lets the two talk, and one microphone can feed both at once.
- **Always open.** No button is held to talk. A DualSense's own mute button silences its player, with its light.
- **Levels are kept in the profile and taken live.** The window's sliders write them, and a running setup takes the change without restarting, as it takes [any change that leaves its virtual pads alone](../architecture.md#control-plane).
- **Each player's levels are their own.** A level belongs to the listener: how loud the others are in my ears. Only whether there is an intercom is the setup's. Every product looked at does it so, and it costs the same PipeWire nodes as one level for everyone ([found](#a-gain-is-a-node-the-daemon-already-makes)).
- **The slider is a voice level, not a balance.** From silent, through the level the microphone gives, to a modest boost. The game's sound is left to the game's and the desktop's own volume. A balance between the two, as consoles have, would put a node on the game's path to each pad, where there is none; it is [set aside](#set-aside).
- **Sidetone has a level of its own, off unless turned up, and is built only if the spike passes it.** The spike measures its delay on two pads and the maintainer listens; they decide then.
- **Whether the intercom lowers PipeWire's quantum is the spike's to decide,** with delays and dropouts measured at three quanta.
- **Voices play only into headphones, never a pad's speaker.** Any microphone is taken, the built-in one too, so a player with plain earphones and no microphone on them can still talk.
- **The words are *intercom* and *sidetone*.** Both go into [the Terms table](../architecture.md#terms) with the step that first writes them in code. "Voice chat" and "party chat" suggest a network; the window's help can say of sidetone that it is hearing yourself.
- **Presets of two pads and the full form have it.** A preset of one pad to several virtual pads isn't given keys for it.
- **A disguise may have sidetone alone,** the maintainer "thinking yes": one player in closed headphones, hearing themselves, with no intercom. Held with the rest of sidetone until the spike, and until it is known whether [the pad can mix it itself](#what-delay-does-to-a-voice).
- **In an intercom of three pads or more, everyone hears everyone.** One intercom is one group, each pad hearing all the others at its own one level, and a pad is in one intercom at most.
- **A level is a fraction from 0 to 1.5, cubed into a gain.** `1.0` is the level the microphone gives, and the number becomes a gain by its cube, as the desktop's own volume does, so `0.5` sounds about half as loud; `1.5` is some 10 dB over. The config's other numbers are bare fractions too, and GNOME's and KDE's raised volumes stop at the same 150%. The window shows a percentage.
- **No quick switch.** The window's switch writes the profile and a running setup takes it live; a player's own mute is their pad's button. Nothing in the tray's menu and no button of a pad's.
- **On a kernel that doesn't report a USB pad's jack, the intercom is off for that pad and says why,** the project's floor staying where it is. The maintainer first chose to raise the floor past the case, to Ubuntu 26.04's, and on 2026-12-21 took this instead, on the condition that everything kept for an older version is indexed, to be pruned as a floor is raised: [platform-support.md](../platform-support.md), which has this case's row. Raising to Ubuntu 26.04's Linux 7.0 would have pruned little, the Steam Controller's 7.3 and the battery's 7.5 being above it.
- **A preset writes two maps of levels,** `intercom` and `sidetone`, each from `primary` and `assist` to a level. Being there is on. Chosen over a table with an `enabled` key, which would have kept the levels while off, been the format's first such key, and needed another spelling of sidetone for a disguise; and over flat keys, which the maintainer said look bad.
- **The pad's own sidetone is looked for on a pad:** the unnamed bits of its ordinary output report, and the factory test commands' audio path selector on one pad. As first decided, never a write to a codec's register; reads of the codec's registers, and then writes, are allowed since 2026-12-22 ([deviations](#deviations)). Never a command that keeps what it writes.

## Guardrails

- **Nothing of audio runs on the input thread,** as before.
- **No sample passes through the daemon for a pad on USB.** The intercom is PipeWire's nodes and links, as a pad's audio is.
- **No new timeouts.** So no noise gate and no ducking, each of which is a release time; and a jack's change is an event.
- **Everything goes with the daemon's connection.** Nothing the intercom makes in PipeWire may outlive a daemon that died.
- **Nothing a player hears changes while there is no intercom.** A profile without the key makes no node, asks no quantum and opens no jack.
- **Stop for the maintainer's review each time a spike finding is written.**

## What was found

By two research agents on 2026-12-21, one reading PipeWire 1.6's source, the pinned `pipewire-native` and this machine's running server (PipeWire 1.6.12, WirePlumber 0.5.19), the other the web. Each claim says how it is known.

### A gain is a node the daemon already makes

**A link has no volume and neither has a port,** read in the client's source: a link has no methods and a port only lists its parameters. So a level needs a node on the path.

**A null sink is one,** made by the call the audio thread makes its virtual pads' sinks with: an `adapter` over `support.null-audio-sink`. Microphones are linked to its input, where PipeWire sums them; its monitor is linked to a listener's card; and its `channelVolumes`, set through the node's `Props`, are applied to what the monitor gives, because the sinks are made with `monitor.channel-volumes` set. Read in `audioconvert.c`; the volume goes as high as ten times.

**The pinned client can set it, and never has.** `Node::set_param` is there and a `Props` object with `channelVolumes` can be built, read in the fork at the pinned revision. Nothing in the crate or its tests calls it, so the first call is the spike's.

**Two nodes for each player cover every level decided:** one that the other players' microphones are linked to, and one for the player's own. A level for each talker in each listener's ears would be a node for each pair, and is [set aside](#set-aside).

**Such a node adds no delay.** It is processed in the same cycle as the cards; [the engine spike](pad-audio.md#found-2026-12-13) measured a virtual sink and a link arriving on the same sample.

**It must be hidden, by its class.** PipeWire's PulseAudio server, and so the desktops' sound settings, list a node only where its `media.class` is exactly one of four, `Audio/Sink` among them, and WirePlumber chooses a default from the same lists; an adapter given no class takes `Audio/Sink`. So the intercom's nodes take a class of their own. Left visible, a desktop's slider would write the same volume the profile's level does. Read in source; whether WirePlumber then leaves such a node's ports as asked is the spike's.

### What was ruled out

| Way | Why not |
|---|---|
| The card's own mixer | One volume for all a card plays, the game's sound with it. The DualSense's USB descriptor has no mixer unit, so no path from its microphone to its headphones either. |
| PulseAudio's loopback module, asked of PipeWire's PulseAudio server | The module outlives the client that loaded it: a daemon that died would leave players talking. |
| `pw-loopback`, or a filter chain, as a child process | A process to keep, find the nodes of and clean up after, and a binary the Flatpak would have to bring. A filter chain's mixer is what a level for each talker would want. |
| The daemon as a PipeWire filter | The client has no data plane: no client node, no shared memory, no real-time thread. That is thousands of lines in libpipewire, and a stall in the daemon would then stall the game's sound. |
| The daemon mixing by the PulseAudio protocol | Tens of milliseconds of buffers each way. |

### The delay is the graph's and the cards'

Worked out from `alsa-pcm.c` and not measured: a microphone's sound reaches the other pad's headphones after two to three quanta and what the USB cards add themselves. At this machine's quantum of 1024 frames that is 45 to 65 ms; at 256, 12 to 16 ms; at 128, 6 to 9 ms.

**A node can ask for a lower quantum,** by its `node.latency`, and the whole group it runs in follows while it is there: the game's stream too. The server here allows down to 32.

**Two cards are two clocks already.** One card drives and the other follows through a resampler in its adapter, about half a millisecond; that is so today wherever one virtual pad's sound reaches two pads. The intercom adds no clock.

### What delay does to a voice

- **Another's voice, heard twice:** a copy that follows the first within 40 to 50 ms is heard as one sound with it (the precedence effect). So the intercom should pass at the default quantum, or near it.
- **One's own voice:** colored from 5 to 10 ms, "hollow" at 30 to 40 ms, and at 200 ms it disrupts speech. So sidetone at the default quantum would likely sound wrong, and is the reason it waits on the spike.
- **Why headsets do it in hardware:** an analog path has no delay. A DualSense has none that is known: no mixer unit in its USB descriptor, and no sidetone among the bits of its output report that anyone has named.
- **Sony's "Sidetone Volume" is the console's setting,** "not available for all headsets", and Sony's own headsets keep sidetone in the headset. So where Sony does it the headset mixes, which is no sign that the pad can; [whether it can](#whether-the-pad-can-mix-sidetone-itself) was looked into.

### Whether the pad can mix sidetone itself

Asked by the maintainer on 2026-12-21, Sony having a setting by that name, and researched that day from the web by an agent; nothing was written to a pad. A path in the pad would have no delay, would serve a pad on Bluetooth, and would leave the quantum alone. Kernel work could show such a path and couldn't make one.

**Very likely nothing a host can switch on, and what the hardware could do isn't known.**

- **No named bit is one.** The pad's audio settings as the community has them (DS5Dongle's and vDS's structures, the controllers wiki) are volumes, mutes, which microphone, echo and noise cancelling, the output path, what the two capture channels carry, the speaker's preamp and beam-forming. Apple's own DualSense driver has a field for each of those and none besides. A fork of DS5Dongle's that audited headsets says it outright: "Real sidetone has to happen in the controller; no public bit for it is known."
- **A few bits have no name:** the high four of [the second audio control](pad-audio.md#the-reports-byte-by-byte), the fourth value of the microphone's choice and of the capture channels' choice, and the targets of a feature report `0x21` beyond the speaker and the microphone. Nobody has published trying them.
- **The codec might have the path.** The pad's is a Realtek ALC5524, by iFixit's teardown, with no public datasheet; its relatives the kernel has drivers for (RT5682, RT5663) have a sidetone register. It runs firmware of its own behind the pad's processor, which would have to set such a path up.
- **The factory's test commands have a path selector,** by which a tester plays a tone to the headphones or the speaker, and raw reads and writes of the codec's registers. No microphone is documented as a source there, and nobody has tried one. The tone outlasts the program and ends when the pad reconnects; the register commands are listed by one project under what "can break audio subsystem", and the commands that keep what they write can end a pad.
- **Not found:** what a PS5 does for a plain headset in a pad's jack, and with what delay. That would settle it most cleanly: the setting offered there, and one's voice heard at once, would mean the pad mixes it.
- **Nobody has asked for it upstream:** nothing in the kernel's lists, alsa-ucm-conf, PipeWire or SDL.

So sidetone stays PipeWire's to carry, decided by the spike's measured delay, unless [the spike's safe tries](#spike-two-pads-on-usb) or a PS5 show a path.

### What others do

| | The feature | Its controls |
|---|---|---|
| PS5 | Party voice chat; "Sidetone Volume" | A balance between voice chat and other audio; a volume for each other player; sidetone a slider of its own, "not available for all headsets" |
| Xbox | "Headset chat mixer"; "Mic monitoring" | A balance; mic monitoring a slider of its own |
| SteelSeries, Astro | ChatMix; a balance dial | One game-to-chat balance |
| Discord | Voice | A volume for each user, to 200%; ducking of other programs, which people ask how to turn off |
| Aviation intercoms | Intercom | A volume for crew and one for passengers; an automatic squelch that "may clip syllables in a quiet area"; music lowered under speech |
| Motorcycle intercoms | Intercom | Sidetone off by default; voice activation in five steps |

Every one sets levels for the listener. None ties sidetone to the level of the others' voices. Sidetone defaults are off (Sena) or half (Logitech).

Not found: whether a PS5 gives sidetone to a headset in a DualSense's jack; any accessibility guidance about a helper in the same room. Xbox's accessibility guidelines ask for a volume and a mute for voice chat apart from other sound, which a level of its own is.

### The jack guards against howl

**What howl is here:** a pad with nothing in its jack plays the other player's voice on its speaker, the other's microphone hears that across the room and sends it back, and round it goes. The same loop closes through a pad's built-in microphone, a few centimeters from its own speaker. With headphones on, it can't.

**A pad says what is in its jack, as two things:** headphones, and a microphone. The kernel's driver gives both as switches on a "Headset Jack" input device for a pad on USB, since [Linux 6.18](../architecture.md#the-playstation-identity); for a pad on Bluetooth the daemon [reads the two bits itself](pad-audio.md#found-later-that-day-the-jack) already. So the guard is events, and waits on nothing. The daemon doesn't read a USB pad's jack today, and [can't open that device](#found-on-2026-12-21-the-jack-of-a-pad-on-usb-and-no-mixer-unit); the sound card and PipeWire say the same.

**Which kernel is to be checked:** the research read the sound card's own jack controls as arriving in 6.17 and the architecture has the driver's device from 6.18.

**On an older kernel the jack's device isn't there,** and [the intercom is off for that pad](#decided), the setup's state saying the kernel doesn't report the jack. The guide already asks Linux 6.18 of [a DualSense's audio on USB](../book/src/reference/requirements.md).

## The shape proposed

A proposal throughout, but where [Decided](#decided) says otherwise. Its words are for the maintainer to change.

### How a preset writes it

**Two maps of levels,** the maintainer's choice of 2026-12-21. A preset is otherwise flat: each key a word or a value at the top, a key left out being off or its default, nothing with an `enabled`.

**An inline table and a `[table]` are one thing to TOML,** so a person may type either, and the store, which writes a profile by the `toml` crate's serializer, writes a map back as a table. The guide shows the inline spelling, where a key added below can't fall inside a table by TOML's rule.

```toml
intercom = { primary = 1.0, assist = 0.8 }
sidetone = { assist = 0.25 }
```

**Off is the key gone, and its levels with it,** so an intercom turned on again starts at `1.0` for each and no sidetone.

**In a preset of two pads,** as the store writes it back:

```toml
mode = "toggle"
primary = "0a:1b:2c:3d:4e:14"
assist  = "a4:5e:60:c1:22:07"
speaker = "all"
microphone = "primary"

[intercom]
primary = 1.0                      # how loud the assist is in the primary's ears
assist = 1.0

[sidetone]                         # each player's own voice in their own ears
primary = 0.0
assist = 0.25
```

`intercom` being there is the intercom being on, even empty; a pad left out of it has the level its microphone gives, which is `1.0`, and a pad left out of `sidetone` has none. A disguise, of one pad, has no `intercom` and takes `sidetone` as a number, `sidetone = 0.25`.

**In a full-form profile,** an `[intercom.<name>]` table that names sources, with the same two tables of levels under it:

```toml
[intercom.talk]
pads = ["one", "helper"]

[intercom.talk.level]
one = 1.0
helper = 0.8

[intercom.talk.sidetone]
helper = 0.25
```

Every pad of the table hears every other. A pad in two intercoms is refused, there being one node of the others' voices for each player.

**A level is a fraction from 0 to 1.5, cubed into the gain** the node is set to, [as decided](#decided). That `wpctl` and `pactl` cube theirs is from memory and is the spike's to check against a node's `Props`.

**The core validates it with the graph and no step moves it.** The pads it names exist, none twice, no more than a mix allows. Always open, its answer never changes by a button, so the input thread reports nothing for it; were [push to talk](#set-aside) added, it would become a node that steps, as an audio node is.

**The audio thread makes it,** in the loop it has. For each pad of an intercom that has a card and headphones in: a hidden node of the others' voices, with each other pad's capture linked in and its monitor linked to this pad's front pair, at this player's level; and, where their sidetone is above nothing, a hidden node of their own. A jack's change is one more event to the loop, and after it the links are worked out again as after any other. A level's change is one `Props` set on one node.

**The setup's state says, for each pad of an intercom,** whether it hears the others and, if not, why: no sound card, nothing in its jack, a jack that can't be read. The window, the tray and `ctrlassist status` show it as they show a pad with no sound card.

**The window gains a switch and sliders** on a profile of two pads: the intercom on or off, a level for each player, and, if built, a sidetone for each. The slider is TisVlay's, copied with what keeps a dragged value from being overwritten by the profile it is still writing. A drag writes the profile; how often, without a clock of its own, is a step's to settle.

## Spike: two pads on USB

Two DualSenses on USB on the maintainer's machine. Throwaway programs under `spikes/intercom/` on the plan's own branch, removed by a commit of their own before it merges ([a deviation](#deviations)). Each finding is written here as it is made, and the maintainer reviews it before the next.

1. **A level set from the client.** `set_param` with `channelVolumes` on a null sink of the spike's own: is it heard, does `pw-dump` show it, and does a level moved quickly click or step?
2. **A hidden node.** A class of its own: do its ports appear, does Plasma's sound settings leave it out, does WirePlumber leave it alone and never make it a default, does it go with the connection?
3. **The delay, measured.** A tap on one pad's microphone recorded from both pads' sides, at quanta of 1024, 256 and 128: the delay at each, and dropouts where the following card resamples.
4. **The intercom, listened to.** Two people, headphones in both pads, a game playing: is the other's voice clear at the default quantum, or doubled against the voice through the air?
5. **Sidetone, listened to,** at each quantum of the third item. The maintainer decides from this whether it is built, and at what quantum.
6. **A lowered quantum beside a game.** Does a game's sound stutter at the quantum sidetone needed, on this machine and on a slower one?
7. **The jack on USB.** Which device and which switches say headphones and a microphone, on which kernel, and what a plain pair of earphones sets. Which capture channels carry a headset's microphone and which the built-in one.
8. **The built-in microphone in an intercom.** With earphones that have no microphone: how much of the sticks and buttons does the other player hear?
9. **Howl, once, on purpose.** One pad with nothing in its jack and no guard, to hear what the guard prevents and how fast it builds.
10. **Does the pad mix sidetone.** `lsusb -v` of both pads, for a mixer unit this firmware might have. Then, a headset in and nothing recording: is one's voice heard at all, at each of the microphone's choices? Then the unnamed bits of the ordinary output report, one at a time at a low headphone volume, the pad not replugged between, since the kernel's driver rewrites the audio control at each change of the jack. Then, on one pad, the factory test commands' audio path selector: first its two known values, the tone to the headphones and to the speaker, and that a reconnect ends it; only if it does, other values, at a low volume, with a voice into the headset. A voice heard at once is a path in the pad; silence throughout is the research confirmed. Never a write to a codec's register, nor a command that keeps what it writes. A path found by a factory command is a finding and not a feature: shipping one waits on someone who can say it is safe on every pad.
11. **A PS5, if one is to hand.** A plain headset in a pad's jack: is Sidetone Volume offered, and is one's voice heard at once or late?

### Found on 2026-12-21: the jack of a pad on USB, and no mixer unit

On the maintainer's machine, Linux 7.3.9, PipeWire 1.6.12 and WirePlumber 0.5.19, one DualSense on USB, the installed daemon running with no setup. Nothing was written to the pad and no PipeWire node made: `lsusb`, `amixer`, `udevadm` and `pw-dump` read it, and a loop read two of them twice a second while the maintainer unplugged a headset, plugged in earphones with no microphone, unplugged them and plugged the headset back.

**The jack is said in three places, and the daemon can read two.**

| Where | What it says | The seat user |
|---|---|---|
| The pad's "Headset Jack" input device | Two switches, headphones and a microphone (`capabilities/sw` is `14`) | Can't open it: `root:input`, mode 0660, no ACL. udev tags it `power-switch` and marks it `ID_INPUT_SWITCH`, no joystick, so it is not given to the seat |
| The sound card's controls | `Headphone Jack` and `Headset Mic Jack`, each a read-only boolean | Can: the card's control device has the seat user's ACL, and the daemon writes the card's volume there already |
| PipeWire's device for the card | Its routes: `[Out] Headphones` and `[In] Headset`, each `available` yes or no | Can: over the connection the audio thread has |

**Both readable ones followed every change,** together, within the loop's half second:

| In the jack | `Headphone Jack` | `Headset Mic Jack` | `[Out] Headphones` | `[In] Headset` |
|---|---|---|---|---|
| A headset | on | on | yes | yes |
| Nothing | off | off | no | no |
| Earphones with no microphone | on | off | yes | no |

The headset going back in read as headphones first and its microphone a second later, the plug passing its rings. The routes `[Out] Speaker` and `[In] Mic` stayed `unknown` throughout, so nothing says "the speaker is what plays"; the guard reads that headphones are in, which is what it asks.

**So the guard needs no new device and no new access.** The audio thread already binds each pad's card as a PipeWire device, to find where it is in sysfs, and the client's device has `subscribe_params` (read in the pinned fork, not called for routes yet). A jack's change would be one more event on that connection, in the loop that works out the links. [The step that had the device crate open the jack's input device](#a-pad-on-usb) is rewritten for it. Still the spike's: that a subscription to the routes is told of a change, not only shown one when asked.

**Which kernel is still not known.** The card's two controls and the driver's input device may not have arrived together, [6.17 or 6.18](#the-jack-guards-against-howl), and only 7.3 was read.

**The pad has no mixer unit,** on this pad's firmware (`bcdDevice` 1.00) as in the published descriptor: a streaming terminal of four channels through one feature unit to a speaker terminal, and a headset terminal of two channels through one feature unit to a streaming terminal. So USB audio shows no sidetone path, as [the research had it](#whether-the-pad-can-mix-sidetone-itself).

**Besides:** the card's `PCM Playback Volume` stood at 0 of 100, [as known](../concerns/dualsense-headphones-start-silent.md), and its `Headset Capture Volume` at 31 of 101, on a scale of 0 to 48 dB. WirePlumber had the card on its `Direct` profile, a sink of four channels and a source of two, both suspended.

### Found on 2026-12-21: a level set from the client, a hidden node, and sidetone at the default quantum

The same pad on USB, a headset in its jack and on the maintainer's head, the installed daemon, tray and window stopped. `level-probe` under `spikes/intercom/`: the pinned `pipewire-native` makes a mono null sink as the daemon makes its sinks, links the card's two capture ports to its input and its monitor to the card's front pair, and sets its `channelVolumes` from numbers typed, each cubed. The card's own volume was turned up to its most first, as the daemon does. Quantum 1024 at 48 kHz, the server's default.

**The client sets a node's level, and it is heard.** `Node::set_param` with a `Props` object of `channelVolumes` returned no error, the node told its subscriber of new `Props` within a millisecond, and `pw-dump` showed the value sent: 0.125 for a level of 0.5, 0.008 for 0.2. The maintainer, counting aloud through ten seconds each at 1.0, 0.5, 0.2 and 0, heard "louder to quieter to nothing".

**The cube sounds right.** At 0.5 the voice was "about half", at 0.2 "faint".

**A level's step made no click** the maintainer could hear under their own voice. A tone would show one better, and a slider dragged is many steps; neither was tried.

**A level sent before the node is bound may not hold.** Sent straight after the node was asked for, it held in four runs of six and read back as 1.0 in two. The audio thread is told when a node of its own is made; the level is set then, and the `Props` it is told of afterward say whether it took.

**A class of its own hides the node from the desktop, and it works the same.** With `media.class` as `Audio/Sink/Internal`: its two ports appeared with nothing asked of the adapter, the four links went active and the node ran; PipeWire's PulseAudio server listed neither a sink nor a source for it, where for `Audio/Sink` it listed both; the default sink didn't move. `wpctl status` lists it under Sinks all the same, as any native tool would. Asking the adapter to configure its own ports changed nothing seen. The node, its ports and its links went as the program's connection closed.

**Not tried:** Plasma's own sound settings looked at, which read the PulseAudio server's list; a server with no WirePlumber, as the tests' private one may be, where nothing but the adapter would configure the ports.

**The client is told of a card's routes.** Subscribed to the card's `EnumRoute`, the program was told of all six as it started. A change while subscribed wasn't made in this run.

**Sidetone at the default quantum is "a clear echo",** the maintainer's words for their own voice at full level: late, as a distinct repeat, and not merely colored. That is what [the delay worked out](#the-delay-is-the-graphs-and-the-cards), 45 to 65 ms, would sound like. So sidetone isn't for the default quantum, and whether it is for any is the lower quanta's to show. For another's voice the same delay may pass, being heard as one sound with the voice through the air; that is two pads' to show.

### Found on 2026-12-21: the delay is the pad's own, and no quantum removes it

The same pad on USB and the same headset, on the maintainer's head. Measured and not listened to, the maintainer having asked for the measure first. The programs are under `spikes/intercom/delay/`.

**How.** A click of a millisecond is played to the pad's front pair while the pad's microphone is recorded. The headset's microphone hears the click from its own headphones, a third as loud as it was played, with nothing held against anything; `level-probe`'s node then carries it from the microphone back to the headphones, and the microphone hears it again. The gap between the two is the whole way round, microphone to ear, which is what sidetone would be. With the node's level at nothing there is one arrival and no second, so the second is the node's.

**Through PipeWire, at each quantum asked for** by the node's `node.latency`, which the graph took each time:

| Quantum | The gap |
|---|---|
| 1024, the default | 257.5 ms |
| 512 | 195.4 ms |
| 256 | 184.3 ms |
| 128 | 181.0 ms |
| 64 | 178.1 ms |
| 32, the server's least | 176.9 ms |

**Corrected by [the finding after this](#found-on-2026-12-21-the-delay-checked-corrected-and-split): the first row ran at 2048, and the pad's own part is 135 to 141 ms.** As first written: **three quanta of it are PipeWire's and some 175 ms are not.** From 1024 to 512 the gap fell 62 ms, three quanta of 512; from 512 to 256, 11 ms, two of 256; below that, by little. What is left at the least quantum is 177 ms.

**With PipeWire out of the way it is still about 140 ms.** `alsa_loop.py` opens the card's own capture and playback, copies each period to the front pair as it is read and adds the click once: the gap was 140.7 ms with periods of 480 frames and 147.6 ms with 240, a few periods of which are the program's own. So some 120 to 135 ms are the card's and the pad's, on USB, before any program has the sound. PipeWire's own account of the card, a quantum and 512 frames each way, has none of it.

**So [the delay worked out](#the-delay-is-the-graphs-and-the-cards) was wrong by the pad:** 45 to 65 ms at the default quantum was the graph's part alone. The maintainer's "clear echo" at the default was a quarter of a second.

**What it means, for the maintainer to weigh:**

- **Sidetone through PipeWire can't be made to sound right on this pad.** Its best is 177 ms, close to the 200 ms at which one's own delayed voice [most disrupts speech](#what-delay-does-to-a-voice), and no quantum is the remedy. Listening at 256 and 128 would be to hear 184 and 181 ms. Only a path in the pad would serve, which [the tries for one](#spike-two-pads-on-usb) are now the whole of sidetone's case.
- **The quantum question is nearly moot.** Lowering it from the default buys 62 ms at 512 and little after, of 257.
- **The intercom's own delay will be about the same,** one pad's microphone and another's headphones being the same two halves: a quarter of a second at the default quantum. That is five times what [is heard as one sound](#what-delay-does-to-a-voice) with a voice through the air, so in one room the other player would be heard twice wherever their headphones let the room in. How that sounds under closed headphones and a game is still two pads' and two people's to hear, and is now the spike's first question and not its fourth.
- **A game's sound and a game's hearing have the same halves,** whichever is which, with or without CtrlAssist.

**Not known:** how the pad's part divides between its microphone and its headphones, which a second microphone of known delay would show; whether it is the same for the built-in microphone and the speaker; whether the pad's echo and noise cancelling, which [its output report can switch](#whether-the-pad-can-mix-sidetone-itself), are part of it, which the tries of that report's bits can now measure and not only listen for; and whether another DualSense, or another firmware, is the same.

**Both capture channels carry the headset's microphone,** the same samples in each, to within a count or two.


### Found on 2026-12-21: the delay checked, corrected and split

The maintainer doubted a delay that large for audio on Linux, and two agents were set on it that day, one on the web and one on PipeWire's and the kernel's source and on the measurement itself. Then two loops by cable, on the maintainer's machine: the pad's jack to the motherboard card's line input, and that card's line output to its own line input.

**[The finding before this](#found-on-2026-12-21-the-delay-is-the-pads-own-and-no-quantum-removes-it) had two things wrong,** found by the source's reader:

- **Its row for the default quantum ran at 2048.** `pw-play` asks for 100 ms of its own, which the graph took, clamped to its most; the script read the quantum after `pw-play` had gone. At a true 1024 the loop would be some 209 to 225 ms, and that, not 257, is what the maintainer heard as a clear echo, no `pw-play` being in that run. The script now gives `pw-play` the quantum asked for.
- **"Three quanta" was two, and the host's part more than it counted.** By the code (`alsa-pcm.c` in PipeWire 1.6.12, `sound/usb` in Linux 7.3.9): a sample waits a quantum and the capture's headroom going in, a quantum and the playback's headroom going out. For a card on USB the headroom is a period, half the quantum the card was opened at and never worked out again while it stays open, 512 frames in those runs whatever was asked after. And the kernel's USB driver keeps 12 to 18 ms handed to the pad beyond what PipeWire counts or can read. So the pad's own part of the 177 ms was 135 to 141 ms, not 175.

**The method holds: an ordinary card's loop is two quanta and 3.7 ms.** The motherboard's line output cabled to its line input, through the same node:

| Quantum | The gap | Two quanta | Over |
|---|---|---|---|
| 1024 | 46.4 ms | 42.7 ms | 3.7 ms |
| 256 | 14.4 ms | 10.7 ms | 3.7 ms |
| 64 | 6.4 ms | 2.7 ms | 3.7 ms |

Each click went round five times or more at the same gap. The line output was silent until the card's auto-mute was turned off, headphones being in its front socket; it was turned back on after.

**The pad's headphones are about 40 to 46 ms of it.** The pad's jack cabled to the motherboard's line input, the click played to the pad and heard by the line input, then round through the node. The script now waits for both cards to be suspended before each run, so each is opened at the quantum asked for and its period is that run's:

| Quantum | The gap | The pad's period | The gap, less the control's and the period |
|---|---|---|---|
| 1024 | 113.2 ms | 512 frames | 56.1 ms |
| 256 | 76.3 ms | 128 | 59.2 ms |
| 64 | 63.8 ms | 48 | 56.4 ms |

Of those 56 to 59 ms the kernel's queue is 12 to 18, which leaves 40 to 46 ms that are the pad's, from its USB endpoint to its jack.

**Others measured the same half.** Two projects, by the pad's own accelerometer answering sound on its actuators over USB: 92 to 96 ms from the write on Linux and 88 to 96 on Windows ([ds5-native](https://github.com/iamkaf/ds5-native/blob/main/docs/limitations.md)), 59 to 60 with a period of 3 ms ([another](https://github.com/benhigham/ace-dualsense-feedback/blob/prototype/haptics/prototypes/haptics/FINDINGS.md)), and 30 ms over Bluetooth. Both took most of it for the pad buffering its own USB audio. The second saw, three times and never at will, a state 25 to 30 ms faster for a whole run, so the pad's buffer may settle differently from one start of a stream to the next. Nobody was found to have measured the microphone.

**The pad's whole loop, measured again the clean way,** the headset's microphone held against its earcup and each card opened at the quantum asked for:

| Quantum | The gap | Two quanta and two periods | Over |
|---|---|---|---|
| 1024 | 234.7 ms | 64.0 ms | 170.7 ms |
| 256 | 187.9 ms | 16.0 ms | 171.9 ms |
| 64 | 172.3 ms | 4.7 ms | 167.6 ms |

So the default quantum is 235 ms from the pad's microphone to its headphones, and that is what the maintainer heard as a clear echo. Each click was heard three times at the same gap.

**The pad's microphone is the larger half, some 110 ms.** What is over, 168 to 172 ms, is the kernel's queue, the pad both ways, and the headset: less the 56 to 59 ms of the headphones' loop, which has the queue in it, 109 to 116 ms. The first runs, worked back the same way, have 154 ms over and so 95 to 98 for the microphone. The 15 ms between the two sets of runs may be the headset's own amplifier, which was turned up between them, or [the pad's buffer settling differently](#found-on-2026-12-21-the-delay-checked-corrected-and-split) from one start to the next; neither was tried apart.

**The microphone hears the click only against the earcup.** Worn, with the headset's amplifier up, it heard nothing of it, and at a level of 1.3 against the earcup the loop rang. The first runs heard it worn, a third as loud as it was played, by what path isn't known: the plug's shared ground, or an earcup that leaked more with its amplifier down. Five seconds asked to be spoken into read as near silence, a mean of 4, and whether the maintainer was speaking then wasn't settled, so a headset's microphone going quiet after a replug is neither shown nor ruled out.


**What the host can do about its own part, by the source:**

- **A lower quantum, asked for on the daemon's own nodes,** takes two quanta each way off: 37 ms from 1024 to 128. Everything in the pad's graph follows.
- **The headroom follows the quantum only if the card is opened at it.** Asked for before the pad's nodes wake, a quantum of 128 makes the period 64 and takes another 19 ms off; asked for after, nothing.
- **The kernel's 12 to 18 ms and the pad's own part are out of reach** of any setting found.

At best, then, the host is some 20 ms of a loop of 170 to 190.

**What PipeWire says of a card's delay is worked out and not measured:** a quantum and its headroom, with whatever the user has declared. The daemon can't read the rest from it.

### Found on 2026-12-21: no bit of the pad's audio controls moves the delay, and none is a sidetone

The same pad on USB, its raw node the seat user's to write by the hiding service's rule, the headset's microphone held against its earcup. `bits/setbits.py` writes an output report that marks the two audio controls and nothing else; `bits/sweep.sh` writes a pair and then measures the loop at a quantum of 64 by the same click. The node's level was 0.7 throughout, so a path of the pad's own from its microphone to its headphones would have shown as an arrival of its own, sooner than the node's.

| The audio control | The second | What it asks | The gap | Besides |
|---|---|---|---|---|
| `00` | `02` | As the kernel's driver leaves it, headphones in | 171.7 ms | |
| `04` | `02` | Echo cancelling | 171.2 ms | |
| `08` | `02` | Noise cancelling | none | The click wasn't heard at all: a peak of 9 |
| `0c` | `02` | Both | none | A peak of 3 |
| `02` | `02` | The headset's microphone only | 171.6 ms | |
| `01` | `02` | The built-in microphone only | none | Quiet, the click not being at that microphone |
| `03` | `02` | The microphone choice's fourth value | none | Quiet, as the built-in |
| `40` | `02` | Capture as chat and chat | 171.6 ms | |
| `80` | `02` | Capture as speech recognition twice | 172.2 ms | |
| `c0` | `02` | The capture mode's fourth value | 171.7 ms | |
| `00` | `0a` | Beam-forming | 171.6 ms | |
| `00` | `12`, `22`, `42`, `82` | Each of the four unnamed bits | 172.4, 171.6, 171.8, 172.2 ms | |
| `00` | `02` | As at first, again | 171.5 ms | |

**The pad takes the report:** noise cancelling silenced a click the microphone had heard a moment before, and the microphone's choice moved it to the built-in one. So the other rows are settings taken and not settings ignored.

**No setting moves the delay.** Eleven runs with a second arrival, 171.2 to 172.4 ms. The pad's 110 ms on its microphone is there with its echo and noise cancelling off, as the kernel's driver leaves them, and stays with either on.

**No setting is a sidetone.** Every run that heard the click heard it twice, once played and once round the node, and never between. That is the named bits and the four unnamed ones of the second audio control, with the fourth values of the two choices: [what the research listed](#whether-the-pad-can-mix-sidetone-itself) as untried, but the targets of the feature report `0x21`.

**The pad's delay was the same from one start of its stream to the next,** each run opening the card afresh: nothing of [the faster state](#found-on-2026-12-21-the-delay-checked-corrected-and-split) another project saw.

**Noise cancelling is a gate, at least to a click,** and is off unless asked for. A setup that wanted it would have to say so in the pad's report, and the kernel's driver would undo it at the next change of the jack.

**The fourth value of the microphone's choice is the built-in microphone,** by this: the same quiet as the value that asks for it.

The pad was left as the kernel's driver had it, `00` and `02`.

### Read on 2026-12-21: the factory test commands' audio path selector, byte by byte

Nothing was written to a pad. Read from the source of [a public tester for the pad](https://github.com/daidr/dualsense-tester), `src/utils/dualsense/ds.util.ts` and `ds.type.ts` on its `main` branch that day, for the maintainer to see before any of it is sent. Its facts are taken and none of its code.

**A test command is a feature report `0x80`,** 64 bytes on USB with its number, by the pad's own report descriptor (`85 80 09 28 95 3f`): the number, a device, an action, the action's bytes, and nothing after. Over Bluetooth it ends in a checksum; on USB it has none. The answer, where there is one, is read as feature report `0x81`. The tester's device 6 is the audio.

**Its tone, which is all it does with the audio:**

| What | The report's first bytes, the rest nothing |
|---|---|
| The path to the headphones | `80 06 04`, then 20 bytes: `00 00 00 00 04 00 06 00` and twelve of nothing |
| The path to the speaker | `80 06 04`, then 20 bytes: `00 00 08 00` and sixteen of nothing |
| The tone on | `80 06 02 01 01 00` |
| The tone off | `80 06 02 00 01 00` |

The tester sends a path and then the tone on, and to stop sends the tone off alone, with no path. It reads no answer to either.

**What the twenty bytes mean isn't said anywhere read.** Two are known to be a path to the headphones, by their places and values (4 at the fifth, 6 at the seventh), and one to the speaker (8 at the third); which is a source and which a sink, and what a microphone's number would be, is a guess. The tester names the action by a number it shares with others, and its own list has `SET_PATH_SELECTOR` at 4, the kind of its noise cancelling at 6, `SET_MIC_GAIN` at 7, and the codec's register write and read at 128 and 129.

**What may be sent, as the maintainer allowed on 2026-12-21:** the four reports above, to see that the tone plays and that a reconnect ends it; only then other values of the twenty bytes, with the tone off and a voice at the microphone. Never the register write, nor any action that stores.

### Found on 2026-12-21: the path selector is a table of the pad's routes, and one of them shows where the delay isn't

The same pad on USB, the headset's microphone against its earcup and off the maintainer's head. Programs under `spikes/intercom/factory/`: `factory.py` sends one test command and lets through only the audio's path selector and its tone; `guess.py` sends a path a second, half a second before a click; the pad's microphone is recorded throughout.

**The tester's tone plays and stops as its source says.** The path to the headphones and the tone on: a tone of 1 kHz in the microphone's recording within half a second, at a mean of 5300; the tone off: silence within half a second. The pad answered each with a feature report `0x81` of nothing. Ordinary sound went round the node afterward as before, 171.7 ms. The path to the speaker and its tone were sent too, the built-in microphone chosen for it: that recording stayed near silence, and whether the speaker sounded with headphones in the jack wasn't asked of the maintainer.

**The twenty bytes are the pad's routes, and nothing of them is undone by a later path.** 161 paths were sent, the tone never on: all nothing, then each place in turn with each value from 1 to 8, then the tester's own for the headphones. What the recording shows, lined up with the paths only roughly, the clicks' player starting when it would:

- **Nothing, sent whole, changed nothing,** nor did any value in the first two places: the click was heard as before.
- **The third to the eighth places moved what is played.** Most values there took the click from the headphones; 4, 6 and 8 in the fifth and the seventh brought it back, which are the tester's own two for the headphones among them.
- **From the ninth place on, the pad's capture was no longer its microphone but what was being played to it:** each click at the level it was played, to the sample's full scale, and exact nothing between. It stayed so through every path after, the tester's own for the headphones too, and through the tone's off.

So a nothing in a place leaves that place as it was, and the table is set a place at a time. Which value the ninth place had at first isn't known, so no path could put the microphone back.

**A reconnect did.** With the pad's cable unplugged and plugged in again the click was heard by the microphone and went round the node in 172.8 ms. The card's own volume was at nothing again, [as it is each time](../concerns/dualsense-headphones-start-silent.md), and was turned up.

**While the capture was what was played, the loop round the node was some 29 ms,** at a quantum of 64: from the one run made in that state, the node at 0.7, the click going round and round at gaps of 29.3 and 35.2 ms where the same loop by the microphone and the headphones is 172. Read from a run made for another purpose and to be measured on purpose. If it holds, what the pad does between its USB endpoints is some 10 ms, and its 150 ms are not [its USB audio's buffer](#found-on-2026-12-21-the-delay-checked-corrected-and-split), as two projects took their half to be, but what lies between that table and its jack: its codec, and whatever it does to sound going each way.

**What this opens:**

- **A sidetone in the pad may be one of these routes:** its microphone as the source of its headphones. None of the 161 paths was seen to make one, but the recording couldn't have shown it once the capture had left the microphone, which was for more than half of them, and no value over 8 was sent.
- **The delay can be cut in two by the table,** the pad's part before it and after it measured apart.
- **Nothing here is for a setup to send.** These are the factory's commands, on one pad, of one firmware.

**To do it again, properly:** a path, then its click, then the reading, one at a time and each from a pad just reconnected or from a table put back place by place once the first values are known; the tester's source read for any command that reads the table.

### Found on 2026-12-21: the copy measured on purpose: 45 ms before the pad's table, 110 to 124 after it

The same pad on USB, reconnected and so with its table as it starts, the headset's microphone against its earcup. `factory/which.sh` sends one path and says what the pad's left capture channel then holds of a click; `delay/measure.sh` as before.

**The ninth place is the source of the left capture channel.** Sent alone, with the other nineteen at nothing:

| Its value | The left capture channel then held |
|---|---|
| 1 | Something quiet that isn't the click: a peak of 6, and not exact nothing |
| 2, 3, 5, 7, 8 | Exact nothing |
| 4, 6 | The click as it was played, a peak of 24 700 to 25 000 of the 24 000 sent, and exact nothing around it |

The right capture channel kept the headset's microphone throughout. So the places are where sound goes and the values where it comes from, 4 and 6 being what is played on USB, which are [the tester's two for the headphones](#read-on-2026-12-21-the-factory-test-commands-audio-path-selector-byte-by-byte) as well; and the tenth place is likely the right capture channel's. The microphone's own number wasn't found: it is none of 1 to 8.

**The loop by the copy, with the ninth place at 4:**

| Quantum | The gap | Two quanta and two periods | Over |
|---|---|---|---|
| 1024 | 125.1 ms | 64.0 ms | 61.1 ms |
| 256 | 78.8 ms | 16.0 ms | 62.8 ms |
| 64 | 62.7 ms | 4.7 ms | 58.0 ms |

**So [the 29 ms read from one run](#found-on-2026-12-21-the-path-selector-is-a-table-of-the-pads-routes-and-one-of-them-shows-where-the-delay-isnt) was wrong,** a ringing loop misread, and what it was taken to show with it. From the pad's USB endpoint in, to its table, and out by its endpoint again is 58 to 63 ms over PipeWire's part, 12 to 18 of them the kernel's queue: 42 to 48 ms that are the pad's. That is what [the cable had](#found-on-2026-12-21-the-delay-checked-corrected-and-split) for the pad's headphones, 40 to 46. So the headphones' delay is all before the table, in the pad's taking of its USB audio, as the two projects said of their half, and the headphones' own stage after the table adds nothing that shows.

**The microphone's delay is after the table, and was read on one recording:** with the left channel the copy and the right the microphone, the same click is in both, and it is in the microphone's 123.9 ms after it is in the copy's, at each of the three quanta, to a tenth of a millisecond. That is the click from the table out to the jack, through the headset and the air between its earcup and its microphone, and back in through the pad's microphone to the table. Nothing of PipeWire, the kernel or USB is in it, both channels coming in the same packets.

**By the loops it is 110 ms,** the whole loop less the copy's at each quantum (109.6, 109.1 and 109.6). Why one recording says 14 ms more than the loops isn't known; the same 15 ms stood between [the first runs and the later ones](#found-on-2026-12-21-the-delay-checked-corrected-and-split). The headset has an amplifier of its own, a Bose's, whose part in either isn't known, and no other headset was tried.

**Where the delay is, then:**

| Part | Delay | By |
|---|---|---|
| PipeWire | Two quanta and the cards' two periods | The control, and the source |
| The kernel's USB queue | 12 to 18 ms | The source only |
| The pad, from USB to its table and back | 42 to 48 ms | The copy's loop; the cable agrees |
| The pad's jack, the headset, and the pad's microphone back to its table | 110 to 124 ms | The loops' difference; one recording's two channels |

**The pad was left with its left capture channel on the copy.** Putting the microphone back by command would mean values over 8 in the ninth place, which the maintainer allowed none of, so it wants its cable unplugged and plugged in again.

### Found on 2026-12-21: a microphone 72 ms sooner in the pad's table, and a sidetone in the pad at 52 ms

The same pad on USB, reconnected, the headset's microphone against its earcup. The maintainer allowed values to 255 in the ninth place, until the first that brought the microphone back, and that value then as the source of the headphones.

**The value `0x20` in the ninth place is the headset's microphone, and not the one the pad starts with.** Values 9 to 31 gave exact nothing. At `0x20` the left capture channel heard the click again, at nearly twice the level of the right, which was still as the pad starts: peaks of 3300 against 1870. And sooner: in two recordings the click was in the left channel 72.0 ms before it was in the right, both times to a tenth of a millisecond. So the pad has its microphone at two places, one 72 ms and some processing after the other, and gives a host the later.

**That is most of [the microphone's delay](#found-on-2026-12-21-the-copy-measured-on-purpose-45-ms-before-the-pads-table-110-to-124-after-it),** and none of [the pad's audio controls](#found-on-2026-12-21-no-bit-of-the-pads-audio-controls-moves-the-delay-and-none-is-a-sidetone) touches it. Which value the pad starts with wasn't looked for, the search ending at its first find as allowed.

**With `0x20` in one of the two places the tester sets for the headphones, the click is heard twice, 52 ms apart:**

| The fifth and seventh places | The click | Again |
|---|---|---|
| `04` and `06`, the tester's for the headphones | Once, at 2022 | |
| `20` and `06` | Once at 1457 | At +52.5 ms, a tenth as loud |
| `04` and `20` | Once at 2041 | At +52.2 ms |
| `20` and `20` | Once, at 3365, as if nothing had been asked | |

No node of PipeWire's was in the way: nothing but `pw-play` and `pw-record`. So the second hearing is the pad's own, its microphone to its headphones, round by the headset and the air between earcup and microphone in 52 ms: **a sidetone in the pad.** And 52 is what was expected of it: the 124 ms from the table out to the jack and back by the later microphone, less the 72 between the two.

**The two places look to be two things mixed into the headphones** and not its left and right: with one of them the microphone, the click was still heard, lower, and the microphone with it. Both as the microphone was taken as nothing asked, the click at its full level and heard once. What else the table mixes, and whether the microphone can be added with both of what is played kept, wasn't tried: the places between and after were not among what the maintainer allowed.

**What it is worth, as found:**

- **52 ms is three times better than the least PipeWire can do,** 172, and still past where one's own voice [sounds hollow](#what-delay-does-to-a-voice). How much of the 52 is the headset's own amplifier isn't known.
- **It costs one of the two things played,** as tried.
- **It is a factory's command,** undocumented, on one pad of one firmware, and it is undone only by a reconnect or by the values put back. Not for a setup to send as it stands. What it shows is that the pad can do it, which is what a request to Sony, or to the kernel's driver's maintainers, would need to say.
- **For the intercom,** capture from the sooner microphone would take 72 ms off a voice's way to the other player, by the same command and with the same caution.

**The pad was left** with its headphones as the tester leaves them, `04` and `06`, and its left capture channel on `0x20`, the sooner microphone, the right as it starts. A reconnect puts the left back.

### Found on 2026-12-21: the pad's sidetone again, from a pad as it starts, and no place found that adds it without taking

The same pad on USB, reconnected before each run of tries, the headset's microphone against its earcup. `factory/heard.sh` sends a path and then plays one click with no node of PipeWire's between, so a click heard again is the pad's own doing. Asked by the maintainer: whether the sidetone can be had with both of what is played kept.

**From a pad as it starts, one command makes the sidetone.** `0x20` in the fifth place, the seventh at `06`, and nothing else sent: the click once at 980 and again 53.1 ms after. With the left capture channel then set to the sooner microphone too, the same again at 52.3 ms. So it needs nothing set first.

**The sixth and eighth places don't add it.** `0x20` in the sixth, with the fifth and seventh at the tester's `04` and `06`: the click once, at its level, and never again; so too with the eighth. Tried first on a pad just reconnected and again with the sooner microphone already captured.

**And they are kept, and get in the way.** After `0x20` had been in the sixth and eighth places, the fifth place's sidetone was gone, a nothing in a place leaving it as it was, and came back only with the pad reconnected. What those two places are wasn't found.

**The tester's pair is not how the pad starts.** As it starts, the click is heard at 1830; with `04` and `06` sent it is heard at 1080, and stays there. So the pad's own values for the fifth and seventh places are others, louder by two thirds, and a setup that sent the tester's pair to undo a sidetone would leave the pad's headphones quieter than it found them. Their starting values weren't looked for.

**So, as far as tried:** the pad's sidetone takes the place of one of two things mixed into its headphones, with the click that was there heard lower, and no place was found that adds the microphone beside both. Places nine to twenty with the microphone as their value, and the headphones' own starting values, are what is left to try.

**The pad was left** with the sixth place and the ninth at `0x20` and the fifth and seventh at the tester's pair, and wants reconnecting.

### Found on 2026-12-21: the table searched, five places of twenty: its sources named by number, and one heard again after 12.6 ms

The maintainer asked for the search exhausted before Bluetooth: every place, every value. The same pad on USB, reconnected by hand, the headset's microphone against its earcup and the headset's own amplifier off. `factory/search.py` sweeps a place whole, `01` to `ff`, a click after each value, and at the place's end sets the lowest value that heard the pad as it was at rest; `factory/groups.py` gathers what was heard. The tries are in `spikes/intercom/factory/search-results.tsv`, 1275 of them, a line each.

**First, what the headset's amplifier was:** off, the click is at the microphone two and a half times as loud, the loop round PipeWire at a quantum of 64 is 155.8 ms where it was 172.0, and [the pad's own sidetone](#found-on-2026-12-21-a-microphone-72-ms-sooner-in-the-pads-table-and-a-sidetone-in-the-pad-at-52-ms) is 36.6 ms where it was 52.3. So the amplifier was 16 ms of every loop measured with it on, which is [the 14 and 15 ms that didn't add up](#found-on-2026-12-21-the-copy-measured-on-purpose-45-ms-before-the-pads-table-110-to-124-after-it); the first runs of the day will have been made with it off.

**And how the table is put back: only by hand.** A reset of the pad's USB port from software, which the maintainer gave the seat user leave to do by a rule for the day, left the left capture channel on the copy it had been set to. The pad's ordinary audio control, its capture mode or its output path changed and changed back, put some of it back and not all: the microphone on the left channel again but 4 ms or 17 ms from the right, where a pad as it starts has them together, and one value in the headphones' place not cleared at all. So the search uses neither.

**The first, second and fourth places did nothing that a click and a microphone can hear,** at any of 255 values each.

**The third place says which numbers are sources at all.** With any of 24 values there the pad was as at rest; with any of the other 231 the click wasn't heard. The 24, in hex: `02 04 06 08`, `20 22 24 26`, `40 42 44 46 48 4a`, `80 82 84 86 88 8a`, `90 92 94 96`. Even numbers in five runs, which reads as five kinds of source, a left and a right of each.

**The fifth place, one of the headphones' two, heard each of those differently:**

| Its value | The click | Again |
|---|---|---|
| `04`, `06`: what is played, by [the copy](#found-on-2026-12-21-the-copy-measured-on-purpose-45-ms-before-the-pads-table-110-to-124-after-it) | At 3600 | At +29.3 ms |
| `40`, `42` | At 3600 | At +30.6 ms |
| `20`, `22`: the sooner microphone | At 1800 | At +36.6 ms |
| `80`, `82` | At 1800 | **At +12.6 ms** |
| `84` | At 1800 | At +18.0 ms |
| `94`, `96` | At 1800 | At +43.5 ms |
| `24`, `26`, `90`, `92` | At 1800 | At +86 to +89 ms |
| `02`, `08`, `44`, `46`, `86`, `88`, `8a` | At 2000 | Not again |
| `48`, `4a` | At 1800 | Not again |
| Any of the other 231 | Not heard | |

A click heard again is either the pad's microphone played into its headphones, as `20` is known to be, or what is played reaching the headphones a second time by a longer way, as `04` must be, being what is played. Which of the others is which isn't known from this: the ninth place, the capture's, would say, a microphone's sound there being unlike a copy's, and it hasn't been swept past `20`.

**If `80` is a microphone, it is a sidetone at 12.6 ms,** a third of `20`'s and within what [is heard as one's own voice](#what-delay-does-to-a-voice) and not as an echo. That is the thing to find out next.

**No value in the fifth place is the pad at rest.** At rest the click is at 5300 and heard once; the most any value gave is 3600, and that with a repeat. So the place starts with something that isn't a value one can send, most likely nothing at all, a nothing being unsendable because it means "as it was". The search stopped there, as it was told to, and the pad wants reconnecting by hand before the sixth place. The same may be so of every place that does something, which would be a reconnecting for each.

### Found on 2026-12-21: `80` is a microphone, so the pad has a sidetone at 12.6 ms; and the table keeps more than a value a place

The same pad on USB, reconnected by hand before each run, the headset's microphone against its earcup and its amplifier off. The maintainer chose the 24 numbers [found to be sources](#found-on-2026-12-21-the-table-searched-five-places-of-twenty-its-sources-named-by-number-and-one-heard-again-after-126-ms) for the places left, and a reconnecting by hand wherever a place couldn't be put back.

**`80` in the ninth place, the left capture channel's, is the headset's microphone:** a click there as a microphone hears one, not a copy's exact nothing around it, at 9350 where the right channel, as the pad starts, has it at 5310, and 69.4 ms before the right has it. So [the click heard again after 12.6 ms](#found-on-2026-12-21-the-table-searched-five-places-of-twenty-its-sources-named-by-number-and-one-heard-again-after-126-ms) with `80` as a source of the headphones is the pad playing its microphone into them: **a sidetone in the pad at 12.6 ms,** the air between a passive headset's earcup and its microphone included. Measured by a click and not yet heard by anyone.

| The way from a pad's microphone to its own headphones | Delay |
|---|---|
| Through PipeWire, at the default quantum | some 220 ms |
| Through PipeWire, at its least | 156 ms |
| In the pad, by source `20` | 36.6 ms |
| In the pad, by source `80` | 12.6 ms |

**`20` and `80` are both some 70 ms sooner than the microphone the pad gives a host** (72.0 and 69.4), so that much of [the microphone's delay](#found-on-2026-12-21-the-copy-measured-on-purpose-45-ms-before-the-pads-table-110-to-124-after-it) is what the pad does to its microphone after those two and before its capture as it starts.

**The sixth place did nothing heard,** with any of the 24.

**The seventh place, the headphones' other, starts at `04` or `06`,** what is played: with either the pad was as at rest, the click at 5200 and once, and with any other of the 24 at 3400. As sources there the microphones are heard again much as in the fifth: `80` and `82` after 16.8 ms, `84` after 22.2, `20` and `22` after 36.6, `94` and `96` after 43.5, `24`, `26`, `90` and `92` after 86 to 89; and `4a` after 10.1, which the fifth place didn't have repeat at all.

**But the table keeps more than one value a place.** `04` in the seventh place heard the click at 5200 when it followed `02` in the sweep, and at 3560 when it was sent after the sweep's last value, and at 3560 again each time after, `06` the same. So something sent in between stayed, in a place of its own or in how loud the pad plays, and a sweep within a place is not as clean as it was taken to be. The search stopped there, as told to.

**What that means for the search:** to name each place and each number for certain, each try wants a pad just reconnected, which by hand is not to be asked 400 times. A port that can cut its own power would do it, if this machine has one and the pad takes that for an unplugging. Short of it, what is found is what a click and a microphone could tell of the first seven places: enough to say that the pad can play its microphone to its own headphones in 12.6 ms, and that some 70 ms of its microphone's delay is its own doing and can be gone round, and not enough to say how to leave a pad as it was found.

**The pad wants reconnecting** before anything else is measured.

### Found on 2026-12-21: what puts the pad's table back is the pad turning off, and a hub's switch doesn't do that

To search the table with a pad as it starts for every try, something has to do the reconnecting that a hand has done. The maintainer gave the seat user, by a rule under `/run` for the day, the pad's USB node and a hub's, and put a USB tester between the cable and the pad, a POWER-Z KM003C, which the kernel's own `powerz` driver reads as a voltage and a current in sysfs.

**A hand's reconnecting works because the pad turns off.** Pulled from its cable at either end, the maintainer's pad goes dark, there being no Bluetooth host for it to go to, and starts afresh when the cable is back.

**The hub's switch leaves the 5 volts on.** A VIA Labs hub (`2109:2822`) that says it switches each port's power, driven by `uhubctl`: with the pad's port off, the tester read 5.01 V throughout, the pad's current falling from 88 mA to 2 for a few seconds and coming back by itself. So too on a port of the hub's inner hub, which says it switches none. The kernel saw the pad go and come each time; the pad never turned off, and its left capture channel was still the copy it had been set to, after 2, 6, 15 and 30 seconds.

**So nothing tried from software has put the table back:** a reset of the pad's port, a hub's port switched off, and the pad's ordinary audio control, which puts back part.

**Read, and not sent: a command that restarts the pad.** A calibration tool many use on these pads, [dualshock-tools](https://github.com/dualshock-tools/dualshock-tools.github.io) (MIT), has a "reboot controller" that sends a DualSense feature report `0x80` with the bytes `01 01`, and tells its users to reboot the pad so to go back to what was there before changes they haven't saved. A community page lists the same as "Reset": report 128, device 1, action 1. On USB that is 64 bytes, `80 01 01` and the rest nothing. If it restarts the pad as a tool's users are told it does, the table would start again with it. It is outside what the maintainer had allowed, the audio's path selector and its tone, and waits on their say with the bytes before them.

**`fresh.sh`** does the hub's switching and waits for the pad's card and raw node; it stays for a hub that does cut power.

### Found on 2026-12-21: the pad restarts by command, and its sidetone is heard: "natural, no delay"

The same pad on USB, on a hub with a tester between, the maintainer wearing its headset with the headset's amplifier off. The maintainer allowed the restart read [in the finding before](#found-on-2026-12-21-what-puts-the-pads-table-back-is-the-pad-turning-off-and-a-hubs-switch-doesnt-do-that), once, then again, then as often as the work wants. `factory/rig.py` has the restart and what the tries share; `factory/tries.py` runs a file of tries, each from a pad just restarted.

**`80 01 01` restarts the pad, and its table with it.** The report's call ends in a protocol error, the pad going mid-answer; the pad is off USB for a second, its current falling from 88 mA to 45 and the 5 volts staying, and is back by itself within two, a new device of the same versions. With the left capture channel set to the copy first, after the restart both channels were the microphone, together and at their level: as a pad unplugged and plugged in again. A try is five seconds so, the restart and a click to see the pad is as just started among them.

**The sidetone at 12.6 ms holds from a pad just restarted,** each of these sent alone:

| Sent | The click again after |
|---|---|
| `80` in the fifth place | 12.6 ms, and 13.5 another time |
| `82` in the fifth | 14.9 ms |
| `80` in the seventh | 14.9 ms |
| `4a` in the seventh | 8.2 ms |
| `20` in the fifth | 37.5 ms |

It moves a millisecond or two from one start to the next. Sent in one path with the ninth place, it hadn't shown, which is why it was doubted for an hour.

**Heard by the maintainer, with the pad's own headphone volume turned up:** "natural, no delay", their voice in the headphones as they spoke, where the same through PipeWire that afternoon was "a clear echo". With `80` and `82` in the fifth and seventh places, in both ears; with `80` in the fifth and what is played, `06`, in the seventh, their voice in the left ear and a melody played to the pad in the right, and "still natural" with it: "good, if it were in both ears".

**So the fifth and seventh places are the left ear and the right,** each taking one source, and not two things mixed, as [they were taken for](#found-on-2026-12-21-a-microphone-72-ms-sooner-in-the-pads-table-and-a-sidetone-in-the-pad-at-52-ms): the sidetone as found takes an ear from what is played. A source that is itself the two mixed, or a place that adds to an ear, is what the search is now for.

**It is too quiet as the pad starts, and its level is the pad's ordinary volumes.** At the pad's own volumes the maintainer couldn't tell whether they heard themselves. The headphones' volume, a byte of the ordinary output report, at `50` of `7f`: "yes, clearly"; at `58`, asked for as a step up. The headphones' and the microphone's volume both at their most, with the headset on the maintainer's head: the pad's capture at full scale, a howl in their ears, and the pad restarted at once. That was a step too far taken in one, and is not to be done again: a step at a time, the headset off first.

**It stops when nothing captures from the pad.** The sidetone started and stopped a few seconds later, when a recording of a second and a half had ended and PipeWire had closed the pad's capture. With a stream kept open on the pad's capture and one on its playback, it stayed. So the pad runs its microphone only while a host takes it.

### Found on 2026-12-21: the pad wired to a card by a splitter, a restart that hung it, and what the wiring can and can't hear

Late the same day. The maintainer wired a splitter into the pad's jack: its headphones to the motherboard card's line input, and that card's line output to its microphone; a straight four-pole cable to the card's headset socket was tried first. The pad on a motherboard port again, the tester between, the hub gone. `factory/wired.py` runs tries so.

**A straight four-pole cable is no loop,** as expected of one: both ends see a headset, and what the pad's microphone hears of a click played to its headphones is what leaks across in the cable, a thirtieth of it, steady and nearly without noise (730, four times running, over a floor of 1). It tells which ear what is played still reaches, the left's part 490 and the right's 223, and nothing of a sidetone, which comes back by that leak too small to find.

**The splitter carries both ways.** A click played to the pad is heard by the line input at 17 000 in each of its two channels, which are the pad's two ears apart; a click played from the line output, low, is heard by the pad's capture at 2000. The card's auto-mute had to be off again for its line output, and its ports and levels set; they are to be put back.

**A restart sent as a recording ended hung the pad.** In the wiring's first trial, the fourth restart: the pad came back on the bus with its three sound interfaces bound and its controller interface not, answered nothing, the kernel logging `usb_set_interface failed (-110)` every five seconds, PipeWire with its card off. The tester read 74 mA where the day's was 88. The script stopped, as told to. The maintainer unplugged it and plugged it in: registered as before, its battery full, 88 mA, "all normal" in their hands. Its cable hadn't moved during the run. What differed from the twenty restarts before isn't known for certain; the restart went as PipeWire was still closing the pad's card. **So `rig.restart` now waits for the pad's nodes to be suspended first, and stops at once, sending nothing more, if the pad comes back without its controller interface.** A try is eleven seconds so, where it was five.

**After a restart by command the pad doesn't take the line output for a microphone.** Plugged in by hand with the splitter in, its `Headset Mic Jack` was on and its capture heard the line output's click; after `80 01 01` the jack was off, the capture was the built-in microphone's quiet, the choice of the headset's microphone gave exact nothing, and none of the sources `20`, `80`, `24` and `90` on a capture channel heard the click. A headset's own microphone was found again after a restart all afternoon. So the wiring hears, from a pad restarted by command, what is played and where it goes, each ear apart and the capture's copy, and not the microphone.

**The night's run is by the wiring, then, and for what is played:** the 24 sources alone in each place, and each again after the sidetone's route is set, 936 tries, read for the tries that leave what is played in both ears with `80` in the fifth place. Those few are then for a headset and ears, by day, to say whether the microphone is in the ear too.

### Found on 2026-12-21: the night's run, 606 tries of 936: only two places move what is played to an ear, a third is the pad's speaker, and a restart the pad didn't take

The same night, by the wiring, `factory/wired.py` over `factory/night.txt`, its tries in `factory/night-results.tsv`. It ran from 20:44 to 22:30 with the maintainer near, and **stopped itself at 606 tries: a restart was sent and the pad didn't restart.** All 480 tries of one source alone were made, and 126 of the 456 that set the sidetone's route first: every source in the first, second, third, fourth and sixth places, and six in the seventh. The eighth place on, 330 tries, is not tried. Places are counted from one here, as in the findings above; the results file counts from zero.

**One source alone, 480 tries: only the fifth and seventh places move what is played to an ear.** In the fifth place twenty sources took the click from the left ear and four left it there; in the seventh twenty took it from the right and the same four left it. In the eighteen other places all 24 sources left the click in both ears, at 14 000 to 17 500. **The four that carry what is played are `04`, `06`, `40` and `42`:** `40` and `42` do in an ear what `04` and `06` do, which wasn't known.

**The same four are a copy of what is played on the capture too.** In the ninth place, the left capture channel's, each of the four gave the copy there at 25 000 to 28 000, and `26` something at 1000. In the seventeenth, `40` and `42` gave a copy at full scale on both capture channels, clipped, and `04` and `06` nothing: a place that isn't the ninth's twin, and that `40` and `42` aren't `04` and `06` everywhere.

**The third place is the pad's speaker, by what was heard and measured.** With `04`, `06`, `40` or `42` there the pad's capture, the built-in microphone's with the wiring as it is, heard the click at 11 500 to 11 900 where it is quiet otherwise, and `48` gave 3400 to 4000; the maintainer heard the speaker click on those tries. With the sidetone's route set first, the same click reached the left ear at 4700 to 4900, **13.4 to 14.7 ms before the right ear had it by the headphones' own way:** the speaker, the air, the built-in microphone and the sidetone together are that much quicker than the pad's path to its headphones. So `80` in the fifth place is the built-in microphone when the pad finds no headset's, and what delays the headphones, 42 to 48 ms, isn't on the speaker's path, or is much less of it.

**A feedback loop, loud and brief, from the speaker,** the maintainer's word, some tries before 22:15: by the time, `08` or `20` in the third place with the sidetone's route set, the two tries whose capture heard something off the click's time (169 at 48.0 ms early, 281 at 110.8). **The run didn't flag it:** its check for something loud reads the capture around the click and no more. The run was stopped by hand at 538, the pad restarted, and resumed as listed at the maintainer's word, who had said it to mark where it happens. The microphone sources `80` to `8a` in the third place, tried after, were quiet.

**No source in the first, second, third, fourth or sixth place puts what is played back in the left ear once the sidetone's route is set,** the third aside, which does it through the air. In each, the click stayed in the right ear and out of the left for every source; the few middling readings (a left ear at 160 with the capture at 230 to 380, on three tries) are at times that aren't the click's. In the seventh, of six tried: `04` and `06` kept the right ear, and `02`, `08`, `20` and `22` took it, as alone.

**The restart the pad didn't take.** 634 restarts by command that night, the pad back each time with its four interfaces. The last, after the seventh place's `22`, re-registered at 22:29:35 as device 66; the run's next restart was sent some seconds later and the pad stayed device 66 for the twenty seconds the run waits, on the bus, its controller interface bound, the tester at 5053 mV and 92 mA as all night. The run stopped and nothing more was sent. The maintainer had started WinBoat, an Electron program, some three minutes before, and the kernel logged a reset of the pad at 22:30:39 that nothing here sent; a restart sent by hand at 22:31 was taken at once, and the 330 tries after ran clean with WinBoat open or not, which wasn't asked. So another program holding the pad is the likely cause and isn't shown. Whether the command was refused, lost or never written isn't known either: `rig.restart` passes over an error from the write, the pad going mid-answer as a rule, so it can't say which. The pad may be holding the route of the try it was in, the sidetone's and one source in the seventh place.

### Found on 2026-12-21: the rest of the night's run: one place, the seventeenth, puts what is played in both ears with the sidetone's route set

The same night, 22:32 to 23:28, the 330 tries left, the run ending `done` at 936 with no stop; the tester 5050 mV and 92 mA at its end.

**Two tries of 456 left the click in both ears with `80` in the fifth place: `40` and `42` in the seventeenth.** The left ear had it at 17 177 and 17 431 where the right had 17 297 and 17 069, and **6.6 and 6.7 ms before the right**; the capture had a copy at full scale on both its channels, clipped, as with either alone. Read so that night, and wrongly, as [heard after](#heard-on-2026-12-21-the-seventeenth-place-swaps-what-80-carries-and-doesnt-mix-no-route-found-has-a-voice-and-what-is-played-in-one-ear): the seventeenth place mixes a source into the microphone's own path, ahead of where `80` is taken, so the left ear, given the microphone, has what is played with it. That would be the microphone and what is played in one ear, which is what was looked for; and it comes with what is played copied onto the capture, loud, which a host recording that microphone would get too. **Neither is heard yet:** the wiring doesn't carry a microphone after a restart, so whether a voice is in that ear with the click, and whether the click is the same sound or a clipped one, is for a headset and ears.

**No other place does it.** In every place but the third (the speaker, through the air) and the seventeenth, all 24 sources left the left ear quiet, under 140 against the right ear's 14 000 to 17 600. The seventh place went as alone: `04`, `06`, `40` and `42` kept the right ear, the twenty others took it. The ninth and eleventh places gave the capture's copy, on its left channel and its right, for the same four sources, and an exact nothing there for `02`, `08`, `86`, `88` and `8a`: **the eleventh place is the right capture channel's source,** the ninth's twin.

**What the capture heard at other times isn't read.** In the later places many tries have the capture at 200 to 1100 with no pattern by source, some at times that aren't the click's. The capture is the built-in microphone's with the wiring as it is, in a room with someone in it, and the run's mark for heard is low; nothing is made of those.

### Heard on 2026-12-21: the seventeenth place swaps what `80` carries, and doesn't mix: no route found has a voice and what is played in one ear

The same night, 23:36 to 23:55, the splitter out and the headset in the pad's jack and on the maintainer's head from the start, their choice, its own amplifier off. A pad restarted by command; a recording holding its capture open; a melody looped to it, low; routes sent one at a time and the maintainer asked after each. The pad's headphone volume as it starts for the first two, then `50`, the melody halved first.

**With `80` in the fifth place and `40` in the seventeenth: the melody in both ears, clean, and no voice at all.** So the night's reading was wrong: the seventeenth place doesn't mix what is played into the microphone's path. **It changes what `80` carries, from the microphone to what is played.** The wiring couldn't tell the two apart, hearing only what is played.

**Adding `82` in the seventh: the voice in the right ear only, the melody in the left only,** the same at `50`. `82` still carries the microphone; `80` doesn't.

**Each other microphone-like source in the fifth place, the rest kept** (`40` in the seventeenth, `82` in the seventh, the voice in the right ear throughout):

| Source in the fifth | Left ear |
|---|---|
| `84`, `86` | the voice, no melody |
| `88`, `8a` | nothing |
| `20`, `22` | the voice, no melody; whether in step with the right, not noticed |
| `24`, `26` | the voice, no melody, behind the right ear's |
| `90`, `92` | the voice, no melody, behind the right ear's |
| `94` | the voice, no melody, in step as far as an ear tells |
| `96` | the melody, no voice; **and the right ear the melody too, its voice gone** |

`92` and `94` were asked twice, the same each time: the melody had stopped for a minute at the first asking, a loop of this spike's that never started, and was on for the second. `80` in the fifth place was not put back and asked again after the others.

**`96` in the fifth place did more than its place:** the right ear, whose place wasn't written, lost the voice and had the melody again. The pad hadn't restarted, the same device on the bus since 23:35. The microphone's source sent to the seventh place again, with `92` in the fifth, brought the voice back to the right ear. What `96` undoes or sets isn't looked into.

**So no ear had a voice and what is played together, in 936 tries by wire and these by ear.** Every source tried gives an ear one or the other. What the table has is a voice in both ears with nothing played (`84` and `82`, say), or a voice in one and what is played in the other, which the maintainer called good if it were in both. A mix, if the pad has one, is in a value that isn't one of the 24, or not in this table.

### Read on 2026-12-22: the pad's table looks like a codec's selectors, its relatives mix a sidetone by registers, and the firmware image can't be read

While the earcups' run went, nothing sent to the pad for any of this. The maintainer gave a datasheet, Realtek's ALC5624, and a firmware image with the program that would write it; the image and the program were read and not run, a third folder beside them left unopened at the maintainer's word.

**The table so far reads as one selector an output, not as mixers.** The third place the speaker, the fifth and seventh the ears, the ninth and eleventh the capture's channels, each taking one source; the 24 sources in families by their high digit (`0x` and `4x` with what is played in them, `2x`, `8x` and `9x` the microphone at different delays), stepping by two within a family. The microphone at some 13 ms, some 37 and some 110 reads as taps along a chain of processing. This is inference from what was heard and measured.

**The codec is named an ALC5524 by teardowns, with no datasheet found.** The ALC5624 given is an older part and of another kind: analog mixers, its sidetone a bit a microphone in register 10h (bits 15 and 7, a microphone into the headphone mixer, muted as it starts) and two more in 12h. A sidetone so would have no delay to speak of; the pad's has 12.6 ms and comes in three delays, so its codec routes digitally, between its converters, which the ALC5624 can't.

**Realtek's codecs that do route digitally, by the kernel's drivers for them, have a sidetone that is a mix, set by registers.** In `sound/soc/codecs/rt5677.c`: a sidetone source chosen of six (four digital microphones and two converters), a sidetone volume, and a switch that adds it into each DAC mixer beside what is played (`ST L Switch` and `DAC1 L Switch` in one mixer); 87 selectors besides. `rt5682.c`, `rt5663.c`, `rt5659.c` and `rt5668.c` have a sidetone register too. If the pad's codec is of that family, a voice with what is played in one ear is a switch in a mixer's register, and not a value in the table of routes, which would be why the table hasn't one.

**The firmware image tells nothing as it is.** 950 272 bytes, a line of Sony's copyright and then bytes that are random by measure throughout (8.00 bits a byte in fourteen of its fifteen parts): encrypted or packed. The program with it writes firmware to a pad, and its own note says a write is kept even when its last steps aren't run; nothing of it is for this spike.

**The command that reads a codec's register is named and not described.** The tester's list has `CTRL_CODEC_REG_READ` at 129 and the write at 128, numbers it shares with other devices' actions, and uses neither; no source found gives the bytes that follow, an address's width or how many are read. Its list also has `READ_CODEC_FW_INFO` at 3, a read without arguments in the form its other reads take. So the bytes of a register read would be a guess, where the path selector's were read from a source.

### Found on 2026-12-22: the earcups' search, 1203 tries of 1326: no value outside the 24 is a source, one place rings with a microphone in an ear, and the pad hung on a restart

That night, 00:07 to 01:57, the headset's microphone in its folded earcups, the pad's volume as it starts, `factory/tries.py` over `factory/cups.txt`, its tries in `factory/cups-results.tsv`. One ear is given `88`, which is nothing, so a click heard at all is in the other ear, and a click heard again some 13 ms on has the microphone in that ear too. Six known routes told apart so first (`factory/calib-start.tsv`): a click once at 3270 with nothing sent and 2930 with one ear silent, the pad's sidetone as a click and again at 13.5 to 16.1 ms, a microphone in the one live ear quiet at 20, and a microphone in both ears ringing at 17 000 to 21 000 with nothing played.

**The rig waits on states now, and a try is 4.6 s where it was 11.** The maintainer asked, of the project's own rule against timers. Gone: the wait for PipeWire to close the pad's card, 5 s of its own idle timer, for a `Suspend` sent to the pad's nodes and their state read; the pauses after a restart, for the card's `Headset Mic Jack` control, on some 0.6 s after the pad is back, and for the capture's first sample that isn't nothing, the pad giving exact silence a second longer while it changes microphones; each volume read back; the recorder running before a click. Both of those waits were states the pauses had hidden. The three deadlines that stop an unattended run stay, the maintainer's word, a pad that never returns sending no event.

**Three things the quicker rig got wrong, each found by its results and put right.** Commands sent one after another are lost: of three, one in 7 tries of 20, at random (`factory/drop2.tsv`), and none of 20 when a try's whole route went as one command; the pad's status report (`81`) says nothing after a path, so there is no state to wait on between two, and a try is one command now. The 63 tries made as three are void, in `factory/cups-void.tsv`. The rig knew the pad's new nodes from its old by ids, which PipeWire gives out again, and stopped once for a pad that was back; it goes by their serials. And the desktop's sound went to the pad each time it came back, the maintainer's chosen sink being this project's own, gone with the daemon stopped, and the pad next in their stored order; the maintainer stopped their browser for the run. The readings while it played were raised, 30 to 200 where 10 to 15 is usual, and none like a click.

**No value that isn't one of the 24 sources plays anything in an ear.** All 231 of them alone in the fifth place with the seventh silent, and all 231 in the seventh with the fifth silent: 462 tries, every one quiet, two commands each and none lost, a lost one being a click. So a source that is itself a voice and what is played isn't among the table's values.

**With a microphone in the one live ear (`84` in the fifth, `88` in the seventh), each source in each other place, 432 tries as one command each: quiet in 411.** Eight are the copy on the capture, `04`, `06`, `40` and `42` in the ninth place and in the eleventh; ten an exact nothing on a capture channel; one faint and no click. **Two ring: `40` and `42` in the nineteenth place,** at 17 827 and 17 081 on both channels, the second with the click again at 17.5 ms. A microphone in one ear alone doesn't ring, at 20; these do, as a microphone in both ears does. What that is, a voice and what is played in the one ear, or a loop made louder with nothing played in it, the earcups can't say, and nothing is read into it: the wire's one candidate was read so and was wrong. It is for a headset on a head, off it first. `40` and `42` in the seventeenth place, which change what `80` carries, were quiet with `84`.

**The same with `86` for the microphone was 309 tries of 432 when the pad hung:** 290 quiet, the same eight copies, eleven nothings; the nineteenth place not reached, 123 tries left.

**The pad hung on a restart, as on the night before.** At 01:56:59, the fourth restart in fifteen seconds: on the bus as device 92 with its three sound interfaces, its controller interface bound to no driver that registered, no raw node, the tester at 74 mA where the night's was 93, the reading of the night before's hang. The rig stopped at once, as made to, and nothing was sent. Some 1400 restarts that night before it; the guard against it, the pad's nodes suspended before a restart, was in place and by state. So that guard isn't the whole of the cause, and a restart every 4.6 s may be part of it, which isn't shown. It wants unplugging by hand.

**The codec's firmware information was read,** the maintainer's word, the first read under [the deviation](#deviations): `80 06 03`, once. Report `81` answered at once: `81 06 03 02`, then `0a 00 02 00` twice and the text `20260317161024`. A status of complete, two version fields alike, and a build stamp of 2026-03-17; no name of a chip. So the audio device's third action is that read, the status report answers a read where it says nothing of a path, and the pad heard a click after as a pad just started does. The read was sent while the run still went, a signal having gone to the run's shell and not to it; the run's five tries around it were taken out and made again.

### Heard on 2026-12-22: a voice and what is played in one ear, and in both, by the nineteenth place; metallic, and not usable so

That night, 02:00 to 02:15, the pad unplugged and plugged in by the maintainer after its hang and found whole, the headset on their head with its microphone at their mouth, its own amplifier off, the pad's volume as it starts. A recording holding the capture open and a melody looped low, as the night before. The route that rang in the earcups was sent with the headset off the head and its microphone pulled away first: the capture stayed at a peak of 16, no ring.

**Two commands, in this order, from a pad just restarted, put the maintainer's voice and the melody together in the left ear,** the right silent, the voice "natural, no delay":

1. `84` in the fifth place, `88` in the seventh and `40` in the nineteenth, as one command. Heard after it: the melody in both ears and no voice, as a pad with nothing sent.
2. `84` in the fifth and `88` in the seventh again, the nineteenth left as it was.

Done twice, the second time from a restart, the same each time. Why the first command alone doesn't do it, the same three values, isn't known; the table keeps more than a value a place, as found before.

**It is a mix inside the pad, and not through the air.** The pad's speaker was silent, by the maintainer's ear at it, and the melody in the ear didn't change with the microphone covered. And **what the pad gives a host as its microphone has none of the melody in it:** a mean of 18 and a peak of 100 on both capture channels over three seconds with the melody playing, where the seventeenth place's route put a copy there at full scale.

**`84` in the seventh place too puts both in both ears,** the same source in each, so what is played is one channel of it in both.

**Both are metallic, the voice and the melody, and the maintainer wouldn't use it so: "too distorted".** What was tried against it, each asked after:

| Tried | Heard |
|---|---|
| the melody at half its level | the melody lower, both as metallic |
| `42` in the nineteenth for `40` | no change |
| echo cancelling on, by the pad's ordinary setting | no change |
| noise cancelling on, echo cancelling off | no change |
| `88`, nothing, in the nineteenth | the voice alone, clean |

So `84` by itself is a clean voice, and the metallic sound comes to both with a source of what is played in the nineteenth place. A plain adding of two signals wouldn't change the voice; whatever joins them there works on both. What that is isn't known, and no guess of it is written here.

**`86` isn't `84`'s twin in this.** With `42` in the nineteenth and `86` in the fifth place for `84`: nothing in either ear, where `86` alone was a voice the night before; `42` in the twentieth as well changed nothing. A guess that the nineteenth and twentieth were a left and a right was wrong.

**What this leaves.** The table of routes does reach a voice with what is played, in both ears, at the pad's own delay and without spoiling what a host records; and not cleanly. Whether another microphone's source has a place that does it cleanly is what the 123 tries left with `86` and tries like them with the others would say.

### Found on 2026-12-22: the codec's register read answers a placeholder, and one write changed nothing that could be seen

That night, 02:32 to 02:50, the earcups' run paused for it at the maintainer's word; `factory/regread.py` and `factory/regprobe.py`.

**The read is taken and gives nothing.** `80 06 81` and bytes after it, then the status report: `81 06 81 02`, complete, and `ef be ad de`, which is 0xDEADBEEF, for every one of 27 forms. No bytes; one byte (`00`, `fe`, `ff`); two in either order; an address and a length in either order; four bytes in either order, among them `0x18002ff4` and `0x18002ff0`, where Realtek's codec of 32-bit registers that the kernel has a driver for (`rt5514.c`) keeps its name, and `0x18002004`. The same with the pad's card closed and with its capture and playback open. The codec's information, asked in the same breath, came back as before, so the commands reach the pad. A value of four bytes says registers of 32 bits; the same placeholder for every address says the read isn't done: left out of this firmware, or wanting a mode of the factory's that isn't known, or an address given some other way. Which isn't known.

**One write, all its bytes nothing, changed nothing that was measured.** The maintainer allowed writes that night ([a deviation](#deviations)) and, the read being what it is, one probe before any other: `80 06 80` and zeros, once, the headset off the head. The status report, which held the read's answer before it, read all zeros after and never said complete, as after a path; the read after gave the placeholder still; the codec's information the same; a click heard at 4095 before was 4104 after; and after a restart 4085, as a pad just started. So the pad takes the command, and whether it wrote anything can't be told. A reset of the codec, which a write of nothing to its first register is on Realtek's other codecs, would have been heard in the click, and wasn't.

**So the registers are out of reach as things are.** Nothing can be read back, so any further write is to an address that can't be checked, in a form that can't be confirmed, with an effect that would have to be found by ear.

**The run's part before the pause:** `86` in the fifth place finished but for twelve tries, 852 of 864. It rings with `40` in the nineteenth place, at 19 663, as `84` does, and not with `42`, at 251. The 720 tries of the other sources that carry a microphone (`factory/mics.py`) aren't begun.

### Read on 2026-12-22: the register commands are shut in every firmware anyone tried, the codec is a voice processor, and nobody has published the table of routes

Two agents read the web that night, the maintainer's asking, nothing sent to the pad for it. Each claim below is as they marked it: stated by a source, read in code, or their inference.

**The register read gives the placeholder on other pads too, and has for years.** The library dualsense-ts, in [its notes on these commands](https://cdn.jsdelivr.net/npm/dualsense-ts@6.16.1/dist/hid/dsp.d.ts): the read "returns 0xDEADBEEF for all tested addresses (0x0000 to 0x03FF, 0xFA00 to 0xFAFF). The register bridge appears to be disabled in production firmware", on a codec's firmware built 2020-08-18, where this pad's is of 2026-03-17. Its form for the read and the write, two bytes of address, the high first, and then the data, is its authors' guess by their own word, and their probing "didn't make any useful discoveries". No source gives a form that works, a map of the registers, or a mode that opens them. So the read isn't a form not yet found, and [the write that changed nothing](#found-on-2026-12-22-the-codecs-register-read-answers-a-placeholder-and-one-write-changed-nothing-that-could-be-seen) is most likely shut the same.

**The one unlock known is for keeping calibration, and stays out.** The archived PS5 developer wiki and dualsense-ts have a command that unlocks the pad's stored settings for writing; nothing ties it to the codec, and it is of the kind this plan never sends. The same sources list what stores or flashes, among the audio device's own actions the microphone's calibration stored (3 on another device, 9 the speaker's gain kept): none was sent and none is to be. Devices 15 and 16 of the test commands write firmware, to the codec and to the pad's main processor.

**`80 06 03`, sent once that night as a read of the codec's firmware information, is named a setting of that version by the wiki.** The tester's list names it a read; it took no bytes from here and answered with a version and a build stamp, the same before and after. Nothing shows it set anything. It is written down because the two sources disagree on what it is.

**The parts, by the wiki's names:** the pad's main processor, a Sony part said to be a MediaTek one with a signal processor in it, is "Spider"; the codec, Realtek's ALC5524, is "Venom", and takes firmware of its own. No datasheet of the ALC5524 is public. The nearest that is described, by a poster who looked, is Realtek's ALC5520, a processor for voice with several microphones; the pad has two built in. Teardowns disagree on the speaker's amplifier, a Nuvoton part in one and a Realtek in another, perhaps by the board's revision.

**Nobody has published the table of routes.** dualsense-ts and dualshock-tools have the two values this spike began from, the speaker and the headphones for a test tone; dualsense-ts tried values to 10 and found nothing, so never reached a source above `0a`. The places and the 24 sources found here are past what is public.

**The capture's two channels have names in the pad's ordinary report,** by the controllers wiki's structures: a field of two bits chooses what they carry, `CHAT_ASR`, `CHAT_CHAT` or `ASR_ASR`, a channel for talk and one for speech recognition; another chooses the output, left and right to the headphones or to the speaker. Both were swept on 2026-12-21 with the rest of the two audio controls, and none was a sidetone.

**A clean sidetone on the codec's relatives is a register's,** read in the kernel's `rt5677.c`: taken straight after the converter, before any processing, and summed into the DAC's mixer beside what is played, with a source, a volume and a switch of its own. Its register is at a different address on each relative.

**An explanation offered for the metallic sound, its author at about even odds on it:** the sources are pairs, an even value the left and the next the right; the seventeenth and nineteenth places are the two inputs of a noise suppressor or beam-former made for two microphones; `80` follows the first nearly as it comes, which is why what is played took the voice's place there, and `84` is the two combined, so what is played, given as a second microphone, is blended with the voice by something made for two microphones. If so the mix heard is a voice processor misused, and isn't to be made clean. **A test of it without ears or registers:** `84` on a capture channel, a steady tone and then a sweep played with `40` in the nineteenth place, and the capture read: a tone that fades in a few seconds is a suppressor at work, notches at even spacing a comb, nothing above 8 kHz a path made for voice.

**Not found by either:** anyone else's measure of the pad's delays; whether a PS5's own sidetone setting reaches a headset in the pad's jack, or where it would be mixed; a comparison of the audio parts across the pad's revisions.

**Four more writes, in the one form in print, changed nothing either; the line ends here.** At 03:00 that night, the maintainer's word, "a few more forms, then end": `factory/regwrite.py`, two bytes of address, the high first, then the value, to registers that on Realtek's relatives would show in a click heard through the earcups. `00 19 00 00`, the DAC's volume to its least: the click 4029 before and 4032 after. `00 24 00 40`, the RT5682's sidetone on: 4018 and 4023, heard once. `00 13 00 5f` and then `00 2a 00 00`, the RT5677's sidetone and its mixer's switches: 4021 and 4025, heard once. No answer in the status report to any, the read of each address the placeholder after, and the pad as started after each restart. **So the register commands do nothing on this firmware that can be found, as the other project had it, and no more are sent.**

### Found on 2026-12-22: the nineteenth place's mix measured: what is played comes back chopped at 125 Hz and cut near 11.5 kHz, and it is on the capture too

That night, 03:03 to 03:55: the 720 tries of the other sources that carry a microphone (`factory/mics.py`, `factory/mics-results.tsv`), all made, no stop; then a tone and a sweep played with both ears silent and the capture read (`factory/mixmeasure.py`), the maintainer's word given before for it to be run unasked. The headset's microphone in its earcups throughout.

**Every source that carries a microphone but two reads loud with `40` or `42` in the nineteenth place.** Each of `80`, `82`, `20` to `26` and `90` to `96` in the fifth place with the seventh silent, and each of `04`, `06`, `40` and `42` in each other place, a command a try: 720 tries, 629 quiet, 80 the copy on the capture's ninth and eleventh places, and nine at 16 900 to 19 900, all in the nineteenth place with `40` or `42`: for `20`, `22`, `24` (both), `26`, `80`, `90`, `92` and `94`. `82` and `96` stayed quiet there. Two faint, `40` in the first place with `20` and `22`, at 527 and 785. With `84` and `86` before, that is every microphone's source but two.

**Those weren't rings. What is played is on the capture, by wire.** With `88` in both ears, so that nothing is played to hear, and `40` in the nineteenth place, the capture as it starts has the test signal on both its channels, 8 dB under what was played. The tries' loud readings, just under the mark this rig calls a copy, were that: the click, given to the host as its microphone. So [the earcups' two that rang](#found-on-2026-12-22-the-earcups-search-1203-tries-of-1326-no-value-outside-the-24-is-a-source-one-place-rings-with-a-microphone-in-an-ear-and-the-pad-hung-on-a-restart) were misnamed, and what was [heard](#heard-on-2026-12-22-a-voice-and-what-is-played-in-one-ear-and-in-both-by-the-nineteenth-place-metallic-and-not-usable-so), that the capture had none of the melody with `84` in the ears, doesn't hold for the route with the ears silent. The table's state differs between the two; which part of it decides isn't found.

**What the nineteenth place does to what is played, measured:**

| On the capture | The 1 kHz tone, four seconds | The sweep, 100 Hz to 20 kHz |
|---|---|---|
| `40` itself in the ninth place, for comparison | as played, steady, everything else 64 dB under it | flat to 16 kHz |
| `84` in the ninth, nothing in the nineteenth | nothing: 24 of 32 768 | nothing |
| `84` in the ninth, `40` in the nineteenth | 3 dB under, steady | 6 dB under at 100 Hz, 3 under to 10 kHz, 17 under at 12.8 kHz, 23 at 16 |
| the capture as it starts, `40` in the nineteenth | 8 dB under, steady, both channels | the same shape, 5 dB lower |

One command or the listening's two gave the same on the capture. **The tone doesn't fade,** so nothing is suppressing it as noise. **And it isn't a tone any more:** read closer in the last take, its strongest lines are at 875 and 1250 Hz, with 500, 2000, 1625, 250 and 125 behind them, and 1000 Hz itself 19 dB under the strongest. Every line is a multiple of 125 Hz. So what is played is cut into pieces 8 ms long and joined badly, 125 times a second, and limited to some 11.5 kHz, a path of 24 000 samples a second by that.

**That is the metallic sound, and it isn't a setting.** Blocks of 8 ms that don't join are what a voice's processing chain makes of a signal given to it at the wrong rate or the wrong block. It agrees with [the agents' reading](#read-on-2026-12-22-the-register-commands-are-shut-in-every-firmware-anyone-tried-the-codec-is-a-voice-processor-and-nobody-has-published-the-table-of-routes) in kind, an input of the voice processor given what it wasn't made for, and not in its detail: nothing here shows two microphones being combined. The maintainer's voice was metallic with it too; why isn't measured.

**So the table of routes has no clean way to a voice with what is played.** Searched: the 24 sources alone in every place; every other value in the two ears' places; with each of the twelve sources that carry a microphone in an ear, the sources that carry what is played in every other place, and for `80`, `84` and `86` all 24. One place joins the two, and garbles both. What the pad has that is clean stands as found: its sidetone at 12.6 ms in one ear with what is played in the other, or in both ears with nothing played; and its microphone some 70 ms sooner for a host.

### Found on 2026-12-22: the four sources from `44` to `4a` are no microphone in an ear, and `4a`'s quick repeat didn't come again

That morning, 10:06 to 10:09, asked for by the maintainer after another agent's reading of these findings named `4a` as worth a look: it had given the quickest repeat of any source, [8.2 ms](#found-on-2026-12-21-the-pad-restarts-by-command-and-its-sidetone-is-heard-natural-no-delay) and 10.1, was never listened to, and was in neither run of the sources that carry a microphone. The headset's microphone in its earcups, a command a try, each from a pad restarted (`factory/fours.txt`, `factory/fours.tsv`, `factory/fours-again.tsv`). 38 tries, no stop.

**None of `44`, `46`, `48` and `4a` in an ear gives the click again.** In the fifth place, what is played left in the seventh, the click is heard once at 2040 to 2090, and in the seventh at 3110 to 3140: the other ear's, as with any source that plays nothing. `80` beside them gave it again after 16.1 and 16.2 ms, and after 12.6. With the other ear silent (`88`) each is quiet, 13 to 22.

**`4a`'s repeat of the day before is not found:** in the seventh place six times and the fifth six, none again but one after 144.8 ms, which is no sidetone's. Yesterday's two readings stand as written and aren't explained; the rig then sent some tries as several commands and waited by the clock.

**With `40` or `42` in the nineteenth place they read as the sources that carry a microphone did,** 16 750 to 19 750, which is [the click on the capture by wire](#found-on-2026-12-22-the-nineteenth-places-mix-measured-what-is-played-comes-back-chopped-at-125-hz-and-cut-near-115-khz-and-it-is-on-the-capture-too) and nothing of an ear. Not all: `48` in the fifth with `40` was quiet and with `42` loud, and in the seventh with `40` `46` and `48` were quiet and `4a` faint, 525, once again after 49.5 ms. So the source in an ear's place changes whether the nineteenth place reaches the capture, for sources that aren't microphones too; what decides isn't looked into.

**So the wider run wasn't made, nor the listening,** both the maintainer's choice beforehand for the case that one of the four read as a microphone. The other agent's other proposals were answered from what is above: the table's other places and every other value in the ears' are searched, the table can't be read back, the firmware's image is encrypted, and the registers are closed.

### Found on 2026-12-22: no unnamed bit of the pad's ordinary output report is a sidetone

That morning, 10:23 to 10:30, at the maintainer's word after the same agent's second reading: that a PS5 has a sidetone setting, so the pad must take one by its ordinary report. The first isn't shown for a pad's jack: Sony's own pages say the setting "isn't available for all headsets" and that its own headsets keep it themselves, and the maintainer has no PS5 to try. The second was cheap to try. The headset's microphone in its earcups, what is played left in both ears, the table of routes untouched; a report a try, each from a pad restarted (`factory/outrep.py`, `factory/outrep.tsv`). 79 tries, no stop.

**Tried, a bit at a time:** each of the six bits of the report's third flags that nobody names, alone; then with all six set, each bit of the four unnamed bytes after the triggers' effects, of the unnamed byte after the haptics' flags, of the haptics' flags and of the motors' power; each of the upper six bits of the mute light's byte with its flag; and each bit of the power saving byte with its. Not tried: rumble, the triggers' effects and the lights; the two audio controls, [swept the day before](#found-on-2026-12-21-no-bit-of-the-pads-audio-controls-moves-the-delay-and-none-is-a-sidetone); a value of more than one bit, or two bytes together.

**Every try heard the click once, as a pad just started does,** 3985 to 4050, and none again. `80` in the fifth place by the table of routes, before and after, gave it again after 16.1 and 13.5 ms, so a sidetone would have shown. A level given as a byte would have been loud enough at its upper bits.

**The pad takes the report:** of the power saving byte, bit 4 made the capture nothing but zeros, the microphone's mute, and bit 6 silenced the headphones, the click not heard, 10. Its bits 0 to 3, 5 and 7 changed nothing heard here.

**Corrected the same morning, by the controllers wiki's table of the report, which the maintainer gave:** the run above took the report's layout from memory and had three things wrong. The four bytes after the triggers' effects are the host's timestamp, given back in the pad's input report, and no setting: those 32 tries tried nothing. The haptics' flags and the motors' power each have a flag of their own in the second flags, bits 5 and 6, which wasn't set, so those 16 were very likely not taken. And of the third flags, bits 2 and 3 are named, both of rumble; bits 4 to 7 are the unused ones. Made again with the flag (`AGAIN=1`, `factory/outrep-again.tsv`), 10:37 to 10:38: each bit of the haptics' flags, and each bit of the unnamed byte after them with that flag and the third flags' unused four. 16 tries, the click once in each, 3970 to 4045, and `80` after them again after 16.1 ms. The motors' power wasn't made again, being named whole. What stands of the first run: the third flags, the unnamed byte, the mute light's values and the power saving byte, whose bits the table names as found, bit 4 the microphone's mute and bit 6 the headphones'.

**So nothing a host writes in the ordinary report is found to be a sidetone:** the named settings and the audio controls' unnamed bits before, and these now. Left untried then: what a PS5 does, and the targets of the feature report `0x21`, [tried next](#found-on-2026-12-22-the-feature-report-0x21-sets-the-microphones-gain-and-the-headphones-level-until-a-restart-and-no-target-of-it-is-a-sidetone).

### Found on 2026-12-22: the feature report `0x21` sets the microphone's gain and the headphones' level until a restart, and no target of it is a sidetone

That morning, 10:39 to 10:41, the maintainer's choice from what was offered: a read, then a target that is known, then the unknown ones, stopping at anything a restart doesn't clear. The report is in the pad's descriptor with four bytes after its number (`85 21 09 27 95 04 b1 02`); the wiki has it as a target, a volume and two bytes unknown, with target 1 the speaker and 3 the microphone. The headset's microphone in its earcups, what is played left in both ears; `factory/feat21.py` reads it, `factory/feat21run.py` writes it, a write a try from a pad restarted, to `factory/feat21.tsv`.

**It can't be read:** a GET of it stalls, asked for 5 bytes or 64, twice.

| Written, the two last bytes nothing | The click on the capture, 3980 to 4030 from a pad just started |
|---|---|
| Target 3, volume `20` | 11 305 |
| Target 3, volume `10` | 2851 |
| Target 2, volume `20` | not heard: 10 |
| Targets 0, 4, 5, 6 and 7, volume `20` | as just started, 4020 to 4035, once |
| Target 1, volume `20` | as just started |

**Target 3 is the microphone's gain,** 12 dB between `10` and `20`, three quarters of a decibel a step if it is even, which would put the pad's own start near `14`. **Target 2 is very likely the headphones' level:** at `20` the click wasn't heard by the microphone in the earcups; one value, and not tried higher. The speaker's target changes nothing with headphones in, as it would.

**None of it outlasts a restart.** After each write the pad restarted by command heard the click as a pad just started, 3977 to 4029. So the report is a setting of the running pad and keeps nothing.

**No target is a sidetone:** none of the eight gave the click again. Tried at one volume each but the microphone's, and with the two last bytes nothing; those two bytes aren't tried.

**One stop, the rig's own:** the first write, the microphone's at `20`, read as loud by the rig's rule, a peak over 9000, and it restarted the pad and stopped; the pad was as just started, twice. The rule was changed for this run to write loud down and go on, the next restart being the check. The microphone's target at `10` and the speaker's were added to the run beyond what was said beforehand, both known targets.

**So the ordinary reports are done as far as a single value goes:** the output report's named and unnamed bits, and this report's eight targets. The pad's sidetone is reached by the factory's table of routes and by nothing else found.

### Found on 2026-12-22: `80` on the pad's capture is the microphone 75 ms sooner, and a loop through PipeWire with it is 81 to 87 ms: "late but tolerable"

That morning, 10:52 to 11:30, after the same agent's third reading, which had a loop through PipeWire at 12 to 20 ms by a small quantum: [measured the day before](#found-on-2026-12-21-the-delay-is-the-pads-own-and-no-quantum-removes-it) at 156, the delay being the pad's. What hadn't been measured is that loop with the pad's sooner microphone on its capture. `factory/capture.txt` and `capture.tsv` have the sources' times; the loop is `delay/measure.sh 0.7 64` as before, its numbers here and in no file.

**Each source that carries a microphone, in the ninth place, the left capture channel, against the right as the pad starts,** a command a try from a pad restarted, the click played to both ears:

| In the ninth place | The left channel hears the click sooner by |
|---|---|
| `80` | 74.7 ms |
| `82`, `84` | 69.3 ms |
| `20`, `22`, `94`, `96` | 45.3 ms |
| `90` | 2.7 ms |
| `24`, `26`, `92` | nothing: with the right |
| `86` | the channel nothing but zeros |

All but `24`, `26` and `86` at nearly twice the right's level, 7130 to 7200 against 4020 to 4070. **`20` read 72.0 ms sooner [the day before](#found-on-2026-12-21-a-microphone-72-ms-sooner-in-the-pads-table-and-a-sidetone-in-the-pad-at-52-ms), twice, and 45.3 now:** then by another program and from a pad reconnected by hand with other places written before it; which of those it is isn't found. The order agrees with what each source gave [in an ear](#found-on-2026-12-21-80-is-a-microphone-so-the-pad-has-a-sidetone-at-126-ms-and-the-table-keeps-more-than-a-value-a-place): `80` soonest.

**The loop through PipeWire at a quantum of 64, the headset's own amplifier off:**

| The pad's capture | The click again after |
|---|---|
| As the pad starts | 155.7 ms |
| `80` in the ninth and eleventh places, five starts of the pad | 82.1, 81.3, 84.0, 86.7, 87.4 ms |

What is played stays in both ears, the ears' places untouched. So a voice through a host is some 70 ms sooner by one command, to its own ears or another pad's: the intercom's delay nearly halved, as [was reckoned](#found-on-2026-12-21-a-microphone-72-ms-sooner-in-the-pads-table-and-a-sidetone-in-the-pad-at-52-ms) and is now measured.

**Heard by the maintainer, with their own PC's sound playing: "late but tolerable",** their voice faint at the first two levels and judged at 0.5 and 0.7, the same at both; the PC's sound in both ears, clean. Against "natural, no delay" for the pad's own sidetone and "a clear echo" for the loop by the microphone the pad starts with. **What they heard was later than the 82 measured, by two things found after:** the headset's amplifier was on, which the maintainer said afterwards, and the loop read 96 ms with it on; and the loop for listening was started on a card already open, which kept a larger buffer, 1280 frames waiting to be played against 700. Some 110 ms by those, not measured as it was heard.

**PipeWire's headroom isn't where the host's part can be cut.** The pad's nodes say a headroom of 512 frames on playback and 128 on capture. Set to nothing on the running nodes, the card opened again: the same, 699 to 733 frames waiting against 684 to 701 untouched, and the loop 87.4 ms against 86.7 in one start. Set to 512 by hand it was 1291 frames and the loop 12 ms longer, so the number the node shows isn't what it runs with untouched. At a quantum of 32, with the amplifier on, 92.6 ms against 96. So of the 82 some 15 ms waits in the host's playback buffer at a quantum of 64, and the rest is the pad's. Not tried: `api.alsa.disable-batch`, which is given when a node is made, by a rule of WirePlumber's, and so wants the maintainer's configuration changed.

**Three of the takes don't count:** made with the headset's amplifier on, the maintainer having forgotten it, they read 96 to 112 ms and louder; and the four after had the room's own sound in them, the gaps read from the bursts that follow the click.

### Found on 2026-12-22: a WirePlumber rule takes 12 to 16 ms off the host's part: the loop at 70 ms with `api.alsa.disable-batch`

The same morning, 11:40 to 11:50, the maintainer's word given for a rule in their own WirePlumber configuration, for WirePlumber to be restarted as needed, and for the rule to be removed whatever it showed. The headset's amplifier off, the room quiet, the microphone in the earcups; `80` in the ninth and eleventh places and `delay/measure.sh 0.7 64`, twice a pass, each from a pad restarted. The rule matched the pad's two nodes by name (`~alsa_(input|output).*DualSense.*`) in a file of its own under `~/.config/wireplumber/wireplumber.conf.d/`, a folder that wasn't there before and isn't now.

| The rule's properties | The click again after | Waiting in the host's playback buffer |
|---|---|---|
| None, as the machine is | 81.1 and 87.0 ms | 700 and 732 frames |
| `api.alsa.disable-batch = true` | 69.9 and 70.8 ms | 105 and 114 frames |
| That and `api.alsa.period-size = 64` | 80.9 and 77.1 ms | 416 and 537 frames |

**PipeWire takes a card on USB for one that reports its position in batches,** and keeps more waiting for it; told that the pad isn't one, it keeps some 110 frames where it kept 700, and the loop is shorter by that. With the rule the nodes say a period of 1024 and a headroom of nothing and 32. **A period asked for with it undoes most of the gain,** and at a quantum of 32 with both nothing was played at all, the capture quiet, once.

**So the loop by the pad's sooner microphone is 70 ms on this machine,** of which the host's buffers are now a few milliseconds and the rest the pad's and the graph's. Two starts a row and no more; nothing listened to; whether the pad's sound breaks up over minutes with the rule, which is what the batch setting guards against, wasn't looked at.

**The rule, for a NixOS configuration,** as the maintainer would write it and this spike didn't:

```nix
services.pipewire.wireplumber.extraConfig."52-dualsense-no-batch"."monitor.alsa.rules" = [
  {
    matches = [ { "node.name" = "~alsa_(input|output).*DualSense.*"; } ];
    actions.update-props."api.alsa.disable-batch" = true;
  }
];
```

**With the rule in the maintainer's NixOS configuration, the same afternoon:** put there by them for this machine alone and activated, the pad's two nodes carrying the property and no other card's. The loop five times more, each from a pad restarted: 69.5, 69.7, 74.6, 70.0 and 74.0 ms, with 128 to 166 frames waiting. **And a minute of a tone at a quantum of 64, read back by wire** (`factory/dropouts.py`, `40` in the ninth place): no gap in 59.8 seconds, one block of 10 ms a seventh under its level a second in, and one error counted by PipeWire on one of the pad's nodes. One small break at the start and none after, in a minute; longer isn't tried.

**Heard by the maintainer with the rule in, the headset's amplifier off, the loop at 0.7 and started on a card just closed, 170 frames waiting: "better, still late"** than the morning's, their own PC's sound in both ears clean, with no crackle heard. So some 70 ms is better than some 110 and is not the pad's own sidetone.

**Corrected later the same day:** with the rule PipeWire slips samples two or three times a second in what it sends the pad, [found on the USB wire](#found-on-2026-12-22-the-pops-are-the-wireplumber-rules-not-the-pads-with-apialsadisable-batch-pipewire-slips-samples-two-or-three-times-a-second); the minute's tone here couldn't show it. The rule is not to be used.

**It isn't the daemon's to set:** the property is given when WirePlumber makes the card's node. What a setup could do about it, if anything, is a line in the guide.

**Put back:** the file and its two folders removed, WirePlumber restarted, the pad restarted, its nodes without the property again.

### Found on 2026-12-22: the delay taken apart by wire and on the USB wire: the host some 4 ms, the pad 43 out and 24 in by its soonest microphone

That afternoon, 12:00 to 12:45, the maintainer asking whether the delay's parts could be told apart at once. The splitter back in the pad's jack, its headphones to the motherboard card's line input and that card's line output to its microphone; the WirePlumber rule in; a quantum of 64. `delay/leg.sh` times one leg in the graph's own time, a recorder of two channels taking a sink's monitor in one and a source's capture in the other, so no clock but the graph's is in it; `factory/usbwire.py` reads a capture of the pad's bus by usbmon for when the click crossed the wire each way. The bus is shared with the maintainer's keyboard and security key, their choice to stay on it: each capture was seven seconds, only the pad's isochronous packets were read, by its device number, and each file was removed when read.

**The motherboard card alone,** its line output cabled to its line input: 4.1 to 5.1 ms round, ten takes. Taken as 2.3 each way below, which isn't shown.

**The legs, the card's 2.3 ms in each:**

| Leg | The click after |
|---|---|
| Out: played to the pad, heard at its jack | 48.0 to 48.7 ms; from another start of the pad 50.5 to 53.1 |
| The same with `06`, `40` or `42` in the fifth place | 45.4 to 49.4 ms: no source that carries what is played is sooner |
| In, the capture as the pad starts | 95.8 to 96.8 ms |
| In, `80` or `82` in the ninth place | 27.1 to 27.2 ms |
| In, `84` | 32.5 ms |
| In, `20`, `22` | 51.2 to 51.3 ms |
| In, `94`, `96` | 51.5 ms |
| In, `90` | 94.2 ms |
| In, `24`, `26`, `92` | 96.8 ms |
| In, `86` | the capture nothing but zeros |
| The pad alone: into its microphone, `80` in the fifth place, out at its jack | 17.4 to 18.4 ms, so 12.7 to 13.7 of the pad's own |

Three takes a row and five for the out leg and the pad alone, a take to a take within a tenth of a millisecond for most. **The pad's sidetone by wire is what it was by air,** 12.6 ms. **`80` is 69 ms sooner than the capture as it starts,** where the click by air read 74.7, and `20` 45, as by air. **The legs make the loop:** 48.3 out and 27.2 in, less the card's 4.7, is 70.8 ms, and the loop measured whole was 69.5 to 74.6.

**On the USB wire, by the pad's own copy,** `40` in the ninth place, which gives what is played back on the capture: the click came back on the wire 56.29, 56.34 and 56.44 ms after it went out, and by the graph's time 59.7, 60.2 and 60.8. **So the host, out and in together, is 3.4 to 4.4 ms,** and most of that is what waits to be played, 171 frames when read. An out transfer was a packet or two and was on the wire one to two milliseconds after it was given.

**The loop's 71 ms, then:**

| Part | About |
|---|---|
| The host, graph to wire and wire to graph | 4 ms |
| The pad, the wire to its jack | 43 ms |
| The pad, its jack to the wire, by `80` | 24 ms |
| By the capture as the pad starts, in place of that | 93 ms |

The split of the host's 4 between out and in is by the frames waiting and not measured, some 3 and 1. **Nothing on the host is left to cut that matters:** 67 of the 71 ms are inside the pad, the larger part on the way out, which no source in the table shortens.

**The pad doesn't take a line output for a microphone** but for a moment after the plug goes in: after a restart it says its headphones are in and its microphone isn't, and takes its built-in one; told to take the external one only, its capture is nothing. The motherboard's output kept awake changed nothing. So the in legs were made after a reseat by the maintainer and without a restart between sources, the ninth place written and nothing else; the capture as it starts was measured both from a pad restarted and so, the same. Two runs before that were lost to it, each restart waited for a minute. A resistor across the splitter's microphone contact would likely cure it and wasn't tried. The night's wired run didn't use the microphone's side.

### Found on 2026-12-22: the pad holds 33 ms of what is played, and a short break in the stream empties it: its 43 ms become 12, at will, with no factory command

That afternoon, 13:00 to 13:40, the maintainer's choice of what to look into next: the 43 ms from the USB wire to the jack, the loop's largest part. The splitter in, usbmon as before. Nothing but ordinary USB audio was sent to the pad.

**The pad has one format and no other to try:** four channels of 16 bits at 48 000, a packet a millisecond, its playback endpoint adaptive and its capture's asynchronous (`/proc/asound`'s `stream0`).

**A new stream doesn't change it, nor the quantum:** the out leg from twenty starts of the stream at a quantum of 64, the nodes suspended between, 50.0 to 51.4 ms, this start of the pad some 2.5 ms slower than the one before it. At 256, 61 to 81; at 1024, 82 to 86, the host keeping more; at 32, 49.2 twice and nothing played at all twice.

**A break does.** `factory/stall.py` plays two clicks to the pad by `aplay` on its own device, PipeWire's nodes for it suspended, and between them stops `aplay` for a time, so its buffer runs out and the packets to the pad break off. Each click is timed where it crosses the wire and where it leaves the jack; the second's wire-to-jack time less the first's is how the pad's own delay changed. With no stall that reads −0.06 to −0.09 ms, six times.

| The break in the packets | The pad's delay after it |
|---|---|
| None | as before |
| 10 ms | 9.08 ms less |
| 18 ms, three times | 15.08 and 17.08, 17.08 ms less |
| 28, 30 ms | 27.08 and 29.07, 29.09 ms less |
| 32 ms, twice | 31.07 ms less |
| 34, 36, 40, 50, 66, 119, 167, 267, 970 ms | as before |
| A new stream after 222 ms, and after 2011 | as before |

**So the pad keeps some 33 ms of what it is sent before it plays it,** goes on playing from that while nothing arrives, and doesn't fill it again when the packets come back: a break shorter than what it holds leaves it holding less by the break, a millisecond off. A break longer runs it dry, and then it starts again as a stream just opened, full. **With a break of 32 ms the pad's 43 ms from the wire to the jack are 12.**

**It lasts, and it is clean.** After a break of 28 ms, the delay at 5, 10, 20, 40 and 70 seconds: 27.08, 27.17, 27.36, 27.74 and 28.29 ms less, where with no break the same clicks read 0.07 to 1.24 ms less, the two clocks drifting apart by that. And a minute of a quiet tone after a break of 32 ms, read at the jack: no block of 10 ms under its level by a tenth, its level 1078 to 1080 throughout, the same as with no break.

**That is the state two others saw and couldn't make,** [25 to 30 ms faster for a whole run, never at will](#found-on-2026-12-21-the-delay-checked-corrected-and-split): a stream that happened to stumble as it began.

**What it would make of the loop, by the parts and not measured whole:** the host 4, the pad out 12, the pad in 24 by `80`: some 40 ms where it is 71, and by the capture as the pad starts 109 where it is 156. And what is played to a pad on USB, a game's sound, 29 to 31 ms sooner for anyone, with nothing sent that isn't sound.

**Not known:**

- **How little the pad can hold and stay whole.** With a millisecond or two left, a late packet from the host runs it dry, and it then fills again and is as slow as before, by what the longer breaks did; how that sounds, and how often a desktop is that late, isn't tried.
- **Who would make the break.** Here it was a program stopped by hand on the device itself. Under PipeWire the card is WirePlumber's and no client stalls it; the kernel's driver could, as a stream starts. Not the daemon's as things are.
- **Whether another pad or firmware holds the same,** and what Bluetooth does.

**For the note to the kernel's maintainers** this is the thing to say: where the delay is, how much, and that a host can take it away.

### Found on 2026-12-22: the break made under PipeWire by pausing the pad's node: the whole loop at 43 ms, "better again, slightly late", and a pop every ten seconds

That afternoon, 13:50 to 14:25, the maintainer asking to hear the best of what was found. The break has to be made with PipeWire holding the pad, for the PC's sound to reach it too. No program of the maintainer's was stopped: PipeWire's own `Pause` and `Start` were sent to the pad's playback node, one after the other, by `pw-cli`.

**By wire first, the splitter still in,** the pad's playback alone with a silence kept playing to it, the out leg after each pair of the two commands, from a full buffer each time:

| Pairs sent | The click from the graph to the jack |
|---|---|
| None | 50.4 to 51.5 ms |
| One | 41.4 to 46.2 ms |
| Two | 33.6 to 37.3 ms |
| Three | 26.9 to 30.5 ms |
| Four | 19.9 to 21.9 ms |

A pair took 12 to 15 ms to send and took 5 to 10 ms off. With 10 or 20 ms waited between the two commands, after two pairs, the pad ran dry and was at 50.9 again.

**Then the loop whole, the headset back in the pad's jack with its microphone in its earcups,** `80` in the ninth and eleventh places, the loop through `level-probe` at a quantum of 64, a click played into it while it ran:

| Pairs sent, the loop running | The click again after |
|---|---|
| None | 69.8, 69.9, 70.1 ms |
| One | 50.1 ms; another time 57.8 and 58.5 |
| Two | 38.7 ms; another time 42.6 and 43.7 |

**So the loop is 43 ms measured whole,** as [reckoned from its parts](#found-on-2026-12-22-the-pad-holds-33-ms-of-what-is-played-and-a-short-break-in-the-stream-empties-it-its-43-ms-become-12-at-will-with-no-factory-command). A pair takes more off with the loop running than with the playback alone, 12 to 20 ms, the capture and the playback being one driver's then.

**Three pairs sent at once the first time, by the wired table, ran the pad dry, and what followed was loud:** no click heard at all after them, and after a longer pause meant to fill the pad again, bursts on the capture growing to full scale within a second, the loop at 0.7. The headset was off the maintainer's head, as agreed for anything not yet checked; the loop was stopped at once. Whether that was the loop ringing or the card's buffer played over isn't known. After it: a pair at a time, at 0.4, the headset off, a click after each, and nothing sent while it was worn.

**Heard by the maintainer at 43 ms, the level 0.7, the headset's amplifier off: "better again, slightly late",** against "better, still late" at 70 and "natural, no delay" for the pad's own sidetone. **And their PC's sound had a crackle or pop about every ten seconds,** which it hadn't at 70 ms. PipeWire counted 14 errors on the pad's capture node and 9 on its playback's by the end, some three minutes; the two pairs would be a few of them.

**Whether it held isn't known:** the click played at the end, the headset off and its microphone said to be in its earcups, wasn't heard by the microphone at all, a peak of 160, twice. So nothing says whether the pad was still at 43 ms or had run dry and filled again, nor why the click was missing. The loop was stopped and the pad restarted.

**What stands:** the pad's buffer can be emptied under PipeWire with nothing of the maintainer's stopped, and the loop is then 43 ms. **What doesn't, yet:** it isn't clean as done here, a pop every ten seconds; a pause too many is loud; and two `pw-cli` commands are no way to time a break. Not a thing for a setup to do as it stands.

### Found on 2026-12-22: the pops are the WirePlumber rule's, not the pad's: with `api.alsa.disable-batch` PipeWire slips samples two or three times a second

That afternoon, 14:40 to 16:00, the maintainer's choice: the cause of [the pop every ten seconds](#found-on-2026-12-22-the-break-made-under-pipewire-by-pausing-the-pads-node-the-whole-loop-at-43-ms-better-again-slightly-late-and-a-pop-every-ten-seconds). The splitter in, usbmon as before.

**The jack was the wrong place to look, twice.** `factory/pops.py` played a tone through PipeWire and read it at the motherboard's line input. Recorded as a node of the graph, that card follows another's clock and what PipeWire does to keep it in step read as jumps of the tone; recorded by `arecord` on the card itself, seventy a minute with nothing changed, which can't all be so. And the first tone, 1 kHz, hides a packet lost or added, a packet being 48 samples and a cycle 48. What those runs do say: the packets to the pad didn't break off, none or one gap in two minutes, and a click's delay from the graph to the jack was not the same after a tone as before it, anything from 20 ms less to 19 more.

**So the tone was read from the USB packets themselves** (`factory/wirepops.py`): 960 Hz, 50 samples a cycle, each sample set against the one a cycle before, in what went out to the pad and, with `40` in the ninth place, in the copy the pad gives back of what it plays, taken after its own buffer. No card's clock is in it but the pad's.

| The tone sent by | The rule | Breaks in what went out | In what came back |
|---|---|---|---|
| `aplay` on the pad's device, no PipeWire, 30 s | | 0 | |
| PipeWire, a quantum of 64, 30 s, twice | `api.alsa.disable-batch` on | 58 and 89 | the same 58 and 89, at the same instants |
| The same, twice | off | 0 and 0 | 0 and 0 |

**The pad gives back what it is sent, break for break, and adds none.** **The breaks are in what PipeWire sends, and only with the rule:** told the pad doesn't report its position in batches, which a card on USB does, a packet at a time, PipeWire corrects itself by samples dropped or added, two or three times a second, and counts an error now and then. With the rule off for the pad, by a file of the maintainer's own WirePlumber configuration set over it, none and no error.

**So [the rule's 12 to 16 ms](#found-on-2026-12-22-a-wireplumber-rule-takes-12-to-16-ms-off-the-hosts-part-the-loop-at-70-ms-with-apialsadisable-batch) are not to be had so,** and what was written of it there is corrected by this: "a minute of a tone, no gap" was by a 1 kHz tone and by its level, which shows none of this. The maintainer heard their PC's sound "clean" with it at 70 ms that morning, and popping at 43; the slips were there both times by this, and why they were heard only the second isn't known.

**With the rule off, the pad's buffer stepped down is clean:**

| The rule off, a tone of 45 s | The copy behind what went out | Breaks |
|---|---|---|
| The playback alone, no pause | 47.4 to 48.3 ms | 0 |
| The playback alone, two pauses and three | 47.7 to 48.3 ms: not stepped down at all | 0 |
| The capture tied in, no pause | 48.2 to 48.7 ms | 0 |
| The capture tied in, one pause | 23.8 to 24.3 ms | one, a second and a half in, and none in the 43 seconds after |

No error counted in any. With the playback alone the host now keeps enough waiting that a pause of 12 to 15 ms never reaches the wire, so nothing is stepped down. With the capture tied in one pause took 24 ms off and it held for the tone. **So the pad holding less is not what popped.**

**What the loop would be so, not measured:** the rule off puts back the host's 12 ms or so, 83 where it was 71, and 24 less by the pad's buffer, some 59.

**Put back, by 16:20:** the rule taken out of the maintainer's NixOS configuration and that activated by them; then the file that had turned it off for the pad removed with its folders, and WirePlumber restarted. The pad's nodes have no such property.

### Heard on 2026-12-22: the loop without the rule and the pad's buffer stepped down once: 67 ms, "still late", and clean

That afternoon, 16:20 to 16:35. The rule out of the maintainer's configuration and the file set over it removed, the pad's nodes with no such property; the headset back in the pad's jack, its amplifier off; `80` in the ninth and eleventh places, the loop through `level-probe` at a quantum of 64.

| The loop, a click played into it | The click again after |
|---|---|
| As started | 87.8 and 87.9 ms |
| After one pause and start of the pad's playback node | 66.3, 67.8 and 67.7 ms |
| At the end, some four minutes on, the maintainer having listened between | 68.2 ms |

**One pause took 21 ms off and it held.** That is more than [the 59 reckoned](#found-on-2026-12-22-the-pops-are-the-wireplumber-rules-not-the-pads-with-apialsadisable-batch-pipewire-slips-samples-two-or-three-times-a-second), the pause having taken 21 and not 24. A second wasn't sent, some 12 ms being left in the pad and a pause taking 12 to 20.

**Heard by the maintainer at 0.7: "like the 70 ms one: still late",** and their PC's sound **"clean, no pops"** over half a minute and more. So the pops went with the rule. PipeWire counted three errors on the pad's capture node by the end and none on its playback's.

**What the day comes to, for a voice heard with the game's sound clean in both ears:**

| | The loop | Heard |
|---|---|---|
| The capture as the pad starts | 156 ms | "a clear echo" |
| `80` on the capture | 81 to 88 ms | "late but tolerable", at some 110 with the headset's amplifier on |
| That, and the pad's buffer stepped down once | 66 to 68 ms | "still late", clean |
| That with the rule, stepped down twice | 43 ms | "better again, slightly late", popping; not to be used |
| The pad's own sidetone, nothing played in that ear | 12.6 ms | "natural, no delay" |

Between 43 ms with the slips and 67 without, nothing clean is measured: the pad's buffer emptied further with the rule off, some 55 ms by the parts, isn't tried, a pause being no way to place a break.

## Steps

A sketch until the spike has run; each is one commit or a few, verified as said. Rewritten from what the spike finds.

### A pad on USB

1. **The core's intercom,** validated with the graph. By unit tests, the refusals among them, and by the test that no profile can panic a step.
2. **The profile's schema,** the preset's tables and the full form's, and the generated reference. By the store's tests and `just docs-gen`.
3. **A USB pad's jack, read from PipeWire.** The audio thread subscribes to the routes of each card it has bound and takes `[Out] Headphones` being available as headphones in, [as found](#found-on-2026-12-21-the-jack-of-a-pad-on-usb-and-no-mixer-unit). Nothing in the device crate. By the plain logic's tests, and on a pad: a private server's virtual sink has no jack.
4. **The audio thread's nodes and links,** with the guard. The links an intercom asks for are plain data with unit tests; a private PipeWire and WirePlumber, with virtual sinks in the pads' places, show them made, and made again after a restart.
5. **Levels, set and changed.** A node's volume at its making and at a profile's change, taken live. By the private server, read back from the node.
6. **The setup's state and `ctrlassist status`:** which pads hear the others, and why not. The reason for a kernel that reports no jack is the one [platform-support.md](../platform-support.md) has a row for, brought up to date in that commit.
7. **The window, the tray and the terminal interface:** the switch, the sliders, the state shown. By the window's tests and `just i18n-extract`; looked at on a screen.
8. **Sidetone,** if the spike passed it, through each of the steps above that it touches.
9. **The guide, the architecture and the Terms table;** the plan's content moved to its homes.

### A pad on Bluetooth

After [the microphone over Bluetooth](pad-audio.md#state) is merged. Worked out and not tried:

- **Hearing the others:** a pad there is fed by one sink at a time, there being no mixer. A hidden node for each such pad, with the virtual pad's monitor and the node of the others' voices both linked in, and the daemon recording that node in the virtual pad's place, would have PipeWire do the mix.
- **Being heard:** the daemon plays the pad's decoded microphone into PipeWire, with the buffers that adds over Bluetooth's and the codec's own.
- **Sidetone** through PipeWire and back would be far too late; it would be mixed into the pad's frame by its writer, which is a mixer in the daemon after all.

## Set aside

Each becomes a file under `docs/ideas/` when the plan retires, unless built by then.

- **A balance between the game and the voices,** one slider as a console has. Would bring it back: players who ask for it, and a node on the game's path being wanted for something else.
- **A level for each talker,** in a setup of three or more. A node for each pair, or a filter chain in a child process.
- **Push to talk,** and the other modes an audio node has.
- **Ducking the game under a voice, and a noise gate.** Each needs a release time that is neither the user's nor the game's.
- **Ends that aren't a pad's,** a player's own headset among them; [a pad's audio set it aside](pad-audio.md#set-aside) too.
- **Voices on a pad's speaker,** or a headset's microphone only, as keys of the full form.
- **A quantum the profile asks for,** if the spike leaves it alone by default.
- **An intercom in a preset of one pad to several virtual pads.**
- **A pad in several intercoms,** a helper hearing two players who don't hear each other.
- **A quick switch for a running setup's intercom,** in the tray or on a pad's button.

## Deviations

- **Writes to the codec's registers are allowed,** the maintainer's choice of 2026-12-22, some hours after reads were: a set of writes shown once and then made, the headset off the head, a restart after each to see it clears, stopping at the first thing a restart doesn't clear or at anything loud; and, the read's form not found, the write's form guessed too. The plan's author advised against writes that can't be read back. Commands that keep what they write stay out. One write was made under it ([found](#found-on-2026-12-22-the-codecs-register-read-answers-a-placeholder-and-one-write-changed-nothing-that-could-be-seen)).
- **A read of the codec's registers is allowed,** where the plan had no access to them of either kind. That line was the plan's author's, approved with the plan and not asked for by the maintainer, who chose on 2026-12-22 to allow reads, each command's bytes shown to them before it is sent, and no write without a decision of its own. Why: the table of routes has no place that mixes ([heard](#heard-on-2026-12-21-the-seventeenth-place-swaps-what-80-carries-and-doesnt-mix-no-route-found-has-a-voice-and-what-is-played-in-one-ear)), a restart by command has put the pad's audio back some 1500 times, and a read changes nothing by design. Commands that keep what they write stay out.
- **The spike's programs are on the plan's branch,** `docs/intercom-plan`, under `spikes/intercom/`, and not on a branch of their own as the plan first had it and as a pad's audio kept its. The maintainer's choice of 2026-12-21: one line of history for a feature, its spikes in it, cleaned up by commits that follow. The branch `spike/intercom`, one commit old, was brought over and deleted. The programs are removed by a commit of their own before the branch merges, so git history keeps them and main never has them.
