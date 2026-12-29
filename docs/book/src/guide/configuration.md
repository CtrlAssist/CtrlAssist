# Configuration Files

A profile is kept as a short TOML file. This page is the reference for what such a file can say and for the commands that keep, check and change them; [Profiles](./profiles.md) says what the choices mean.

```sh
ctrlassist profile put couch.toml      # keep it, named `couch` after the file
ctrlassist profile put couch.toml --name sofa
ctrlassist profile list
ctrlassist profile show couch
ctrlassist profile validate couch.toml # check a file without keeping it
ctrlassist profile delete couch
```

A name is 1 to 32 lowercase letters, digits and hyphens. A profile that is wrong is refused, with where and what:

```text
Error: node.second.inputs[1]: no source or node named `tow` (invalid-profile)
```

Putting a profile changes a setup that is already running it, at once; see [below](#changing-a-running-setup).

## Presets

A preset is a whole arrangement in a few lines: `mode` names an arrangement, and the rest fill it in.

```toml
mode = "priority"
primary = "0a:1b:2c:3d:4e:14"
assist = "model:054c:09cc"
identity = "xbox"       # optional
bluetooth = false       # optional
haptics-source = "auto" # optional
rumble = "primary"      # optional
speaker = "all"         # optional
microphone = "primary"  # optional
assist-gyro = "left-bumper"  # optional
hide = "grab"           # optional
managed = true       # optional
```

| Mode | Takes | Does |
|---|---|---|
| `priority` | `primary`, `assist` | Two controllers as one. The assist takes over whatever it touches. |
| `average` | `primary`, `assist` | Two controllers as one. Sticks and triggers blend. |
| `toggle` | `primary`, `assist` | Two controllers as one, one at a time. The Mode button hands over. |
| `unicast` | `pad`, `outputs` | One controller as several virtual ones, one at a time. |
| `multicast` | `pad`, `outputs` | One controller as several virtual ones, all at once. |
| `disguise` | `pad` | One controller as one virtual one, which says it is whatever `identity` is. |

`outputs` is how many virtual controllers to make; 2 if left out. What each mode does is on [Profiles](./profiles.md#mode).

`rumble` is who feels what a game rumbles, for the three presets of two controllers and for `disguise`: `all` (the default), `primary`, `assist` or `none`. See [Rumble](./profiles.md#rumble).

`speaker` and `microphone` are whose speaker plays a game's sound and whose microphone it hears, for the same four presets: `none` (the default), `all`, `primary`, `assist` or `active`. See [Audio](./audio.md).

A `disguise` has one controller, so each of the three is `all` or `none` there.

`assist-gyro` is when a game gets the assist's motion sensors in place of the primary's, for the `priority` and `average` presets: `none`, the default, never; `always`; or while the assist holds a button, by a [button's name](#button-names), or rests a thumb or hand on a [Steam Controller](./steam-controller.md#what-carries-over) (`left-stick-touch`, `right-stick-touch`, `left-grip-touch`, `right-grip-touch`). See [Gyro](./profiles.md#gyro).

`hide` is how the real controllers are kept from games while the arrangement runs, in any profile, a preset or not: `full` (the default), `grab` or `none`, which the GUI calls Hidden, Grabbed and Visible. See [Visibility](./profiles.md#visibility).

`identity` is what the virtual controller presents itself as: `generic` (the default), `xbox`, `dualsense` or `steam-controller`; `ctrlassist identities` lists them and whether each can be made on this machine. See [Identity](./profiles.md#identity).

`bluetooth = true` has a virtual DualSense say it is on Bluetooth, for a game under GE-Proton to give it its own haptics; another identity passes over it. See [Identity](./profiles.md#identity).

`haptics-source` is where the haptics of the DualSenses on Bluetooth behind it come from, for the four presets that feel a game's rumble: `auto` (the default), `game`, `sound` or `both`. See [Haptics source](./audio.md#haptics-source).

`managed = true` has the daemon start the profile whenever its controllers are connected. See [Managed](./profiles.md#managed).

### Button names

Where a profile names a button, it is one of `south`, `east`, `north`, `west`, `left-bumper`, `right-bumper`, `select`, `start`, `mode`, `left-thumb`, `right-thumb`, `dpad-up`, `dpad-down`, `dpad-left`, `dpad-right` or `touchpad`, or one of a [Steam Controller](./steam-controller.md#what-carries-over)'s back buttons, `paddle-1` to `paddle-4`.

The four face buttons are named by where they sit, not by what is printed on them, so a name is the same place on every controller:

| Name | Xbox | PlayStation | Nintendo |
|---|---|---|---|
| `south` | A | cross | B |
| `east` | B | circle | A |
| `north` | Y | triangle | X |
| `west` | X | square | Y |

A [Steam Controller](./steam-controller.md)'s four are marked and placed as an Xbox controller's.

## Naming a controller

`ctrlassist pads` prints what each controller is called, in its `ID` column. A profile can name one three ways:

| Written as | Means |
|---|---|
| `0a:1b:2c:3d:4e:14` | That controller, by its own address. |
| the full id from `ctrlassist pads`, such as `serial:045e:0b12:3039…` | That exact controller. |
| `model:054c:0ce6` | Any controller of that vendor and product. |

A `model:` name is handy but can't tell two identical controllers apart. If two parts name the same model, each takes a different controller, in the order they were connected. When that order matters, name them exactly.

## The full form

A preset is shorthand. The full form names every part, for arrangements a preset can't describe. Here one helper assists two players in turn, with most of its keys in use ([Recipes](./recipes.md) has plainer ones to start from):

```toml
[source.one]
pad = "0a:1b:2c:3d:4e:14"

[source.two]
pad = "a4:5e:60:c1:22:07"

[source.helper]
pad = "1a:2b:3c:4d:5e:da"
deadzone = 0.15                    # this one's stick is worn

[node.share]
demux = "unicast"
input = "helper"
outputs = 2

[node.first]
mux = "priority"
inputs = ["one", "share.0"]        # later inputs outrank earlier ones

[node.second]
mux = "priority"
inputs = ["two", "share.1"]
engage = 0.2
release = 0.1
rules = { trigger = "blended" }    # priority everywhere else
feedback = ["two"]                 # the helper doesn't feel this game

[sink.player-one]
input = "first"
identity = "generic"

[sink.player-two]
input = "second"
identity = "xbox"
```

- A **source** is a controller. `deadzone` treats a stick or a trigger resting inside it as untouched: a number from 0 to less than 1, the whole of its travel, and 0.1 if it isn't written. A preset of one controller (`unicast`, `multicast`, `disguise`) gives its source 0: with nobody to take over from, a deadzone would only keep small movements from the game.
- A **node** combines. A `mux` takes several `inputs` to one output, by `priority`, `average` or `toggle`. A `demux` takes one `input` to several `outputs`, `unicast` or `multicast`; its outputs are called `name.0`, `name.1` and so on.
- A **sink** is a virtual controller, following a source or a node. It takes `identity`, `bluetooth` and `haptics-source` as a preset does.
- `engage` and `release` are how far a stick or trigger must move for a mux to count an input as touching it, and how far back before it lets go.
- `feedback` says who feels rumble: `"active"` (whoever is playing), `"none"`, or a list of a mux's inputs.
- `switch` is the button that hands over a toggle or a unicast: a [button's name](#button-names), on any of its inputs; a table that says whose button it is, `{ button = "select", input = "one" }`, for a mux; or `false` for none.
- A `[switch.<name>]` table is a switch several toggles follow: each says `switch = "<name>"`, and one press of its `button`, on any of their controllers, hands all of them over together. It is the Mode button if `button` isn't written, and no virtual controller sees it. A toggle that follows one waits for its controller if it disconnects, where a toggle with a button of its own passes on to the next. [Two players who swap](./recipes.md#two-players-who-swap) is made of one.
- `gyro` hands a mux's motion sensors to one of its inputs, in place of its first: while that input holds a button, `{ button = "left-bumper", input = "assist" }`, or always, with `button` left out, `{ input = "assist" }`. A mux that selects an input, as a toggle does, has none.

### Audio

An `[audio.<name>]` table joins a virtual controller to some of the controllers' speakers, or to some of their microphones. [Audio](./audio.md) says what that is like to play with; a virtual controller that no table names has no sound device.

```toml
[audio.sound]
speaker = "player-one"          # a sink: what a game plays to it
pads = ["one", "helper"]        # sources: who hears it

[audio.voice]
microphone = "player-one"       # a sink: what the game hears
pads = ["one", "helper"]        # sources: whose microphones
mode = "held"
button = "touchpad"             # heard only while it is held
```

- A table has `speaker` or `microphone`, and not both. A virtual controller can have several tables.
- `mode` is which of the `pads` are joined:

| `mode` | Joined |
|---|---|
| `all`, the default | Every one of them. |
| `selected` | One at a time: its `switch` hands over, as a toggle's does. |
| `active` | Whoever feels the virtual controller's rumble. |
| `held` | Each of them for as long as it holds the table's `button`. |

- `switch`, for `selected`, is a button's name, the name of a `[switch.<name>]` table, or `false` for none. With a table that toggles follow too, the sound is handed over with the controls.
- A button an audio table uses is never seen by a game.

`ctrlassist select couch voice` hands over a `selected` table by its name, as it does a toggle.

A preset and the full form don't mix in one file.

## Changing a running setup

```sh
ctrlassist profile put couch.toml
```

A setup running the profile takes the change up as the profile is kept, and `profile put` says what came of it. A change that keeps the same virtual controllers, as many and of the same identities, is applied as the setup runs, and a game notices nothing: other controllers, a mode, a threshold, a rule, a deadzone, who feels rumble, the switch button, even how the parts are wired. A controller that is swapped out is given back to the system and the new one hidden; one that only changes parts stays as it is. A toggle goes on with whoever had control, and toggles that follow one switch go on together: with what they had where that is still one choice for all of them, and with their first otherwise. Changing a virtual controller's identity or `bluetooth`, how many there are, or `hide`, restarts the setup, which a game sees as its controller disconnecting and a new one connecting; some games then take up the new one's haptics and trigger effects only once they are restarted themselves. If the setup can't take the change, as when a controller the profile now names is in use by another, the profile is kept all the same, the setup carries on as it was, and `ctrlassist setups` says why until it can.

### Editing the files by hand

The daemon keeps each profile as `<name>.toml` in `~/.config/ctrlassist/profiles`, and goes by what it read when it started. After editing a file there, or adding or removing one:

```sh
ctrlassist reload
```

It says what it found changed. A running setup whose profile changed is brought up to it at once: as it runs where the virtual controllers stay the same, and by a restart where one must be made anew. A file with something wrong in it is still listed, with what is wrong, and a setup running its earlier text carries on as it was.

To hand over a toggle or a unicast without its button:

```sh
ctrlassist select couch mux assist   # by name
ctrlassist select couch mux          # the next one
```

`ctrlassist setups` shows each such node with its choices, the current one in brackets. A toggle isn't handed to a controller that isn't connected: naming one changes nothing, unless the toggle follows a `[switch.<name>]` table, which waits for a controller that is away.
