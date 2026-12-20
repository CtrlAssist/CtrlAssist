# A preset for one pad as one virtual pad: `disguise`

## Goal

A person with one pad and nobody helping can't use most of what CtrlAssist does for a pad: another identity toward games, the pad hidden behind it, rumble switched off, a DualSense's speaker, microphone and audio haptics carried where the pad's own connection doesn't carry them. Each of those is a setting of the two-pad presets, and reaching one today takes a second pad or a profile in the full form.

`disguise` is a preset of one pad and one virtual pad with those settings, offered in the window, the tray and the terminal like any other. It opens a third category of mode beside mux and demux, **relay**: one in, one out.

## State

Plan written; nothing built. Waiting on the maintainer's review, and on the decision marked open below.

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
- **No stick deadzone, no second relay mode.** Neither was asked for; the full form has the deadzone.

### Open: how `rumble`, `speaker` and `microphone` are written for one pad

The two-pad presets write them as a choice among pads: `rumble = "assist"`, `speaker = "both"`. With one pad the choice is on or off. Two ways:

1. **As on and off (recommended):** `rumble = false`, `speaker = true`, `microphone = true`; left out, rumble is on and the audio off, as in the two-pad presets. The profile reads as what it means, and the form shows a switch, the kind `managed` already is. The cost: one key then has two fields, a choice for two pads and a switch for one, so a client finds a field by its key and the preset together. That is needed anyway for `pad`, whose help is a demux's.
2. **As the two-pad words:** `rumble = "none"`, `speaker = "both"`. One field per key stays true, with its choices and labels cut down per preset. The cost: `"both"` of one pad, and a choice's label and default that depend on the preset, which a field has no way to say today either.

## Steps

Each is a commit, with the gates run before it.

1. **The preset in the protocol.** `Preset::Disguise`, its expansion, and the refusals' wording. Verified by the protocol's tests: the expansion equals the full-form profile written by hand, each refused key says where it belongs, and a profile that lacks only `pad` is kept with `pad` unset. A core scenario shows a one-input mux passes buttons, sticks, triggers, touchpad and motion unchanged, the Mode button among them, and that feedback reaches the pad or doesn't by the setting.
2. **The form.** The mode's choice with its description; `pad`, and the three settings, worded for one pad; `Field` lookups by key and preset wherever the decision above needs them. Verified by the form's tests: a round trip through `to_toml` and `from_toml` for each setting, and that a two-pad profile's form is what it was.
3. **The clients.** The window's Profiles pane, the tray's profile menu, the terminal's form, and what each says of a running setup with one source named `pad`. `just i18n-extract`, both templates committed. Verified by each client's tests against a daemon, and by a look at the window through its MCP server.
4. **The whole.** A test that starts `disguise` on a fake pad: the virtual pad is there with the identity asked, the fake is hidden, a game's rumble reaches it or doesn't, and a fake DualSense's audio is joined. A VM check where the others have one for a preset.
5. **The docs.** The README's modes, with relay as a third heading and the stanza for Disguise; the book's configuration page and a recipe; the architecture's Profiles and Terms; the generated pages (`just docs-gen`); the screenshots if the mode's choice shows in one. `just docs-links`.
6. **Retire the plan** when the pull request is ready: decisions to the architecture, what wasn't tried to concerns.

## Not in this plan

- **An identity for each output of a demux preset.** The full form has it; the preset form has one Identity and a number of outputs, and would need a field that grows with that number in three clients. Proposed as an idea, filed with this work.
- **`unicast` with one output and its Mode button.** To be run once, and filed as a concern or fixed as a small fix of its own, whichever it turns out to be.
- **Rumble and audio settings for the demux presets.**

## Hardware checks owed

None of this can be shown on fakes alone:

- A DualSense over Bluetooth disguised as a DualSense: a game's haptics, trigger effects and speaker reach it.
- A pad disguised as another family (a DualSense as Xbox, an Xbox pad as DualSense) played in a game.
- Rumble off, felt to be off.

## Deviations

None yet.
