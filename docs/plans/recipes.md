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
4. `docs/ideas/cookbook.md` and `split-preset.md` go, with their index entries; what couldn't be said becomes ideas; this plan is retired.

## State

Steps 1 to 3 are built, and of step 4 the ideas: the six recipes are files under `docs/book/src/guide/recipes`, each checked without pads by the protocol crate and run against a daemon and fake pads by the SDK's tests (`recipes.rs` in each), and shown on the guide's Recipes page. All passed here with the whole gate, 2026-11-29; nothing is pushed, so CI has not run them. What is left is the maintainer's read of the page and of the list below, and then retiring this plan.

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
- **The plan isn't retired by the work's last commit,** its review list having nowhere else to be read with nothing pushed.
