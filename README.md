<!-- ANCHOR: overview -->
![Banner](docs/artwork/banner.png)

**CtrlAssist** brings "controller assist" to Linux gaming by allowing multiple physical controllers to operate as a single virtual input device. This enables collaborative play and customizable gamepad setups, making it easier for players of all ages and abilities to enjoy games together: a parent taking tricky jumps for a child, a friend steering while you handle the buttons, a player with limited mobility sharing a game's controls with a partner. While similar features exist on game consoles, CtrlAssist is an open source project that enhances accessibility for PC gaming, offering additional quality-of-life improvements through virtual input devices on Linux.

[![CI Pipeline](https://github.com/CtrlAssist/CtrlAssist/actions/workflows/ci.yml/badge.svg)](https://github.com/CtrlAssist/CtrlAssist/actions/workflows/ci.yml)
[![Coverage](https://codecov.io/gh/CtrlAssist/CtrlAssist/branch/main/graph/badge.svg)](https://codecov.io/gh/CtrlAssist/CtrlAssist)
[![Documentation](https://readthedocs.org/projects/ctrlassist/badge/?version=latest)](https://ctrlassist.readthedocs.io/)
[![Latest release](https://img.shields.io/github/v/release/CtrlAssist/CtrlAssist)](https://github.com/CtrlAssist/CtrlAssist/releases)
[![License](https://img.shields.io/github/license/CtrlAssist/CtrlAssist)](https://github.com/CtrlAssist/CtrlAssist/blob/main/LICENSE)

## ✨ Features

- 🎮 Combine or split controllers into virtual gamepads
  - Merge a Primary and an Assist into one virtual gamepad
  - Or split one controller across several virtual gamepads
- 🎛️ Customizable multiplexing modes for buttons and axes
  - Logically merging or preempting events is flexible
  - Route to one virtual gamepad at a time, or to all at once
- 🙈 Real controllers hidden while it runs
  - A game never sees a press twice, Steam included
  - They come back when the profile stops
- 🕹️ A virtual controller games recognize
  - Appears as a plain gamepad, an Xbox or a DualSense
  - Xbox or PlayStation button prompts, where a game has them
- 🫨 Feedback reaches the real controllers
  - Rumble to the primary, the assist, or both
  - DualSense lightbar, player lights and trigger effects
- 🔊 Shared sound across real controllers
  - Audio sinks and microphone sources mixed and routed
  - DualSense haptics & headset as another pipewire device
- 🧭 Motion and touch pass-through
  - Gyro and touch for DualSense and Steam Controllers
  - Aim assist for primary by switching gyros to lock on target
- 🪫 Battery levels pass through
  - Desktop clients display charge levels even when hiding
  - A virtual controller reports the lowest backing input
- 🔌 Disconnects are held, not broken
  - The other player carries on with the same virtual controller
  - A returning controller takes its place again
- 🖱️ Graphical user interfaces
  - Desktop GUI to manage controllers, profiles and settings
  - System tray menu for quick actions and status indicators
- 🛋️ Couch mode for the big screen
  - Drive the GUI from a TV remote or a gamepad, no mouse needed
  - Scaled-up 10-foot layout, automatic under Plasma Bigscreen
- ⌨️ Scriptable for custom automation
  - A `ctrlassist` CLI for everything, with shell completions
  - Profile configs for bespoke multiplexing beyond mode presets
- ⚡ Low latency and minimal overhead
  - One thread carries all input, real-time where the system allows
  - Tens of microseconds from a real controller to the virtual one

## 📸 Screenshots

GUI and system tray follow your desktop's theme and accent color.

| **Pads** — every controller and usage | **Pads** — in the light theme |
|:---:|:---:|
| ![Pads page showing a DualSense that the running couch profile has hidden](docs/screenshots/pads_pane.png) | ![Pads page in the light theme, on the assist's controller](docs/screenshots/pads_pane_light.png) |
| **Profiles** — who plays which part | **Virtual controller** — what games see |
| ![Profiles page on a running profile, with its Stop button and its two controllers](docs/screenshots/profiles_pane.png) | ![Pads page on the virtual Steam Controller a running profile makes](docs/screenshots/pads_pane_virtual.png) |
| **Settings** — notifications and couch mode | **About** — component status and versions |
| ![Settings page with a switch for each kind of notification](docs/screenshots/settings_pane.png) | ![About page listing the daemon, the hiding service, the tray, GUI and CLI](docs/screenshots/about_pane.png) |
| **Tray menu** — start, stop and change a profile | **Tray tip** — what runs, at a glance |
| ![Tray menu open on the running default profile, with its controllers, mode, rumble, gyro and visibility](docs/screenshots/system_tray_menu.png) | ![Tray icon with a green mark for a running profile, and its tip listing the default profile running and the couch profile ready](docs/screenshots/system_tray_hover.png) |


## 🎛️ Presets

Preset modes to simply and quickly create common assist profiles.

<!-- ANCHOR: modes -->
### 🔀 mux

Combine Primary and Assist controllers into one virtual gamepad.

- 👑 **Priority** (default): Assist controller overrides when active
  - Sticks and D-pad: Prioritize Assist when active (exceeds deadzone)
    - Buttons: Pressed while either controller presses
    - Triggers: Prioritize largest value from either
    - Touchpad: Prioritize Assist while touched
    - Gyro: Primary's, or Assist's while a chosen button is held
  - Ideal for partial and asynchronous assistance
    - E.g. Assist for camera while Primary for actions
- ⚖️ **Average**: Blend inputs from both controllers
  - Sticks: Averaged when both are active (exceed deadzone)
    - Buttons and D-pad: Logically OR'ed between controllers
    - Triggers: Averaged when both are active (exceed deadzone)
    - Touchpad: First to touch keeps it until lifted
    - Gyro: Never blended; as in Priority
  - Ideal for cooperative input and subtle corrections
    - E.g. For counter steer/brake assist in racing games
- 🔃 **Toggle**: Switch Active controller on demand
  - All inputs forwarded from currently active controller
    - Touchpad and gyro included
    - Toggle Active controller via Mode button on Assist
    - Or hand over from the GUI or the system tray
  - Ideal when fine-grain conflict-free control is needed
    - E.g. Game menu navigation or precise interventions

### 🔁 demux

Split one controller into multiple virtual gamepads.

- 📞 **Unicast**: Route controller to Active gamepad
  - All inputs forwarded to currently active virtual gamepad
    - Cycle Active gamepad via Mode button on the controller
    - Force feedback synchronized with Active gamepad
  - Ideal for switching between multiple virtual gamepads
    - E.g. Assist multiple players in turn, in a custom profile
- 📢 **Multicast**: Route controller to all virtual gamepads
  - All inputs forwarded to all virtual gamepads simultaneously
    - Including Mode button events from the controller
    - Force feedback synchronized with all virtual gamepads
  - Ideal for replicating input across multiple devices
    - E.g. For more advanced input multiplexing pipelines

### 🔂 relay

Relay one controller to another virtual gamepad.

- 🥸 **Disguise**: Present controller as another kind
  - All inputs forwarded to the one virtual gamepad
    - Every button included, none taken as a switch
    - Sticks passed as they are, without a deadzone
  - Ideal for one player who wants the features alone
    - E.g. Xbox prompts for a PlayStation controller
    - Or DualSense haptics and speaker over Bluetooth

<!-- ANCHOR_END: modes -->

The modes combine: one controller in each hand, two players who swap places, one helper for two players. The [user guide](https://ctrlassist.readthedocs.io/) has each as a ready profile under Recipes.

## 🏛️ Architecture

CtrlAssist is comprised of a collection of cooperating components:

```mermaid
graph LR

subgraph User
    Gui["GUI<br/><i>settings window</i>"]
    Cli["CLI<br/><i>command line</i>"]
    Tray["Tray<br/><i>system tray</i>"]
    Daemon["Daemon<br/><i>user daemon</i>"]
end

subgraph System
    Hider["Hider<br/><i>hiding service</i>"]
end

subgraph Controllers
    Real["Real"]
    Virtual["Virtual"]
end

Games["Games"]

Gui -->|socket| Daemon
Cli -->|socket| Daemon
Tray -->|socket| Daemon
Daemon -->|socket| Hider
Real -.->|input| Daemon
Daemon -.->|output| Virtual
Virtual -.-> Games
Hider -.->|hides| Real
```

| Component | Description |
|-----------|-------------|
| **Daemon** | Combines real controllers into virtual ones via profiles |
| **Hider** | Hides a running profile's real controllers from games |
| **Tray** | System tray for quick access and desktop notifications |
| **GUI** | Controller status, profile editor, and stack settings |
| **CLI** | Command line for everything the GUI and Tray can do |

The daemon and the tray ship as `ctrlassist` CLI subcommands; `ctrlassist-gui` and `ctrlassist-hider` as separate binaries.

<!-- ANCHOR_END: overview -->

## 📖 Documentation

Rendered docs available at [ctrlassist.readthedocs.io](https://ctrlassist.readthedocs.io/). Relative source links below:

- 🧭 New here? Start with [Installation](docs/book/src/getting-started/installation.md), then [Quick Start](docs/book/src/getting-started/quick-start.md).
- 🎛️ Setting things up? See [GUI & Tray](docs/book/src/guide/gui-tray.md) and [Profiles](docs/book/src/guide/profiles.md).
- 🩺 Something wrong? See [Troubleshooting](docs/book/src/operations/troubleshooting.md) and the [FAQ](docs/book/src/reference/faq.md).
- ⌨️ Scripting? See the [Command Line](docs/book/src/guide/cli.md) and [Configuration Files](docs/book/src/guide/configuration.md).
- 🏗️ Curious how it works? See [How It Works](docs/book/src/reference/how-it-works.md), and design in [Architecture](docs/architecture.md).
- 🤝 Want to help? See the [Contributing Guide](.github/CONTRIBUTING.md).

## 📚 Background

<!-- ANCHOR: background -->
### 🤷 Who is CtrlAssist for?

CtrlAssist is designed for anyone who wants to combine multiple controllers into one, enabling collaborative play, real-time assistance, or better gamepad ergonomics. Ideal for accessibility and partial asynchronous input, e.g. offloading camera angle management, movements requiring speed and precision, or on standby backup during difficult combat encounters. CtrlAssist is especially for:

- 👨‍🦯👩‍🦼 Players with disabilities or motor skill challenges
- 🐣🤹 Beginners still developing muscle memory for controller gameplay
- 🧗‍♂️🧗 Experienced gamers helping newcomers through challenging routes
- 👧👴 Families with young or elder relatives who'd like to participate
- 🕺💃 Anyone into collaborative co-op for single or multiplayer games

### 🥔 Why not pass the controller?

Playing "hot potato" with a gamepad may be sufficient for some scenarios, like turn-based games, divvying up levels, menu navigation, but falls short for many reasons:

- 🎭 Broken immersion
  - Context switching in real life pulls players out of the story
- ⌛ Added friction
  - Awkward handoffs and delays interfere with real-time gameplay
- 💤 Reduced agency
  - Waiting for returned control can kill spontaneity and focus
- 🎓 Deprived learning
  - Absent haptic feedback hinders recognizing cues or boss telegraphs
- 🛟 Marginal assistance
  - Inhibited intervention may only compound unnecessary frustration
- 🕹️ Individual ergonomics
  - One gamepad's size or adaptive layout rarely suits every player

Accessibility features such as controller assist address this by enabling simultaneous partial input/output for multiple controllers for more fluid and collaborative gameplay.

<!-- ANCHOR_END: background -->

### Related

- [Controller Assist on Xbox and Windows](https://support.xbox.com/en-US/help/account-profile/accessibility/copilot)
- [Second Controller Assistance on PlayStation](https://www.playstation.com/en-us/support/hardware/second-controller-assistance/)
- [InputPlumber](https://github.com/ShadowBlip/InputPlumber): Open source input router and remapper daemon for Linux

## 🙏 Acknowledgments

Full third-party notice included with releases. Notable third-parties include:

- [Slint](https://slint.dev) – Declarative GUI toolkit powering for responsive interfaces
- [Zenoh](https://www.zenoh.io) – Zero-overhead pub/sub unifying socket IPC across the stack
- [ksni](https://github.com/iovxw/ksni) – StatusNotifierItem library behind the system tray
- [evdev](https://github.com/cmr/evdev) – Reading real controllers and making virtual ones
- [SDL_GameControllerDB](https://github.com/mdqinc/SDL_GameControllerDB) – Community controller layout database
- [TisVlay](https://github.com/TisVlay/TisVlay) – Tooling, GUI and conventions this rewrite is built on
