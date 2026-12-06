# Recipes: arrangements beyond a helper and a player, each one tested

## Goal

0.4.0's README had a Cookbook: one controller in each hand, a gamepad beside an adaptive controller, two players who take turns helping each other, one helper for two players. The last two chained running commands, one's virtual pad read by the next. The rewrite's profiles describe a whole graph in one file, and none of the recipes was ever tried on it. This gives the guide a Recipes page of profiles that are each run by a test, from presses on fake pads to what a game reads, so that a recipe in the guide is one that works.

## What was found (2026-11-29)

- **The split presets need nothing.** `unicast` and `multicast` are presets already, offered by the daemon's form, the tray's menu and the window, and described in the guide. `docs/ideas/split-preset.md`, which says no client offers one, is out of date.
- **The full form already says the chained recipes.** The guide's own example of the full form is one helper for two players, a demux's outputs as two muxes' inputs. Nothing has run it against pads.
- **The harness is there.** `crates/ctrlassist/tests/it/setups.rs` starts a daemon, makes fake pads, starts a profile and reads its virtual pad as a game would.

## Decisions

- **A recipe is a file the guide shows and a test runs,** the same file: `docs/book/src/guide/recipes/<name>.toml`, included into the page by mdBook and into the test by `include_str!`. The test puts its fake pads' names where the file has made-up addresses, and changes nothing else, so what is tested is what is read.
- **Every recipe is checked without pads as well,** by the protocol crate, so one that stops being a profile fails where no pad can be made.
- **Played means run by a test, and the page says so.** The maintainer answered that the harness is what tries a recipe (2026-11-29). The page says each was run with made-up controllers, and which were also played by a person, none yet.
- **A recipe the full form can't say is left out and written up as an idea,** with what the form lacks. A setup doesn't take another's virtual pad as its input: the daemon marks its own virtual pads and passes over them, and that stays.
- **Dividing one pad's controls among several virtual pads isn't built** (legacy issue #53). It is a new kind of rule in the routing model; it gets an idea doc that says what it would take.
- **The recipes:** one pad in each hand; a gamepad beside an adaptive controller, only the gamepad rumbling; two players who swap who helps, on two virtual pads; one helper for two players in turn; one pad as both players of a game, at once and in turn.

## Steps

1. This plan. The recipe files, and the protocol crate's test that each is a profile and expands to the graph its recipe says.
2. `crates/ctrlassist/tests/it/recipes.rs`: each recipe run against a daemon and fake pads. What each must show is in its recipe: whose press reaches which virtual pad, who is handed control and by what, who feels a game's rumble. Verified by the tests themselves, here and in CI.
3. The guide's Recipes page under Using CtrlAssist, each recipe with its drawing, its file and how to hand over where it has turns; the full form's example in Configuration Files becomes one of the recipe files; the README points at the page. Verified by `just docs-build` and `just docs-links`.
4. `docs/ideas/cookbook.md` and `split-preset.md` go, with their index entries; what couldn't be said becomes ideas.

5. The shared switch in the core: a graph's named switches, the nodes that follow one, the button read from the pads, and a member resting while its selected pad is gone. Verified by the core's scenarios.
6. The shared switch in a profile: the `[switch.<name>]` table, a node's `switch` naming one, and what a profile is refused for. Verified by the protocol crate's tests.
7. The shared switch through the daemon: a client's `select` on one member moves all, each member's selection is reported, and a running setup's selections are carried over an update. Verified by the daemon's and the SDK's tests.
8. The swap recipe on a shared switch, with its tests: the Mode button watched on every game, and a pad that disconnects and returns. The page, the full form's reference, the architecture and the ideas brought up to it.
9. The recipes played by the maintainer with real pads; the page says which were. This plan is retired.

## The shared switch (2026-12-06)

A review of the pull request found that the swap recipe's toggles leak: a mux takes its switch button out of the switch's own input only, so a player's Mode press reaches the game they still hold, where Steam opens its overlay. The maintainer chose to build the switch several nodes share in this pull request, and it becomes a `feat`.

### Decisions

- **A switch has a name of its own, and nodes follow it** (the maintainer's choice, over a node that mirrors another and over a new kind of node that swaps):

  ```toml
  [switch.swap]
  button = "mode"

  [node.first]
  mux = "toggle"
  inputs = ["one", "two"]
  switch = "swap"

  [node.second]
  mux = "toggle"
  inputs = ["two", "one"]
  switch = "swap"
  ```

- **A member rests while its selected pad is gone** (the maintainer's choice, over lending the game to the next pad and over moving every member). The shared selection never moves by itself, so the members can't come apart, and a pad that returns is where it was. A node with a switch of its own keeps today's rule: its selection never rests on a pad that is gone.
- **The taking and giving back of the first recipe is dropped,** and the page shows the one-press swap alone. Helping each other is a second arrangement, filed as an idea.
- **A node's `switch` names a shared switch when the profile has a `[switch.<name>]` of that name,** and a button otherwise. A shared switch can't have a button's name, which a profile is refused for.
- **The members of one switch have the same number of choices,** or the profile is refused: one selection has to mean something to each.
- **The button is read from the pads, before any node steps.** A shared switch's button is a button of every pad that is a member's input directly. It raises the switch once per press, whichever of them press it, and each member takes it out of those inputs. A member's input that is another node's output has no button of the switch's: the nodes step in dependency order, so a press read there would reach the members that stepped before it one step late.
- **A client's `select` on any member selects for the switch,** and each member goes on reporting its own selection, so the tray, the window and `setups` need no change.
- **The second arrangement isn't built:** a player's Mode button moving them from primary of their own game to assist of the other's. Two unicasts into two priority muxes may already say it; it is hard to follow without something that shows who is where, a lightbar's color perhaps. It gets an idea doc, with what shows who has which game today.

### For the review

Questions the design leaves open, for the reviewers and the maintainer.

- Whether reading the button from the pads alone is the right limit, or whether a switch should name its pads (`pads = ["one", "two"]`).
- What a switch with `button = false` is for, and whether to allow it: only a client moves it.
- Whether a unicast demux may follow a shared switch in this pull request, or muxes only until something asks.
- How an update to a running setup carries a shared selection when the members' carried selections disagree.
- Whether the full form's example in Configuration Files, which uses every key, takes the new table.

## State

Steps 1 to 4 are built but for retiring this plan, and pushed as pull request 76, where CI ran them. Steps 5 to 9 are not begun: this revision is the baseline for their review.

## For review

Decisions made alone overnight, for the maintainer to read.

- **A pad in each hand and the adaptive pad are the Priority preset as it comes.** They were first written in the full form with buttons ruled `largest`; the core already has a button down if either pad holds it, in every mode but toggle, so the rule added nothing. The adaptive recipe adds `rumble = "primary"` and the Xbox identity.
- **The adaptive controller is named by model,** `model:045e:0b0a`, its USB one. The page gives its Bluetooth ones as well, all three from SDL's list of controllers and none checked on a real one (the maintainer chose to look them up, 2026-11-30).
- **The swap is two toggles, each switched by the other player's Mode button,** as 0.4.0's two chained commands were. So a swap takes a press from each player, and between the presses one player has both games. The page says so. One press for both is an idea, `docs/ideas/shared-switch.md`.
- **Two recipes were added to the old four:** one pad as both players, at once (`multicast`) and in turn (`unicast`), since the presets exist and had no example of what they are for.
- **The page says the recipes were tested and not played,** and asks for a report where one behaves otherwise.
- **What must not reach a virtual pad is checked by a fence, on no clock.** Once what a press must do has been read, every pad presses a button no recipe uses; it reaches each game after anything the earlier press sent it, so a game that has it and no press of the control never got one. A game that rests, a unicast's other output, is checked when it is next handed the pad. A review found the 50 ms look this replaces, and the maintainer chose the fence (2026-11-30). The adaptive recipe's rumble is fenced the same way, by buzzing the adaptive pad itself after. Taking the `rumble` line out of that recipe does fail its test.
- **The tests' fake pads stand where the recipe's made-up pads are named,** by replacing the name in the file's text; the test fails if a recipe no longer names the pad it expects.
- **`hydrated` and `in_phase` in the setups' tests are shared with the recipes' tests,** made visible to the crate's other test modules.

## Deviations

- **The full form's example in Configuration Files stays as it is,** where step 3 had it become a recipe file: it is also the architecture's fixture and uses every key of the form, which a recipe to copy shouldn't. The page for it now points at the recipes.
- **`docs/ideas/split-preset.md` is deleted as out of date,** with `cookbook.md`; dividing one pad's controls is `docs/ideas/divide-controls.md`.
- **The plan wasn't retired by step 4,** its review list having nowhere else to be read with nothing pushed. It is retired by step 9.
- **The swap's two toggles, each switched by the other player's Mode button, are replaced** by the shared switch above: the review found the leak, and that a disconnected pad leaves the pair apart once both follow any pad's button.
