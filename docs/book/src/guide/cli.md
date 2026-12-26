# Command Line

Everything the tray does, the `ctrlassist` command does too, which suits scripts and remote sessions.

Every command is a short request to the daemon, except `service daemon` and `service tray`, which *are* the daemon and the tray, and `tui`, which stays open. With no daemon running, a command that only reads (`status`, `pads`, `identities`, `setups`, and `profile list`, `show` and `validate`) says so at once and exits with status 1, so a script can ask whether the daemon is up without bringing it up; a command that acts, and `tui`, has the daemon started first. A command run outside your login session, as from `sudo` or a cron job, needs to be told where the daemon is: see [Troubleshooting](../operations/troubleshooting.md#xdg_runtime_dir-isnt-set-to-an-absolute-path).

## The terminal interface

```sh
ctrlassist tui
```

The GUI's everyday use, in a terminal: for a machine reached over SSH, a session with no desktop, or anyone who would sooner stay where they are. It shows what the daemon reports and asks it for what you pick, as the GUI and the tray do, so leaving it changes nothing that runs.

```text
 CtrlAssist  [Profiles]  Pads                                           daemon ● 0.5.1 · hiding service
┌Profiles──────────────────────────────┐┌ couch ▶ Running ─────────────────────────────────────────────┐
│› ▶ couch                             ││STATUS                                                        │
│  ○ default                           ││  Stop…        Games see the Xbox pad at event27              │
│    graph                             ││                                                              │
│                                      ││HAS CONTROL                                                   │
│                                      ││  mux          primary  DualSense Wireless Controller · 4e:14 │
│                                      ││                                                              │
│                                      ││RUNNING WITH                                                  │
│                                      ││  assist       Xbox Wireless Controller · :3039               │
│                                      ││  primary      DualSense Wireless Controller · 4e:14          │
│                                      ││  virtual      ◆ xbox /dev/input/event27                      │
│                                      ││                                                              │
│                                      ││SETTINGS                                                      │
│                                      ││  Mode         Toggle                                         │
│                                      ││  Primary      DualSense Wireless Controller · 4e:14          │
│                                      ││  Assist       Xbox Wireless Controller · :3039               │
│                                      ││  Identity     Xbox                                           │
└──────────────────────────────────────┘└──────────────────────────────────────────────────────────────┘
 ↑↓ move  → open  s start/stop  n new  r reload  Tab pads  ? keys  q quit
```

Two pages, switched with **Tab**:

- **Profiles** lists every profile, the running ones first, each with the tray's mark: ▶ running, ⏸ waiting for a controller that left, ■ failed, ⟳ starting, ○ controllers still to choose, ! something wrong in its file. The profile under the cursor shows on the right: **Start** or **Stop**, **Update…** when the profile has changed since it started, who **has control** where there are turns, what it runs with, and its settings. Each setting is picked from a list and kept at once, as in the GUI, and a controller picked identifies itself; what a setting means is on [Profiles](./profiles.md). A profile written by hand in the [full form](./configuration.md#the-full-form) shows its file in place of settings.
- **Pads** lists every controller: ● connected, ○ remembered, ▶ in a running profile, and ◆ for each virtual controller. The one under the cursor shows what tells it from others, the profiles that name it, and **Identify**, which buzzes, blinks and beeps it. A connected controller you may not open, as one that belongs to another user of the computer, says "no access": no profile of yours can use it.

| Key | What it does |
|---|---|
| **↑ ↓**, or **k j** | Move. |
| **→**, **Enter**, or **l** | From the list to the page beside it; on a row, pick it. |
| **←**, **Esc**, or **h** | Back. |
| **Tab** | The other page. |
| **s** | Start the profile under the cursor, or stop it after asking. |
| **n** | A new profile; type its name. |
| **i**, **f** | Identify a controller; forget one that isn't connected, after asking. |
| **r** | Have the daemon read its profiles again, after a file was edited by hand. |
| **?** | The keys. |
| **q**, **Ctrl-C** | Leave. |

A remote that sends arrows, OK and Back drives it. What the daemon refuses is said on the last line until the next key. The marks need a terminal font that has them, as most do.

## Which command does what the tray does

| In the tray | On the command line |
|---|---|
| A profile's **Start** / **Stop** | `ctrlassist start <name>`, `ctrlassist stop <name>` |
| A running profile's details | `ctrlassist setups` |
| **Has control** | `ctrlassist select <setup> <node> [choice]` |
| A profile's settings | Write the profile, then `ctrlassist profile put` |
| A pick while the profile runs | `ctrlassist profile put`, then `ctrlassist update <name>` |
| **Pads** | `ctrlassist pads` |
| **Identify**, **Forget** | `ctrlassist identify <pad>`, `ctrlassist forget <pad>` |

`ctrlassist diagnostics` prints the report that the GUI's **Diagnostics** button copies, to paste into a bug report. It needs no daemon and no GUI, so it is the way to a report on a machine where either doesn't start.

## For scripts

Each command that lists takes `--json` and prints one JSON value, as `status` does; the reference below says which.

```sh
ctrlassist setups --json | jq -r '.[] | "\(.name) \(.phase)"'
```

`ctrlassist status --json` prints its JSON whatever it finds, with nothing on standard error, and its exit status says whether the daemon can be used. When its `alive` is `false`, `reason` says why: `unreachable` when the daemon's socket doesn't open, as when no daemon is running, and `no-token` when the socket opens but no daemon has announced itself there, as while a daemon is stopping. `reason` is `null` for a daemon that is alive, and `error` has the detail when something failed. Where there is no socket to ask, as [without a runtime directory](../operations/troubleshooting.md#xdg_runtime_dir-isnt-set-to-an-absolute-path) and no `--socket`, `socket` is `null` and `reason` is `unreachable`. `clients` lists what is connected to the daemon and stays so, the tray, the GUI and `ctrlassist tui`: each one's `kind`, its `version`, and an `instance` that tells two of a kind apart. It is `null` where the daemon can't be used, or went as it was asked. Plain `status` says each kind and version in a line, with a count where several are alike.

A request the daemon refuses ends with a code in brackets that a script can match on, such as `(unknown-pad)`, `(pad-in-use)`, `(invalid-profile)` or `(setup-exists)`.

## Completions

The packages install completions for bash, zsh and fish. They complete the command's own words, and the names of your controllers, profiles and setups, read from the running daemon as you press Tab.

## Reference

Generated from the command itself.

{{#include ../generated/cli.md}}
