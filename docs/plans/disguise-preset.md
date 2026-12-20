# A preset for one pad as one virtual pad: `disguise`

## Goal

A person with one pad and nobody helping can't use most of what CtrlAssist does for a pad: another identity toward games, the pad hidden behind it, rumble switched off, a DualSense's speaker, microphone and audio haptics carried where the pad's own connection doesn't carry them. Each of those is a setting of the two-pad presets, and reaching one today takes a second pad or a profile in the full form.

`disguise` is a preset of one pad and one virtual pad with those settings, offered in the window, the tray and the terminal like any other. It opens a third category of mode beside mux and demux, **relay**: one in, one out.

## State

Being built. Done: every step but the last, and what a review of the pull request found, which is under Deviations where it departs from the plan. A pull request is open and ready. Next: retiring this plan. The tests that make pads are left to CI, by the maintainer's choice: the pull request's full run passed before the review's fixes, which touch two such tests and so are no verdict until the next.

## What is there today

- **The presets** are `priority`, `average` and `toggle` (two pads, one mux, one virtual pad) and `unicast` and `multicast` (one pad, one demux, 1 to 8 virtual pads).
- **Every preset has** `identity`, `hide` and `managed`. Only the two-pad presets have `rumble`, `speaker` and `microphone`; a demux preset refuses them.
- **`unicast` with `outputs = 1` is accepted,** and is the nearest thing today. It has no way to turn rumble off, no audio, and by the code keeps its switch, so the Mode button would cycle among one output and never reach the game. That last was read and not run.
- **The full form already does all of it.** A mux may have one input, its `feedback` may be `"none"`, an audio table may join one pad, and a sink may read a source directly. So this is a preset and a form, with no change to the routing model.
- **A form's field is found by its key alone,** in the window and the terminal (`field.key == key`), and the one field `pad` is worded for a demux ("The pad that is shared out.").

## Decisions

- **The name is `disguise`,** the bare word as the other presets are, and the category is **relay**. Not "remap": turning one control into another is a remapper's work and stays out, and the heading would promise it.
- **It is a preset of its own, not `unicast` with one output.** Widening the demux presets to carry audio means deciding whose sound a pad plays when several virtual pads have some, there being no mixer; with one of each there is nothing to decide. And a demux's switch has no meaning here.
- **It expands to a source `pad`, a mux `mux` of that one input, and a sink `virtual`.** The mux is there so that rumble has a node to be switched off on, as it is in the two-pad presets; it is `priority`, which with one input selects nothing, takes no button from the pad and passes its motion and touchpad whole. The sink is named as the two-pad presets name theirs, so a client that knows `virtual` knows this one.
- **Its keys:** `pad`, `identity`, `hide`, `managed`, `rumble`, `speaker`, `microphone`. `outputs`, `primary`, `assist` and `assist-gyro` are refused, each with which presets it belongs to.
- **No deadzone setting in the form, and no second relay mode.** Neither was asked for; the full form has the deadzone.

- **Its source has no deadzone, and neither has a demux preset's.** A source's deadzone, 0.1 unless a profile says otherwise, zeroes a stick's axes while they rest inside it, so that a worn stick's rest noise isn't activity to a mux. With one pad and nobody to outrank it only keeps small movements from the game, which the pad read directly would show. So `disguise`, `unicast` and `multicast` expand with `deadzone = 0`. A kept demux profile then passes what it swallowed before.
- **`rumble`, `speaker` and `microphone` are one type each, for every preset,** in words that fit any number of pads: `all`, `none`, and for two pads `primary`, `assist` and, for the audio, `active`. `both` becomes `all`, which is what the full form already calls it on an audio node, as it calls no feedback `none`. A disguise takes `all` and `none` and is refused the rest. Not `true` and `false` for one pad: one key would then have two types and two fields of a form.
- **A choice says which presets offer it,** as a field does, so the one field serves two pads and one. It is a plain, required part of what the daemon serves.
- **The labels are On and Off everywhere:** "On", "Primary only", "Assist only", "Off", and for the audio "Active pad"; a disguise shows the first and last. No label depends on the preset.
- **`pad`'s help is worded once,** for a demux and a disguise.
- **No compatibility with profiles kept before this.** The schema stays at 1, which the daemon already declares (`SCHEMA`) and a file carries only once it isn't the current one; it is there to bump when a later release has profiles to keep faith with. A kept profile that says `both` is refused like any other word that isn't one of the key's, listed with what is wrong and left as it is. No alias, no rewrite, no hint of its own.

## Steps

Each is a commit, with the gates run before it.

1. **The words and the deadzone.** `both` renamed `all` for the three keys, in the protocol, every client, the tests, the recipes and the book; the demux presets' sources at deadzone 0. Verified by the tests that already cover each, and one that a demux preset passes a stick inside the old deadzone.
2. **The preset in the protocol.** `Preset::Disguise`, its expansion with deadzone 0, and the refusals' wording. Verified by the protocol's tests: the expansion equals the full-form profile written by hand, each refused key says where it belongs, and a profile that lacks only `pad` is kept with `pad` unset. A core scenario shows a one-input mux passes buttons, sticks, triggers, touchpad and motion unchanged, the Mode button among them, and that feedback reaches the pad or doesn't by the setting.
3. **The form.** The mode's choice with its description; a choice's presets; the labels; `pad`'s help. Verified by the form's tests: a round trip through `to_toml` and `from_toml` for each setting, and that a two-pad profile's form is what it was.
4. **The clients.** The window's Profiles pane, the tray's profile menu, the terminal's form, and what each says of a running setup with one source named `pad`. `just i18n-extract`, both templates committed. Verified by each client's tests against a daemon, and by a look at the window through its MCP server.
5. **The whole.** A test that starts `disguise` on a fake pad: the virtual pad is there with the identity asked, the fake is hidden, a game's rumble reaches it or doesn't, and a fake DualSense's audio is joined. A VM check where the others have one for a preset.
6. **The docs.** The README's modes, where the maintainer's draft has the heading, renamed relay, and the stanza for Disguise; the book's configuration page and a recipe; the architecture's Profiles and Terms; the generated pages (`just docs-gen`); the screenshots if the mode's choice shows in one. `just docs-links`.
7. **Retire the plan** when the pull request is ready: decisions to the architecture, what wasn't tried to concerns.

## Not in this plan

- **An identity for each output of a demux preset.** The full form has it; the preset form has one Identity and a number of outputs, and would need a field that grows with that number in three clients. Filed as an idea with this work.
- **`unicast` with one output and its Mode button.** To be run once, and filed as a concern or fixed as a small fix of its own, whichever it turns out to be.
- **Rumble and audio settings for the demux presets.** The words now fit them; nothing else is done.

## Hardware checks owed

None of this can be shown on fakes alone:

- A DualSense over Bluetooth disguised as a DualSense: a game's haptics, trigger effects and speaker reach it. Driven by the maintainer on 2026-12-20, on the dev stack with the hiding service: buttons and sticks, rumble or haptics, and the speaker all worked. Trigger effects weren't named.
- A pad disguised as another family (a DualSense as Xbox, an Xbox pad as DualSense) played in a game.
- Rumble off, felt to be off.

## Deviations

- **The form and the clients are one commit.** The labels are the form's and every client's tests say them, so neither passes its gates without the other.
- **A form leaves out a choice its preset doesn't offer.** A profile changed from two pads to a disguise would still say `rumble = "assist"`, which the daemon would refuse; `to_toml` writes nothing for it, so the field stands at its default. The window, which holds a form's values until the kept profile says the same, puts such a choice back at its default as the mode changes, and takes the kept profile to say the same where a form would write the two alike: a review found it holding the change for good, the kept profile never saying a choice that isn't written. Not foreseen in the plan.
- **A disguise has a tile of its own in the window,** Breeze's `view-private`, a hat and glasses, or failing that `actor`, which Breeze draws as a plain figure and not as the masks its name suggests. A profile of one pad and one virtual pad had no shape, and would have shown the glyph of one written by hand.
- **The test of the whole is two tests, and narrower than planned.** One runs a disguise from a pad kept unchosen to a press and a stick moved a twelfth of its travel read on a virtual pad of another identity; the other has the virtual pad's buzz felt by the pad behind it. Not written: the pad hidden, which is any setup's and has its tests; the audio joined, which is the full form's audio table, shown equal by the protocol's tests, and needs a sound server; and rumble off felt as off, which a fake can only show by nothing arriving, and the core's scenario shows by where feedback goes. No VM check was added: none is per preset. Neither test is run here: they make pads, and are left to CI.
- **A unicast of one output does keep the Mode button from the game:** run in the routing core, and filed as [a concern](../concerns/unicast-of-one-output.md), not fixed here.
- **The recipe is one pad as another kind of pad, with rumble off,** and not a DualSense's sound over Bluetooth, which the page says in a sentence: a recipe is run by the tests, and those have no sound server.
- **The served labels are not gettext messages,** so there was nothing to extract: they are the daemon's text, as [i18n.md](../i18n.md) says.
- **The clients' tests of a disguise are on made-up state, not against a daemon.** The window's pane, the tray's menu and the terminal's pick are each given a disguise's profile and the fields `form::fields()` describes, which the SDK's test against a daemon shows are the ones a daemon serves. No client's test against a daemon was added for it.
- **A stick inside the old deadzone is stepped through each preset of one pad by the protocol's tests,** with a trigger beside it, and through a preset of two, where both rest. That came with the review: the step's own commit showed only that a demux preset's source expands with no deadzone.
- **The review found more than the plan had,** each fixed in the pull request. The terminal's note for Rumble's On said every pad, where a toggle's is the one that has control. The tray's row for a profile written by hand to stand at a choice its preset doesn't offer said the profile's word and not the choice's label. The tile of a disguise whose profile is deleted as it runs was the one of a profile written by hand. And a kept profile the daemon finds wrong only for what a form leaves out was said by the window to lack its pads, as one with a key of another preset was before this plan: the window now takes the daemon's word for a profile it holds no change to.
