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

Step 1 under way.

## For review

Decisions made alone overnight, for the maintainer to read.

## Deviations
