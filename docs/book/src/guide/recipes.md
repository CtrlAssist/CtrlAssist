# Recipes

Arrangements beyond one player and one helper. Each is a profile, shown here whole. The first four are what the [modes](./profiles.md#mode) do as they come, so they can be made on the GUI's **Profiles** page as well; the last two need a profile written by hand.

To use one, save it as a file, put your own controllers where it names made-up ones (`ctrlassist pads` prints what each of yours is called, and [Configuration Files](./configuration.md#naming-a-controller) has the ways to write that), and give it to CtrlAssist:

```sh
ctrlassist profile put two-hands.toml   # kept, named `two-hands` after the file
ctrlassist start two-hands
```

Every recipe on this page is run by CtrlAssist's own tests, with made-up controllers: each press named below is made and read back from the virtual controller a game would read. [Requirements](../reference/requirements.md#what-has-been-tried) says which a person has tried with real controllers.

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

## An adaptive controller with a helper

A player on an Xbox Adaptive Controller, and a helper beside them on a standard gamepad who steps in for whatever is out of reach. One person can use the two the same way, the gamepad for what the adaptive controller isn't set up for.

```mermaid
flowchart LR
    A[Player's adaptive controller] --> M[Priority]
    G[Helper's gamepad] --> M
    M --> V[Virtual controller]
```

```toml
{{#include recipes/adaptive.toml}}
```

This is the Priority mode with the player as the Primary and the helper as the Assist: the player plays, and the helper takes over a stick or a button for as long as they touch it. A game's rumble goes to both; the adaptive controller is thought to have no motors, so it is the helper who feels it.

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

## One controller as another

One player, nobody helping, and a game that should take the controller for another kind: a PlayStation controller where a game shows only Xbox prompts, or a controller the game doesn't know at all.

```mermaid
flowchart LR
    P[Controller] --> D[Disguise]
    D --> V[Virtual controller]
```

```toml
{{#include recipes/disguise.toml}}
```

This is the Disguise mode. No button is taken as a switch, so every button the virtual controller has reaches the game, the Mode button among them, and the sticks and triggers are passed on as they are. `rumble = "none"` keeps the controller still; leave it out to feel the game.

The same mode is how one player gets the rest of what a virtual controller brings. With `identity = "dualsense"` and `speaker = "all"`, and `rumble` left out, a DualSense over Bluetooth plays a game's sound and haptics, which off its cable it can only through a profile: see [Audio](./audio.md#over-bluetooth). Its haptics [follow Rumble](./audio.md#haptics-follow-rumble), so `rumble = "none"` leaves it the sound alone.

## Two players who swap

Two players, each on a virtual controller of their own, who swap which one they play without handing the real controllers across: to trade places in a game, or to get each other past a hard part.

```mermaid
flowchart LR
    A[Player one's controller] --> M1[Toggle]
    B[Player two's controller] --> M1
    B --> M2[Toggle]
    A --> M2
    S([Mode, on either controller]) -.-> M1
    S -.-> M2
    M1 --> V1[Virtual controller 1]
    M2 --> V2[Virtual controller 2]
```

```toml
{{#include recipes/co-op-swap.toml}}
```

Each player starts on their own virtual controller. The Mode button (the Xbox, PS or Home button) of either controller swaps the two, both at the one press, and pressed again swaps them back. Presses that overlap count once, so two players who reach for it together swap once.

Neither virtual controller sees that button, so from these two controllers it no longer opens Steam's overlay or a console's menu; name another button in `[switch.swap]` to keep it for that. `ctrlassist setups` shows who is on which, and `ctrlassist select co-op-swap first` swaps them from a terminal: naming either toggle swaps both.

If a controller disconnects, the virtual controller its player was on rests until it is back, and it comes back to where it was. A press in the meantime still swaps, which leaves the other virtual controller resting.

This needs the [full form](./configuration.md#the-full-form) of a profile: two toggles over the same two controllers that follow one switch, which no mode alone describes.

## One helper for two players

Two players, each on a virtual controller of their own, and one helper who assists whichever needs it.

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
