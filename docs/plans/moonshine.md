# Pads of a Moonshine stream

## State

- **Status:** drafted on 2026-12-12 and revised the same day for the maintainer's answers; not reviewed. Nothing is built. No issue is open, here or at Moonshine.
- **Next action:** the maintainer's review of the decisions and of [For review](#for-review); then step 1, the harness.
- **Owed on hardware:** everything under [On hardware](#on-hardware). What this plan says about Moonshine was read in its source and seen on one running stream; none of the plan's own design has been run.

## Goal

A setup whose pads are a Moonshine stream's works as it does for pads on the desk: the daemon reads the stream's pads, the applications in that stream don't see them, and the virtual pad reaches the applications in that stream and nothing else. The desktop's programs don't get the setup's virtual pad. Two users streaming at once, each from a Moonshine instance of their own, are kept apart by permissions: neither user's daemon can open the other's pads, and each stream gets its own setup's virtual pad alone.

Each user that streams has a daemon of their own, on the host. For a user who is also at the desk, the tray and the settings window stay as they are, so a profile is kept and watched as it is today, changes to a running setup reach the stream, and a managed profile starts when the stream's pads arrive.

It is worth doing because it worked until Moonshine 0.20 and is the maintainer's own daily use: two Moonlight clients' pads merged on the host, between Moonshine and the game.

## What was found

Found on 2026-12-12 on the maintainer's desktop, after nixpkgs moved Moonshine from 0.19.2 to 0.22.0. Moonshine was read at `v0.22.0` and at `f803a21` (one commit later, "replace inputtino with uhid virtual gamepads"); CtrlAssist at `cfa92a9`. Each line says whether it was seen on the machine or only read.

**What Moonshine does since 0.20** (its pull request 288, for its issues 38 and 240):

- Every application runs in a bubblewrap sandbox. Its `/dev/input` starts empty, and a device task mounts into it each node whose `phys`, or whose HID parent's `HID_PHYS`, starts with the session's tag, `moonshine/<session>/` (`src/sandbox/devices.rs:384-404`). Read.
- The task checks no owner, group or mode, and mounts the host's own node: what the node allows on the host is what it allows in the sandbox (`devices.rs:266`, `device_helper.rs:185-242`). Read.
- It acts on `add` and `remove` and ignores every other event (`devices.rs:233-248`), so a pad whose driver is re-bound leaves the sandbox and comes back by its tag. Read.
- A udev rule, `72-moonshine-isolation.rules`, takes the seat-access tag off the stream's pads and gives them to the group `moonshine`, mode 0660. Seen: every event, js and hidraw node of both stream pads was `root:moonshine 0660` with no ACL.
- `/dev/uinput` in the sandbox is a CUSE device of Moonshine's, `/dev/moonshine-uinput-<session>` on the host (`root:moonshine 0660`, seen), which sets the tag as the `phys` of whatever is made through it (`src/sandbox/uinput_proxy.rs:8-14`). `/dev/uhid` is withheld (`src/sandbox/hostdev.rs:25`). Read.
- `host_gamepads = true` on an application also mounts every pad of the host that isn't Moonshine's, its hidraw node too (`hostdev.rs:83-112`). Read.
- The sandbox has no udev database (`/run/udev` is left out; seen in the bwrap command line), and `/run/ctrlassist` is bound into it, so the hiding service's socket is reachable from inside. Seen.
- The session's name is the constant `"moonshine"` (`src/main.rs:289`), one instance runs one session (`src/session/manager.rs:400-402`), and a pad's address comes from its index alone (`00:11:22:33:<index>:00` at `f803a21`; seen as `00:11:22:33:00:00` and `00:11:22:33:01:01` on 0.22.0). So two instances, as two users would run, share the tag, the CUSE device's name and the pads' addresses. Read; two instances were not run.
- Its documents say the sandbox "is not a security boundary" (`src/sandbox/mod.rs:14-16`, `TIPS.md:166`), and that streaming to two clients at once is "not a supported feature" (`README.md:247-249`).
- Nothing lets another program ask it to keep a pad out of a sandbox, and it publishes nothing about its sessions or pads. Read.

**What CtrlAssist does with such a pad today:**

- The daemon lists it, as any node with `ID_INPUT_JOYSTICK` (`crates/ctrlassist-device/src/hotplug.rs:141-149`), and can't open it: the user isn't in `moonshine`. Seen: `opening /dev/input/event261: Permission denied (os error 13)`.
- A managed profile starts all the same, since `ready()` asks whether a pad is listed and free, not whether it opens (`crates/ctrlassist-daemon/src/setups.rs:2740-2762`), and the setup sits in `Held`. Seen.
- The hiding service was never asked: the daemon opens a pad before it passes the descriptor (`setups.rs:845-853`, `:1140`). Had it been, `classify` refuses a pad without the seat-access tag (`crates/ctrlassist-hider/src/pad.rs:577-581`), and `presented` a caller not in front on the pad's seat (`crates/ctrlassist-hider/src/main.rs:359-365`). Read.
- The virtual pad is made on the host with `phys` `ctrlassist/virtual/…` and the seat's access, so no sandbox mounts it. Seen: Steam in the stream listed both stream pads and no virtual pad.
- Were the pad hidden, the rule's final assignments (`72-ctrlassist-hide.rules:146`) would outrank Moonshine's later ones, and the sandbox's applications, whose groups are the user's and `moonshine`, could not open the node Moonshine mounts. Read, not run.
- The markers that would hide it name its address (`addr-`, `uniq-`; `pad.rs:212-233`), which the next session's first pad and another instance's first pad share.
- Steam's blacklist was left holding `045e/02dd,054c/0ce6` with the daemon's record empty, and the stream's Steam, sharing the user's home, hid the stream's pads by it. Seen. An entry found already in the file is taken for the user's own and never removed (`crates/ctrlassist-daemon/src/blacklist.rs:89-95`), so one Steam wrote back as it exited, after the daemon took it out, stays.

**Also seen, of Moonshine alone:** the stream's DualSense touchpads were input devices of the desktop's KWin (the rule sets `LIBINPUT_IGNORE_DEVICE` only where the input device's own `phys` has the tag, which the PlayStation driver leaves empty), and the pads' `mouse*` nodes kept the seat's ACL (the rule names `event*|js*`). And any program that can make a device can give it the tag and have it mounted.

## Asked of the maintainer

Asked on 2026-12-12, before this revision.

- **Which case first:** two streams at once, as two Linux users each running their own Moonshine instance (`moonshine@<user>`), which is how Moonshine is already run. One instance serving several clients is not attempted.
- **Whose daemon:** each stream user's own, started by lingering as Moonshine's own service needs (`ctrlassist-daemon.service` is wanted by `default.target`; only the tray waits for a graphical session). A user who also has a session at the desk uses the tray and the window there, and what they change applies to the setup on their stream's pads as it runs: it is one daemon. A user with no session at the desk uses the CLI or the terminal interface, or keeps profiles made beforehand, which a stream's pads match every time since their addresses come from their index. Nobody manages another user's stream.
- **How strictly two stream users are kept apart:** by permissions. One stream user's processes can't open another's pads. A group both are in is not enough. A user's own desktop programs being kept from that user's stream pads was not asked for.
- **Which identities must work in a stream:** all four, the generic pad, Xbox, DualSense and Steam Controller.
- **A setup of a stream's pad and a desk pad together:** its virtual pad goes into the stream. The desk pad is hidden by the hiding service as today.
- **The fork:** `github.com/CtrlAssist/moonshine`, free to carry whatever proves the idea. What is offered to Moonshine is decided after something works.
- **A stream with no setup on its pads,** there being no daemon, no profile that names them, or a daemon that died: its applications get the client pads, as with Moonshine unchanged. A stream is never left without a pad.
- **Whether an application may have a client pad for a moment before a setup takes it:** not settled. Either it never does, Moonshine holding the pads back until a daemon has taken them or is known not to be there, or it does briefly and sees the pad leave and the virtual pad come. The spikes are to show what holding back costs an application's start.
- **Where the spikes live:** in this repository, the fork a flake input pinned to a spike's branch, checked in NixOS virtual machines as the rest is.

## Decisions

Each is the draft's, for the maintainer to keep or strike. Those the answers above settle say so.

1. **The daemon stays a user service on the host,** one for each user that streams (settled). A daemon inside the sandbox would be out of the desk clients' reach, without uhid and without udev. A system service would still make its virtual pad outside the sandbox, and would need a gateway for each user's profiles as TisVlay has.
2. **The hiding service's rule of who is served doesn't change, and it hides no stream pad.** An exception for a group would loosen H-1, H-3, 2H-5 and 3H-2 for every member of it, its markers would hide whatever next has a stream pad's address, and it serves nobody without a session in front, which a stream user may never have. It goes on hiding desk pads, a mixed setup's among them.
3. **Moonshine, in the fork, keeps a session's client pads out of its sandbox when a setup has them.** Nothing is hidden, nothing re-bound, and the application never has the pad first. How Moonshine learns that a setup has them is what the two spikes differ in.
4. **Two ways are spiked, and one is chosen by what the spikes show** (settled). They are under [The spikes](#the-spikes). Neither is built on before both have run.
5. **Whatever is chosen, one stream user's daemon can't open another's pads** (settled). A way that leaves this to each daemon's manners is not chosen.
6. **The daemon knows its own virtual pads by what it made, not by `phys`.** It remembers each one's device path as it is announced. `is_own_output` keeps the `ctrlassist/virtual/` and `02:ca:55:` tests for a pad left by a daemon that died. Either spike needs this: one changes the `phys`, the other may have Moonshine set it.
7. **A managed profile doesn't start for a pad that can't be opened.** `ready()` probes, and a pad listed and refused says so in its state. Another user's stream pads will be listed by every daemon and opened by one.
8. **A setup's virtual pad goes into a stream when any of its pads is that stream's** (settled). Pads of two streams in one setup can't happen for one user, who has one stream.
9. **What is known of Moonshine is kept in one place** in the device crate. Moonshine has changed its addresses and its rule within one release.
10. **Not in this plan:** someone at the desk managing another user's stream; a way to change a setup from the stream; one Moonshine instance with several clients; a daemon in the sandbox; the blacklist entry that Steam writes back, which is a fix of its own.

## The spikes

Both run in one harness: a NixOS virtual machine with two users who each have a Moonshine instance from the fork, on ports of their own, and a CtrlAssist daemon started by lingering; one of them also has a graphical session. Client pads are made with the fork's `pad-test` and applications run with its `moonshine-sandbox-test`, so no Moonlight client is needed. Before either spike, the harness is run against the fork's unchanged `main` and must show what was found: the daemon refused the pads, and no virtual pad in the sandbox.

**Both spikes carry these changes in the fork:** a session name of the instance's own (the user's ID), in the tag, the CUSE device's name and the pads' addresses; and no mounting of a session's client pads while a setup has them.

**A. By the tag.** Moonshine goes on deciding by `phys`.

- The fork's rule gives a pad to the user its tag names, in place of the group, so the owner's daemon opens it with no grant and nobody else's does.
- An application's option keeps the client pads out of its sandbox. It is set in Moonshine's configuration, so Moonshine doesn't know whether a daemon is there.
- The daemon makes a sink with the tag of its sources' session as `phys`, or HID `phys` for the uhid identities, through the host's own `/dev/uinput` and `/dev/uhid`. Moonshine mounts it by the tag.
- To be answered: whether a rule can take an owner from a tag safely; what a user gains by making a device with another user's tag, which the rule would give to that user and Moonshine mount in their stream; and how, with no word from the daemon, Moonshine could know to mount the client pads when no setup has them, which the maintainer asked for. An option set in its configuration leaves such a stream with no pad at all, and waiting a while for a setup is a timeout.

**B. By a hand-off.** Moonshine serves a socket in its user's runtime directory, which only that user can reach.

- A daemon that connects is passed each client pad's open descriptors as the pad arrives, its event nodes and its raw node, and from then Moonshine keeps those pads out of the sandbox. The pads stay closed to everyone on the host, the user included.
- The daemon names the virtual pad it made, by a descriptor on it, and Moonshine mounts that device. No tag is relied on.
- When the daemon goes, Moonshine mounts the client pads again, so a stream is never left without a pad.
- To be answered: how the daemon takes a pad it didn't open by path, its book listing pads from udev today; whether Moonshine can hold an application's start until the daemon has answered, or the application sees the pad first; whether the raw node passed this way is enough for the daemon's DualSense and Steam Controller reads without the hiding service's `raw`.

**What each is judged by,** in this order: two users kept apart by permissions; the four identities found and usable by an SDL reader in the sandbox; a stream with no setup on its pads, or whose daemon stops or is killed, having the client pads; whether an application can be kept from ever having a client pad that a setup then takes, and what that costs its start; the desk user changing a running setup on their own stream's pads; how much of each side changes; and what of it Moonshine could plausibly be offered.

## Steps

One commit each, tests in the same commit. Steps 1 to 4 are the spikes and change nothing shipped.

1. **The harness.** The fork as a flake input, `spikes/moonshine/`, the VM with its two users, and the run against the fork's `main` that shows the failure.
2. **Spike A,** on a branch of the fork and under `spikes/moonshine/a/`, with its answers written into this plan.
3. **Spike B,** the same under `b/`.
4. **The choice,** recorded under Decisions with what each spike showed. The other's code is deleted, and this plan's later steps are rewritten for the one kept.
5. **A pad that can't be opened starts nothing.** `ready()` probes; the pad's state says it is refused; the window's and the terminal's pad lines show it. Checked in the device VM check, where a node's owner can be set.
6. **Own virtual pads by what was made.** The book remembers announced device paths; `is_own_output` asks it first. Checked by tests in the book and against a fake pad made with another `phys`.
7. **A pad's stream,** read and published with the pad, by the way chosen.
8. **A sink delivered into its sources' stream,** for the four identities, a mixed setup's too. Checked against the kernel's drivers for the uhid identities and uinput for the others.
9. **The harness kept as a VM check,** against a pinned commit of the fork until Moonshine has the changes.
10. **Packaging and the book:** the NixOS module's part, the packaging notes, and a page on streaming with Moonshine that says which Moonshine is needed.
11. **Offered to Moonshine,** from the fork, as an issue first: what was found, the changes, and the VM check that shows them.

## On hardware

All owed, on the maintainer's desktop with Moonlight clients, on the fork.

| What | Expected |
|---|---|
| One stream pad, each of the four identities in turn | Steam in the stream lists the virtual pad and no client pad; a game is played with it; for the DualSense, motion and the touchpad reach a game |
| Two stream pads merged | As the maintainer played before 0.20 |
| A stream pad and a desk pad in one setup | The virtual pad is in the stream; the desk pad is hidden from the desktop |
| A profile changed from the window while its setup runs on stream pads | The change is felt in the stream without the setup stopping |
| The desktop while a stream's setup runs | The setup's virtual pad is not in `evtest` as the seat user |
| A second user streaming at the same time | Neither user's daemon lists the other's pads as its own nor can open them; each stream has its own virtual pad alone |
| The client's pad unplugged and back | The setup holds, then takes it back; the virtual pad stays |
| The daemon stopped mid-stream | The client pads are in the stream again |
| A profile of desk pads beside it | Unchanged: hidden by the service, the virtual pad on the seat |

## For review

- **Two instances need more of Moonshine than a name:** ports of their own, and whatever else two of its services share on one machine. Not yet read. If it is much, the harness shows it first.
- **Spike A may not be able to meet decision 5.** A tag is whatever its maker writes. If a rule can't give ownership by it without letting one user plant a device in another's stream, A fails on the first thing it is judged by, and B stands alone.
- **Spike B is the larger change to offer Moonshine,** and puts a second way of finding pads in the daemon. It is also the only one in which Moonshine knows a daemon is there, which the start of an application and the daemon's end both want.
- **Nothing here gets the maintainer's own machine playing on Moonshine 0.22.0.** That is a matter for that machine's configuration, or for running the fork there once a spike works.
- **The Steam Controller identity in a stream** is the least known: Moonshine's own handling of that pad is in the one commit after 0.22.0, and its hidraw node is what Steam reads.

## Deviations

None yet.
