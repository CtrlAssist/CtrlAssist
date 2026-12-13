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
| `tag` | the fork's `spike/tag` | Spike A: a stream's devices their user's alone by a udev rule, its client pads withheld by an option, and a setup's virtual pad taken into the stream by its tag, for the four identities and for two users at once. And what it can't do: a stream with no setup, or whose daemon was killed, has no pad |
| `claim` | the fork's `spike/claim` | Spike B: the same, with Moonshine asking the user's daemon which pads a setup has in place of the option. A stream with no setup has its pads, a setup takes them out and gives them back, a profile that starts by itself has a pad before the stream does, and a daemon killed and back is taken up again |
| `gaps` | the fork's `spike/acl` | What the two left unrun: a stream's devices given to its user by an ACL, which udev has nothing against; a setup of a stream's pad and a desk pad together; a client pad's motion reaching a virtual DualSense; and a pad another user makes with a stream's tag, which is taken into that stream |
| `handoff` | the fork's `spike/handoff` | The hand-off: a stream's pads closed to everyone on the host, their own user too, by a group of that user's Moonshine alone, and handed to the daemon as open descriptors; the virtual pad named to Moonshine, which takes nothing in for its tag alone; with all that `claim` shows, a client pad's motion and touchpad, what a game sends a virtual DualSense reaching the client's pads, a pad an application in the stream makes, and pads made on the host with a stream's tag left out |
| `server` | the fork's `spike/handoff` | What Moonshine's server itself does, short of a GPU and a client, by the fork's `moonshine-session-test`: its configuration file naming the daemon's socket, its own launch of an application, its session name, and its handling of the client's controller messages, with a setup of each identity on two controllers and a lightbar color coming back |
| `handoff-plain` | the fork's `spike/handoff` | The same script where no user has a group of their own: a stream's pads are their user's by an ACL, the daemon opens them itself, and the rest holds |

[`common.py`](common.py) is every check's helpers; each check's own script follows it.

## Working on a spike

A check builds both projects from nothing at every change. [`fast.nix`](fast.nix) runs one from what cargo built in the two working trees, laid over packages built once:

```sh
cargo build -p ctrlassist-cli                                    # here, in the dev shell
nix develop ./spikes/moonshine#moonshine -c cargo build -p moonshine-tools   # in the fork's checkout
SPIKE_CTRLASSIST=$PWD/target/debug SPIKE_MOONSHINE=<the fork's checkout> \
  nix build --impure ./spikes/moonshine#fast.claim -L
```

The fork is built in this flake's own shell for it, so that it links what the machine has. Nothing is recorded from a fast run.
