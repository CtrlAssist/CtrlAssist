# Spikes: a Moonshine stream's pads

Working code for [the plan](../../docs/plans/moonshine.md). Nothing here ships, and it goes when the plan's choice is made.

It is a flake of its own, so the workspace's lock doesn't carry a fork of Moonshine:

```sh
nix build ./spikes/moonshine#checks.x86_64-linux.baseline -L
```

Each check is one NixOS virtual machine, [`harness.nix`](harness.nix): two users who each stream, alice with a graphical session at the seat and bob with none, each with a CtrlAssist daemon of their own started by lingering. There is no Moonlight client and no GPU. A stream is Moonshine's own `moonshine-sandbox-test`, the sandbox an application gets with [`stream-probe.sh`](stream-probe.sh) in it in place of a game, and a client's pad is its `moonshine-pad-test`. What Moonshine's server adds to that, a session's name and an application's options, is not run.

| Check | Moonshine | Shows |
|---|---|---|
| `baseline` | the fork's `main`, as Moonshine has it | What the plan found: a stream's pads closed to the user's daemon, a setup of them held, its virtual pad on the host and not in the stream, and a second user's stream given the first's pads |

[`common.py`](common.py) is every check's helpers; each check's own script follows it.
