# Checks: a Moonshine stream's pads

The virtual machine checks of CtrlAssist with a Moonshine stream, for [the plan](../../../docs/plans/moonshine.md). They build a fork of Moonshine that has the changes offered to it, so they are run by hand and not by CI until Moonshine has them.

It is a flake of its own, so the workspace's lock doesn't carry a fork of Moonshine:

```sh
just vm-moonshine baseline
```

Each check is one NixOS virtual machine, [`harness.nix`](harness.nix): two users who each stream, alice with a graphical session at the seat and bob with none, each with a CtrlAssist daemon of their own started by lingering. There is no Moonlight client and no GPU. A stream is Moonshine's own `moonshine-sandbox-test`, the sandbox an application gets with [`stream-probe.sh`](stream-probe.sh) in it in place of a game, and a client's pad is its `moonshine-pad-test`. What Moonshine's server adds to that, a session's name and an application's options, is not run.

| Check | Moonshine | Shows |
|---|---|---|
| `baseline` | the fork's `main`, as Moonshine has it | What the plan found: a stream's pads closed to the user's daemon, a setup of them held, its virtual pad on the host and not in the stream, and a second user's stream given the first's pads; and a pad any user who may make a device gives a stream's tag is taken into that stream |
| `isolation` | the fork's `isolation` | What the fork changes that stands with no remapper, with a group for each user's Moonshine: a stream's pads closed to all but that group, an SDL that stays in the stream taking a pad that comes after it first looked, a pad that goes leaving, a pad made on the host with a stream's tag left out, a pad an application in the stream makes taken in, a device named to have root open a file opening nothing, and two users' streams apart |
| `isolation-plain` | the fork's `isolation` | The same where no user has a group of their own |
| `handoff` | the tail of the fork's stack, `vplus-haptics` | The hand-off: a stream's pads closed to everyone on the host, their own user too, by a group of that user's Moonshine alone, and handed to the daemon as open descriptors; the virtual pad named to Moonshine, which takes nothing in for its tag alone; a stream with no setup, a setup of each identity, a profile that starts by itself, two users at once, a daemon killed and back, a setup with a desk pad, a client pad's motion and touchpad, what a game sends a virtual DualSense reaching the client's pads, a pad an application in the stream makes, and pads made on the host with a stream's tag left out |
| `server` | the tail of the fork's stack, `vplus-haptics` | What Moonshine's server itself does, short of a GPU and a client, by the fork's `moonshine-session-test`: its configuration file naming the daemon's socket, its own launch of an application, its session name, and its handling of the client's controller messages, a client's request for its pads' haptics as the Sunshine fork's PCM, with a game's haptic report coming back as that message, its start and its end, and a setup of each identity on two controllers and a lightbar color coming back |
| `handoff-plain` | the tail of the fork's stack, `vplus-haptics` | The same script where no user has a group of their own: a stream's pads are their user's by an ACL, the daemon opens them itself, and the rest holds |

[`common.py`](common.py) is every check's helpers; each check's own script follows it.

## Working on one

A check builds both projects from nothing at every change. [`fast.nix`](fast.nix) runs one from what cargo built in the two working trees, laid over packages built once:

```sh
cargo build -p ctrlassist-cli                                    # here, in the dev shell
nix develop ./packaging/nix/moonshine#moonshine -c cargo build -p moonshine-tools   # in the fork's checkout
SPIKE_CTRLASSIST=$PWD/target/debug SPIKE_MOONSHINE=<the fork's checkout> \
  nix build --impure ./packaging/nix/moonshine#fast.handoff -L
```

The fork is built in this flake's own shell for it, so that it links what the machine has. Nothing is recorded from a fast run.
