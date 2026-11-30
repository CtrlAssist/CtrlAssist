# Recipes

Arrangements beyond one player and one helper. Each is a profile, shown here whole. The first three are what the [modes](./profiles.md#mode) do as they come, so they can be made on the GUI's **Profiles** page as well; the last two need a profile written by hand.

To use one, save it as a file, put your own controllers where it names made-up ones (`ctrlassist pads` prints what each of yours is called, and [Configuration Files](./configuration.md#naming-a-controller) has the ways to write that), and give it to CtrlAssist:

```sh
ctrlassist profile put two-hands.toml   # kept, named `two-hands` after the file
ctrlassist start two-hands
```

Every recipe on this page is run by CtrlAssist's own tests, with made-up controllers: each press named below is made and read back from the virtual controller a game would read. None has yet been played in a game by a person; if one behaves otherwise for you, please [say so](https://github.com/CtrlAssist/CtrlAssist/issues).

## One controller in each hand

Two controllers held as one, like a split pair: the left hand's stick and bumper from one, the right hand's stick and buttons from the other. Useful when one hand can't reach across a controller, or with two small controllers.

```mermaid
flowchart LR
    L[Left hand's controller] --> M[Priority]
    R[Right hand's controller] --> M
    M --> V[Virtual controller]
```

```toml
{{#include recipes/two-hands.toml}}
```

This is the Priority mode with nothing added. A button is pressed while either controller presses it, each stick is whichever controller's moves it, and a trigger is whichever is pulled further, so neither hand takes anything from the other.

## A gamepad beside an adaptive controller

A standard gamepad and an Xbox Adaptive Controller as one: whatever is in reach on either works, for one person using both or for two people sharing a game.

```mermaid
flowchart LR
    G[Gamepad] --> M[Priority]
    A[Adaptive controller] --> M
    M --> V[Virtual controller]
    V -. rumble .-> G
```

```toml
{{#include recipes/adaptive.toml}}
```

`rumble = "primary"` sends a game's rumble to the gamepad alone.

`model:045e:0b0a` means any Xbox Adaptive Controller on a USB cable. Over Bluetooth the controller says it is another model: `model:045e:0b0c`, or `model:045e:0b21` over Bluetooth LE. These numbers are from SDL's list of controllers and weren't checked on one here; `ctrlassist pads` prints what yours is called, and its exact name tells it from a second one.

## One controller as both players

One person playing both sides of a two-player game.

```mermaid
flowchart LR
    P[Controller] --> D[Multicast or Unicast]
    D --> A[Virtual controller 1]
    D --> B[Virtual controller 2]
```

Both at once, every press going to both players:

```toml
{{#include recipes/both-players.toml}}
```

Or one at a time, for a game played in turns:

```toml
{{#include recipes/in-turn.toml}}
```

In turn, the controller's Mode button (the Xbox, PS or Home button) hands it to the next player, and the game doesn't see that button. `ctrlassist select in-turn demux` does the same from a terminal.

## Two players who swap

Two players, each with a game of their own on a virtual controller of their own, who can take over each other's when one is stuck.

```mermaid
flowchart LR
    A[Player one's controller] --> M1[Toggle]
    B[Player two's controller] --> M1
    B --> M2[Toggle]
    A --> M2
    M1 --> V1[Virtual controller 1]
    M2 --> V2[Virtual controller 2]
```

```toml
{{#include recipes/swap.toml}}
```

Each player starts with their own game. A player's Mode button takes the other player's game, and pressed again gives it back. Someone who has taken the other's game still has their own, and plays both until the other player presses Mode as well, which swaps the two. `ctrlassist setups` shows who has which, and `ctrlassist select swap first` or `ctrlassist select swap second` hands one over from a terminal.

This needs the [full form](./configuration.md#the-full-form) of a profile: two muxes that share their controllers, which no mode alone describes.

## One helper for two players

Two players with a game each, and one helper who assists whichever needs it.

```mermaid
flowchart LR
    H[Helper's controller] --> D[Unicast]
    A[Player one's controller] --> M1[Priority]
    D --> M1
    B[Player two's controller] --> M2[Priority]
    D --> M2
    M1 --> V1[Virtual controller 1]
    M2 --> V2[Virtual controller 2]
```

```toml
{{#include recipes/tag-team.toml}}
```

The helper starts with player one, taking over whatever they touch as an Assist does in Priority. The helper's Mode button moves them to the other player, anything they are holding with them; `ctrlassist select tag-team share` does the same. For more players, raise `outputs` and add a source, a mux and a sink for each.
