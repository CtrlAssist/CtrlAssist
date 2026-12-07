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

5. A named switch in the core: a graph's switches, the nodes that follow one, its button read from the pads and taken out wherever those pads are read, and a follower resting while its selected pad is gone. Every `GraphSpec` written out in the workspace takes the new field, and the architecture's switch paragraphs change with the behavior. Verified by the core's scenarios, its properties and its allocation test.
6. A named switch in a profile: the `[switch.<name>]` table, a node's `switch` naming one, and what a profile is refused for. The full form's reference says it. Verified by the protocol crate's tests.
7. A named switch through the input thread and the daemon: a client's `select` on one follower moves all, each follower's selection is reported, and a running setup's selection is carried over an update. Verified by the device crate's, the daemon's and the SDK's tests.
8. The swap recipe on a named switch, its file and both crates' tests in one commit: the Mode button watched on every game, and a pad that disconnects and returns. The page and the ideas brought up to it.
9. The recipes played by the maintainer with real pads; the page says which were. This plan is retired.

## The named switch (2026-12-06)

A review of the pull request found that the swap recipe's toggles leak: a mux takes its switch button out of the switch's own input only, so a player's Mode press reaches the game they still hold, where Steam opens its overlay. The maintainer chose to build the switch several nodes follow in this pull request, and it becomes a `feat`.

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

- **A follower rests while its selected pad is gone** (the maintainer's choice, over lending its virtual pad to the next pad and over moving every follower). The switch's selection never moves by itself, so the followers can't come apart, and a pad that returns is where it was. A node with a switch of its own keeps today's rule: its selection never rests on a pad that is gone. A game's rumble still goes to the selected pad, which feels it once it is back.
- **The taking and giving back of the first recipe is dropped,** and the page shows the one-press swap alone. Helping each other is a second arrangement, filed as an idea.
- **A node's `switch` names a switch when the profile has a `[switch.<name>]` of that name,** and a button otherwise. A switch can't have a button's name, and one no node follows is refused. A name that is neither is answered with both lists, the buttons and the profile's switches.
- **The words are "a named switch" and "the nodes that follow it",** in code, docs and messages: no "shared switch" and no "member", which would be second and third nouns beside the Terms table's switch.
- **The second arrangement isn't built:** a player's Mode button moving them from primary of their own virtual pad to assist of the other's. Two unicasts into two priority muxes may already say it; it is hard to follow without something that shows who is where, a lightbar's color perhaps. It gets an idea doc, with what shows who has which game today.

### After the review (2026-12-06)

Three reviews read the baseline: of the design, of what building it would get wrong, and of what it has to touch. What they changed, with the maintainer's answers.

- **The button is taken out wherever the pad is read** (the maintainer's choice, over each follower taking it out of its own inputs). A pad a named switch reads shows that button to no node and no virtual pad of the graph, follower or not, so no wiring can leak it and no profile is refused for its wiring. The pad's kept state is untouched: the graph leaves the button out as it reads the pad.
- **The pads a switch reads are the ones that are a follower's input directly,** and only while they are present. A follower with no pad among its inputs gives the switch nothing to read; a switch that would read no pad at all is refused.
- **The selection and the button's edge are the switch's, kept by the graph,** not each follower's: followers that each counted the press would move once apiece. It moves by one, around, and skips nothing, where a node's own switch skips a pad that is gone.
- **Presses that overlap are one** (the maintainer's choice, over each pad's press counting). The switch is raised when the button goes from up on every pad to down on any, as a mux's switch on any input is today: two players who reach for it together swap once, and one who holds it keeps the other's press from counting.
- **Only a plain toggle follows a named switch** (the maintainer's choice): a mux whose every group is switched. One with a rule that leaves a group to the other pads would rest in part, and nobody has asked for it. A unicast isn't taken either, yet. Each is refused with a message, and admitting it later changes no profile's meaning.
- **A named switch always has a button,** Mode where the table names none. No `button = false`, no list of pads, and no `{ button, input }` on a follower (the maintainer's choice to leave all three out).
- **A node that follows a named switch has no switch of its own,** and no `gyro` button that is the switch's. The core says which with one value, a node's own switch, a named one, or none, so that both can't be said.
- **Followers have the same number of choices,** which building a graph checks, with everything else a step relies on: the switch exists, its button is a button, it has a follower, each follower selects. A selection out of range is ignored.
- **An update carries a switch's selection by the switch's name.** Each follower in both graphs says where its choice went; where they agree, that is selected, once for the switch, and where they don't, the first choice, the profile as written. A node that joins doesn't count, and one that leaves keeps the choice as its own.
- **The recipe is `co-op-swap`, after 0.4.0's Couch Co-Op Swap, and its switch is `swap`** (the maintainer's choice). `select` goes on naming a node: selecting on either toggle swaps both virtual pads. Naming the switch there can be added later.
- **The full form's example in Configuration Files doesn't take the table.** Its muxes never select, so none could follow a switch. The reference gets a line for the table that points at the recipe.
- **The schema number stays 1.** Nothing a profile already says is read differently, and an older build refuses the new table as a key it doesn't know.
- **What the page must say of the swap:** one press from either player; the Mode button reaches neither virtual pad, so neither player opens Steam's overlay with it; and with a pad gone, a press leaves the virtual pad that player is given at rest until it is back.
- **Left as they are:** a button still held when its pad returns raises the switch again, as it does a node's own today; and the tray shows the two toggles as two lists that move together.

## State

Steps 1 to 4 are built but for retiring this plan, and pushed as pull request 76, where CI ran them. Steps 5 to 8 are built: the core has named switches, with scenarios, a property and an allocation test of them; a profile says one with a `[switch.<name>]` table; the input thread carries one's selection over an update as one choice; and the swap recipe, now `co-op-swap`, is two toggles that follow one, run against a daemon and fake pads through a swap from each player, one from a client, and a pad that goes and returns. Step 9 is left: the maintainer plays the recipes with real pads, the page says which were, and this plan is retired.

## For review

Decisions made alone overnight, for the maintainer to read.

- **A pad in each hand and the adaptive pad are the Priority preset as it comes.** They were first written in the full form with buttons ruled `largest`; the core already has a button down if either pad holds it, in every mode but toggle, so the rule added nothing. The adaptive recipe adds `rumble = "primary"` and the Xbox identity.
- **The adaptive controller is named by model,** `model:045e:0b0a`, its USB one. The page gives its Bluetooth ones as well, all three from SDL's list of controllers and none checked on a real one (the maintainer chose to look them up, 2026-11-30).
- **The swap is two toggles, each switched by the other player's Mode button,** as 0.4.0's two chained commands were. So a swap takes a press from each player, and between the presses one player has both games. The page says so. One press for both was filed as an idea, and has since been built: the named switch above.
- **Two recipes were added to the old four:** one pad as both players, at once (`multicast`) and in turn (`unicast`), since the presets exist and had no example of what they are for.
- **The page says the recipes were tested and not played,** and asks for a report where one behaves otherwise.
- **What must not reach a virtual pad is checked by a fence, on no clock.** Once what a press must do has been read, every pad presses a button no recipe uses; it reaches each game after anything the earlier press sent it, so a game that has it and no press of the control never got one. A game that rests, a unicast's other output, is checked when it is next handed the pad. A review found the 50 ms look this replaces, and the maintainer chose the fence (2026-11-30). The adaptive recipe's rumble is fenced the same way, by buzzing the adaptive pad itself after. Taking the `rumble` line out of that recipe does fail its test.
- **The tests' fake pads stand where the recipe's made-up pads are named,** by replacing the name in the file's text; the test fails if a recipe no longer names the pad it expects.
- **`hydrated` and `in_phase` in the setups' tests are shared with the recipes' tests,** made visible to the crate's other test modules.

## Deviations

- **The full form's example in Configuration Files stays as it is,** where step 3 had it become a recipe file: it is also the architecture's fixture and uses every key of the form, which a recipe to copy shouldn't. The page for it now points at the recipes.
- **`docs/ideas/split-preset.md` is deleted as out of date,** with `cookbook.md`; dividing one pad's controls is `docs/ideas/divide-controls.md`.
- **The plan wasn't retired by step 4,** its review list having nowhere else to be read with nothing pushed. It is retired by step 9.
- **The swap's two toggles, each switched by the other player's Mode button, are replaced** by the named switch above: the review found the leak, and that a disconnected pad leaves the pair apart once both follow any pad's button.
- **The page said each player had "a game of their own",** which two players on a couch seldom have: they are in one game, each on a virtual pad. The page and the plan's later sections say virtual pad.
- **The core says a named switch as a table of the graph, listing the nodes that follow it,** where the review's decision had one value on each node for a switch of its own, a named one, or none. A graph in which a follower also has a switch of its own is refused when it is built, so both still can't run, and a mux's settings stay as every graph written out in the workspace has them.
- **A node's own button that a named switch takes from its pad is refused,** which the decisions didn't say: the button is taken from the pad wherever it is read, so a unicast or a toggle that waited for it there would never be handed over.
