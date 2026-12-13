# Pads of a Moonshine stream

## State

- **Status:** steps 1 to 14 are done but for review, on 2026-12-13, step 6 struck. The daemon's part is in the crates on this branch: a pad closed to the user, what is known of Moonshine, the stream protocol and its socket, handed nodes, the answers, and a seat changing hands. Moonshine's part is the fork's branch `remapper`, three commits on Moonshine's `main`. Nothing has run with a GPU, a Moonlight client or Steam. No issue is open, here or at Moonshine.
- **Next action:** step 15, on hardware: the maintainer's machine, with the fork and this branch. The maintainer's review of everything from step 5 is owed, and is not waited for.
- **Owed on hardware:** everything under [On hardware](#on-hardware). The spikes ran Moonshine's sandbox and pad tools, not its server, a client or Steam.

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

Asked on 2026-12-13, after the spikes:

- **How the daemon reads a stream's pads,** opening them itself as built or being handed their descriptors by Moonshine: not chosen until the hand-off had been spiked too, which it now is.
- **The first pad of a profile of two that starts by itself:** the application has it until the second comes and the setup starts, as built. A client with one pad always has a pad.
- **A pad made with another user's tag:** to be closed, in the fork. Moonshine takes into a sandbox the pads it made itself and what the user's daemon names to it, and nothing for its tag alone.

Asked later the same day, with the hand-off run:

- **How the daemon reads a stream's pads:** still not chosen. The maintainer's concern with the hand-off is the group for each user that streams, on a distribution where users are made apart from what a package installs. What was then looked at and run is under [What the spikes showed](#what-the-spikes-showed).
- **What is made through Moonshine's uinput proxy, still taken by its tag:** to be closed in the fork now, which it is.
- **What next:** a client pad's touchpad, and what a game sends, through the raw node. Both run now.
- **The maintainer's own machine:** its configuration's stopgap is left to the maintainer to switch to and try.

Asked once more that day, with the prior art read and the server's part run:

- **How the daemon reads a stream's pads:** by the hand-off, with the group for a user's Moonshine something a system may have or not. Decisions 11 and 12.
- **How that group comes to be:** a unit before the user's Moonshine, writing a record under `/run/userdb`. Decision 13.
- **A pad taken into a stream for a tag anyone can write,** as stock Moonshine does: folded into what is offered to Moonshine, not reported apart. Decision 14.
- **What next:** this plan's steps rewritten for the choice, and what lost deleted.

## Decisions

Each is the draft's, for the maintainer to keep or strike. Those the answers above settle say so.

1. **The daemon stays a user service on the host,** one for each user that streams (settled). A daemon inside the sandbox would be out of the desk clients' reach, without uhid and without udev. A system service would still make its virtual pad outside the sandbox, and would need a gateway for each user's profiles as TisVlay has.
2. **The hiding service's rule of who is served doesn't change, and it hides no stream pad.** An exception for a group would loosen H-1, H-3, 2H-5 and 3H-2 for every member of it, its markers would hide whatever next has a stream pad's address, and it serves nobody without a session in front, which a stream user may never have. It goes on hiding desk pads, a mixed setup's among them.
3. **Moonshine, in the fork, keeps a session's client pads out of its sandbox when a setup has them.** Nothing is hidden, nothing re-bound, and the application never has the pad first. How Moonshine learns that a setup has them is what the two spikes differ in.
4. **Two ways are spiked, and one is chosen by what the spikes show** (settled, and chosen: see 11). They are under [The spikes](#the-spikes). Neither is built on before both have run.
5. **Whatever is chosen, one stream user's daemon can't open another's pads** (settled). A way that leaves this to each daemon's manners is not chosen.
6. **The daemon knows its own virtual pads by what it made, not by `phys`.** It remembers each one's device path as it is announced. `is_own_output` keeps the `ctrlassist/virtual/` and `02:ca:55:` tests for a pad left by a daemon that died. Either spike needs this: one changes the `phys`, the other may have Moonshine set it.
7. **A managed profile doesn't start for a pad that can't be opened.** `ready()` probes, and a pad listed and refused says so in its state. Another user's stream pads will be listed by every daemon and opened by one.
8. **A setup's virtual pad goes into a stream when any of its pads is that stream's** (settled). Pads of two streams in one setup can't happen for one user, who has one stream.
9. **What is known of Moonshine is kept in one place** in the device crate. Moonshine has changed its addresses and its rule within one release.
10. **Not in this plan:** someone at the desk managing another user's stream; a way to change a setup from the stream; one Moonshine instance with several clients; a daemon in the sandbox; the blacklist entry that Steam writes back, which is a fix of its own.
11. **The daemon reads a stream's pads by a hand-off** (settled, 2026-12-13). Moonshine connects to a socket of the daemon's in the user's runtime directory, asks of each client pad whether a setup has it, and passes the pad's nodes as open descriptors; the daemon names its virtual pad back. A pad nobody answers for, there being no daemon or none that wants it, is the stream's.
12. **A stream's nodes are given by an ACL: to a group of the user's Moonshine where there is one, and to the user where there is not** (settled). The first closes them to the user's own desktop programs as well; the second needs nothing set up and is what a system has until someone adds the group. The daemon is written for both, and neither is the lesser path in its tests.
13. **The group is made by a unit ordered before the user's Moonshine, and numbered by systemd** (settled): a unit of one command with `DynamicUser=yes` and the group's name as its user, which systemd gives a number from the range it keeps for that and serves by its own lookup while the unit stands. No line of a file, no number of ours to choose, nothing of whoever made the user, gone at a restart. The maintainer chose a record under `/run/userdb` and then asked whether anyone picks numbers so; this is the same record with systemd doing the picking, as it does for every service with a dynamic user. The NixOS module and Moonshine's packaging carry the unit; a system without systemd's lookup goes without the group.
14. **Moonshine takes nothing into a sandbox for its tag alone** (settled): the client's pads by its own word, a setup's virtual pad by the daemon's, and what an application made through its uinput proxy by the proxy's. That stock Moonshine takes a pad by a tag any user can write goes into what is offered to Moonshine as a reason for the change, not as a report of its own.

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

## What the spikes showed

The checks named below as `tag`, `claim` and `gaps` went with the choice, step 4: they are in this branch's history at `fbe8288`, and what they alone showed is in `handoff` now.

Run on 2026-12-13 in the harness, [`packaging/nix/moonshine`](../../packaging/nix/moonshine/README.md), which was `spikes/moonshine` then, against the fork's branches `spike/tag` (`a5d116a`), `spike/claim` (`b9483d7`), which is the first with more on it, and `spike/acl`, which is the second with more again. All of it is of Moonshine's sandbox and pad tools and two daemons in one virtual machine: no Moonlight client, no GPU, and not Moonshine's server. The choice between the two is the maintainer's and is not made here.

**The two turned out not to be alternatives.** Once a stream's devices are their user's own, that user's daemon opens the pads by their paths as it opens any, so nothing has to be handed over, and spike B passes no descriptors. What is left of it is the asking: Moonshine asks the daemon which pads a setup has. B is A with that in place of A's option, and both deliver the virtual pad by the tag.

**What both have, and the checks pass:**

- **A stream's devices are its user's alone.** The fork's tag names the user (`moonshine/<user ID>/<session>/`), as do the uinput stand-in's name and a pad's address, and its udev rule gives every node of a tagged device to that user, mode 0600, in place of the group. alice opens her stream's pads and bob can't, and the same the other way, for the client's pads, the virtual pads and the stand-ins.
- **The daemon reads a stream's pads with no grant and no change to the hiding service.** The service refuses them, as expected, and they are grabbed.
- **A virtual pad with the tag before the daemon's marker in its `phys` is in the stream and nobody else's,** for all four identities. SDL in the stream's sandbox takes each for what it is and reads what the client's pad presses through it: the generic pad and the Xbox one by their event nodes, the DualSense and the Steam Controller by their raw nodes.
- **Two users streaming at once each have their own pads and their own virtual pad,** and neither stream is given a node of the other's.

**Where they differ:**

| Judged by | A, by the tag | B, by a claim |
|---|---|---|
| A stream with no setup on its pads has them | No. With the option set it has no pad at all | Yes |
| A setup stopped | The stream is left with no pad | The stream has its client's pads again |
| The daemon killed mid-stream | The stream is left with no pad | The stream has its pads again at once; when the daemon is back Moonshine connects again by itself, and a profile that starts by itself has its setup and virtual pad back |
| An application never has a client pad a setup then takes | Yes, the pads being always withheld | Yes for a profile that starts by itself: the pad's nodes were held back and never added to the sandbox. A setup started by hand takes pads the application already had |
| What that costs | Nothing | 45 to 60 ms from Moonshine asking to the daemon answering, for each pad, over the runs in the virtual machine. An application's start waits on nothing |
| What Moonshine is told to do | An option in its configuration | The path of a socket in its configuration |

A fails the first thing the maintainer asked of a stream with no setup, and nothing but word from the daemon can mend it. The draft's recommendation is B.

**B's asking, as built.** The daemon listens on `moonshine.sock` beside its own socket, in the user's runtime directory. Moonshine connects as it makes a sandbox, and whenever the socket is made anew. One line is one message: Moonshine says `hello 1 <tag>`, `pad <index> <address>` and `gone <index>`; the daemon answers `claim <index>` or `keep <index>`, and again whenever that changes. A pad is answered for once udev has told the daemon of it, by when a profile that starts by itself has taken it: a setup has the pad, or none does. With no daemon there, or once it has gone, the sandbox has every client pad.

**Found on the way:**

- **udev says a device node owned by an ordinary user is on its way out,** and an ACL does in its place. Every node the rule gave to a user logged `Support for device node ownership by non-system accounts is deprecated and will be removed in the future`, on the systemd the harness has. On the fork's `spike/acl` the rule leaves a session's nodes root's, closed to group and others, and gives the user its tag names each node by an ACL, as the seat's user is given a device. The whole of B's check passes on it, and udev says nothing.
- **A HID device's `phys` holds 63 bytes.** The tag, the daemon's marker and a DualSense's own ending came to 73 with the session name Moonshine's sandbox tool has. The kernel cut it short, the daemon waited for a `phys` that never came, and the start never ended. The checks use a short session name. With the server's own, `moonshine`, the three come to 60 for a process number of three digits and over 63 for one of seven. The marker for a stream has to be shorter, and a `phys` too long has to be refused, not waited for.
- **Every daemon lists every user's stream pads,** and can open only its own. A managed profile that named another user's pad would start and be held: the plan's decision on pads that can't be opened is needed.
- **A two-pad profile can't keep its first pad from the application until the second has come,** unless it claims a pad before it can start, which would leave a client with one pad no pad at all. As built, a pad is claimed when a setup has it.
- **An answer waits on udev telling the daemon of the pad.** Were that never to come, the pad would be held back for good: nothing ends the wait.
- **A stream's pad isn't copied for the DualSense identity,** which is made from the shipped data: only a DualSense on USB is copied, through the hiding service.

**Run since, in the `gaps` check, on the ACL:**

- **A setup of a stream's pad and a desk pad together.** Its virtual pad is in the stream and its user's alone, the desk pad is hidden by the hiding service as any is, and the stream's own pad is taken out of the stream. SDL in the stream reads what is pressed through the virtual pad.
- **A pad another user makes with a stream's tag is taken into that stream.** bob made a pad with alice's tag. The rule gave it to alice, bob himself could not open it, Moonshine added it to alice's stream, and SDL there read the button bob's program pressed. One user can put input into another's stream, and can read nothing of it. Moonshine has this without the fork, for anyone on the machine; the fork's tag only makes it one user's stream that is named.

- **A client pad's motion reaches a virtual DualSense in its stream,** once the daemon opens the pad's raw node itself, which the ACL lets it and the hiding service, refusing the pad, doesn't do for it. The client's pad was turned and the virtual pad's sensors, as the kernel's driver makes them, turned with it; with that opening taken out again, they stayed at rest.

**The hand-off, spiked since, in the `handoff` check, on the fork's `spike/handoff`.** The maintainer asked to see it run before choosing how the daemon reads a stream's pads, and for a pad made with another user's tag to be closed. One spike does both.

- **A stream's pads are closed to everyone on the host, their own user too.** Each user that streams has a group of their own, `moonshine-<user ID>`, which Moonshine's service for that user has and nothing else of the user's does. The rule gives a session's nodes to that group by an ACL, where there is such a group, and to the user where there is not. alice can open neither her stream's pads nor the virtual pad her own setup made, bob can open neither, and the applications in alice's stream, which run with the group, open both.
- **Moonshine hands the daemon each client pad's nodes as open descriptors,** each beside a line naming it, `node <index> <path>`, on the socket the asking already uses. The daemon keeps them by path and takes one where its own opening of that path is refused. A setup runs on pads handed over as it does on pads opened, for the four identities.
- **The pad's raw node is handed over with the rest, and carries both ways.** A client pad's motion reaches a virtual DualSense read from it, and so does its touchpad: the client's pad tapped at three tenths and at seven tenths of the way across, and the virtual pad's touchpad, as the kernel's driver makes it, read 576 and 1343 of 1919. What a game sends goes back down it: a lightbar color set on the virtual DualSense and a rumble played on it both arrived at Moonshine for each of the setup's two client pads, the color as set and the rumble's strong motor at 24672 of 65535.
- **Moonshine takes into a sandbox nothing for its tag alone.** It takes the client's pads it made itself, by its own word of them; the device of any node the daemon names to it, `output <path>`, which is how a setup's virtual pad comes in; and what an application made through its uinput proxy, by the proxy's word of which device that was. A pad bob makes with alice's tag is not in alice's stream, and neither is one he makes with the tag of a pad made through her proxy, `<tag>uinput<N>`, while a pad a program in alice's stream makes through the proxy is in it and closed on the host like the rest. Moonshine as it is takes such a pad: in `baseline`, a program of bob's with none of Moonshine's groups, only the right to make a device through `/dev/uinput`, made a pad with the tag of alice's session, and it was in her stream and open to her applications. Whoever may make an input device can do it, which is a user at a seat where Steam's rules are installed, or one in the group Moonshine's notes name for streaming with nobody logged in; not every user of the machine.
- **Everything B's check shows, this one shows too:** a stream with no setup has its pads; a setup takes them out and gives them back; a profile that starts by itself has a pad before the application does; two users at once each have their own alone; and a daemon killed leaves the stream its pads, is handed them again when it is back, and its setup runs again.
- **A setup of a stream's pad and a desk pad together** runs under the hand-off as it did under the claim: its virtual pad in the stream and closed as the stream's own pads are, the desk pad hidden by the hiding service, and the client's other pad left to the stream.

What it costs beside B: a group for each user that streams, for which see below; about 150 lines more in the daemon, a table of what was handed over and the reading of descriptors off the socket, and as many in Moonshine; and a second way for the daemon to come by a pad, where it has one. What it buys: a user's own desktop programs, Steam at the desk among them, can open nothing of that user's stream, and the daemon needs nothing granted to its user.

Left open in it: the daemon names its virtual pad by a path, which Moonshine takes on trust from a socket only its own user reaches. And the harness's pads for this check are made by the stream's own process, as the server makes a client's, where the other checks' are made by a tool beside it.

**A daemon that came back was once not found again.** With three checks running at once, `claim`'s stream never connected to a daemon restarted after being killed, and waited for good. The daemon bound its socket in place, where it appears a moment before it listens; Moonshine connects on seeing it appear, was refused, and nothing asks twice. The daemon now binds beside the place and moves the socket in once it listens, and both checks pass. Seen once; the fix is by the reading of it, the failure not made to happen again on purpose.

**The group, where users are made apart from what a package installs.** The maintainer's concern. What was found:

- **Moonshine's own packaging already has a step for each user, run as root.** Its service is a system template, `moonshine@<user>.service`, with the one group `moonshine` every instance shares, and its installer enables that instance, turns lingering on and offers the `input` group, user by user (`dist/moonshine@.service`, `dist/moonshine-install.sh`). A group for the user is one more line of that step. Read.
- **The service can't make its own group as it starts.** systemd settles a unit's groups before it runs anything of it, a command marked to run as root included: a transient unit with the group in `SupplementaryGroups=` and a `groupadd` before its start failed at `216/GROUP`. A number in place of a name fails the same way where no group has it. Run.
- **A unit ordered before it can.** A template of one command, required by the service's and before it, made the group, and the service started with it while the user's own login had no such group. So the group needs nothing of whoever makes the user: it is made the first time that user's Moonshine starts. Such a pair names the group by the user's name, which is all a template has, where the fork's rule looks for `moonshine-<user ID>`; the rule's helper would turn the one into the other. Run for the pair of units; not built into the fork's `dist`.
- **Without the group nothing breaks.** The rule's helper gives a session's nodes to the group where there is one and to the user where there is not, and the same script passes both ways, as `handoff` and as `handoff-plain`: with no group a stream's pads are their user's and all else holds, the forged pads left out among it. The daemon then opens them itself, a handed descriptor being what it takes where its own opening is refused; which of the two it read from is by the code, not told apart in the check. The hand-off is then the claim with one thing more, which a system has or hasn't: with the group, a user's own desktop programs are kept out of that user's stream.
- **The group can be a record and no line of a file.** systemd serves a group written as a JSON record under `/run/userdb` through the same lookup as any other (`nss-systemd(8)`). A record made that way, in no file of groups, was taken by a service's `SupplementaryGroups=` and by `setfacl`. So the unit before Moonshine's can make the group without `groupadd` and without touching `/etc/group`, and it goes at a restart. It needs systemd's lookup in the system's `nsswitch.conf`, which a distribution with systemd has by default and a minimal one may not, and a group number nothing else has. Run.
- **systemd can number the group itself.** Asked which number such a record should have, the maintainer asked whether anyone does this. systemd does, for every service with `DynamicUser=yes`: it gives the service's user and a group of the same name a number from the range it keeps for them, 61184 to 65519, and serves both by its own lookup for as long as the unit stands. A template of one command with a dynamic user named for the group, required by the service's and before it, gave the group 62843; the service started with it, `setfacl` took it, and the user's own login had no such group. This is decision 13's way, in place of a record written by hand. Run.
- **What others do, read from their sources and from nixpkgs, not run.** Nobody was found giving a device to one instance of a service for one user. Moonshine as released gives a stream's nodes to the one group `moonshine`, which keeps the desk off them and not one user's stream off another's. Sunshine and Steam's rules give pads to whoever is at the seat (`uaccess`), Sunshine's to the group `input` as well, and Wolf to `input` with a seat nobody sits at, its streams kept apart by containers. InputPlumber and Handheld Daemon run as root and close what they hide to everyone, mode 000, as the hiding service here does. logind opens a device as root and hands the session its descriptor (`TakeDevice`), which is what the hand-off is. In nixpkgs no module makes a group for each user or runs a template as `User=%i`; an ACL to a group set from a udev rule by `setfacl` is there twice, for scanners (`services/hardware/sane.nix`, whose user "does not have a real logind seat, so `uaccess` is not enough") and for a metrics exporter. A seat of the stream's own would not do it: logind's ACL is to the user of the seat's session, so the same user's desktop programs have it too.
- **What the group is worth is less than it looks.** Programs of the same user can already reach into one another, by `ptrace` or through `/proc/<pid>/fd`, unless the system or the service forbids it. The group keeps a user's desktop programs from opening that user's stream pads by accident, Steam at the desk finding them among them, which is what was wanted of it; it is not a wall against that user.

**The server's own part, in the `server` check.** The maintainer asked for Moonshine's server in the machine next. A session wants a GPU that encodes video and a client that speaks Moonlight's protocol, and the machine has neither, so the fork has a tool, `moonshine-session-test`, that runs what of a session needs neither by the server's own code: it reads the server's configuration file, launches an application of it as a session does, under the session name the server uses, and gives the server's own input handler a client's controller messages byte for byte, told what to send line by line.

- **The server's configuration turns the asking on:** `remapper = "<socket>"` under `[sandbox]`, with nothing built for it beyond the field. The application's sandbox connected to alice's daemon.
- **A controller the client says has arrived is in the stream,** made by the server's own code, closed on the host by the group, and SDL in the stream took its button. The answer for it, no setup wanting it, came within ten milliseconds, in each run.
- **A setup on the client's two controllers took both out and put its virtual pad in, for each of the four identities,** under the session name `moonshine`, which with the user's number in the tag and the daemon's marker still fits a HID device's 63 bytes. A lightbar color set on the virtual DualSense came back as what the server would send the client, for both controllers.
- **A controller the client says has gone** left the daemon's list.

What the tool leaves out is the session's compositor, video and sound, the client's messages coming off the network, and the server's own run from its service. It is the fork's code and not Moonshine's as released.

**Not run, and still owed:**

- With the hand-off: the settings window's live view of a pad the daemon was handed.
- Moonshine's server with a GPU, a Moonlight client and Steam: its compositor, its video and sound, the client's messages off the network, and Steam as the application.
- A DualSense's trigger effects and player lights, and anything a game sends an identity other than the DualSense. The lightbar and one rumble were sent, by the kernel's own files and `fftest`, not by a game.
- Whether the desktop's compositor leaves a stream's devices alone, the fork's rule setting `LIBINPUT_IGNORE_DEVICE` on all of them.

## Steps

One commit each, tests in the same commit. Steps 1 to 4 were the spikes and changed nothing shipped. From step 5 the spike's code is replaced, not kept: it was written to find out, with no tests of its own beside the checks, and what of it stands in the crates until then is behind nothing a release has.

1. **The harness.** Done.
2. **Spike A.** Done, and deleted with the choice.
3. **Spike B,** and after it the ACL, the hand-off and the server's part. Done.
4. **The choice.** Done on 2026-12-13: the hand-off, decisions 11 to 14. The checks of what lost, `tag`, `claim` and `gaps`, are deleted, what they alone showed being in `handoff` now; they are in this branch's history at `fbe8288`. The fork's branches for them are left where they are and no longer built.
5. **A pad that can't be opened starts nothing.** Done but for review. Whether a pad is closed to the user is asked as a profile would start; the pad's state says it is closed; the window's and the terminal's pad lines show it. Every daemon lists every user's stream pads and can open only its own, so this comes first. Checked in the device VM check, where a node's access can be set.
6. **Own virtual pads by what was made.** Struck, by the maintainer on 2026-12-13: with the hand-off the daemon still writes its own marker into each virtual pad's `phys`, after the stream's tag where there is one, and step 7 reads it there and nowhere else in the string. Nothing is left that needs the book to remember what it made.
7. **What is known of Moonshine, in one place in the device crate:** Done but for review, as `ctrlassist_device::moonshine`. the tag and what it is made of, a client pad's address, which stream a pad is of, and the tag a setup's virtual pad carries so that the fork's rule closes it as it does the stream's own. In place of the spike's thread-local and its marker. Unit tests on the parsing; nothing of the daemon changes yet.
8. **The stream socket, written down and then served.** Done but for review. The protocol's messages (`hello`, `pad`, `gone`, `node` with a descriptor, and back `claim`, `keep`, `output`, `unsupported`), each a JSON object on a line as the maintainer chose over the spike's words, with its version, as `ctrlassist_protocol::stream` and in a page of the book's reference; then the daemon's listener in place of `streams.rs`, bound beside its place and moved in, one task a connection, nothing blocking the reactor, a line it doesn't know refused and logged. Unit tests against a socket pair; no stream yet answers differently than the spike's did.
9. **A handed pad is a pad.** Done but for review: the book keeps what was handed, and the work that opens a pad is given it with the pad, in place of the spike's table. The book takes a stream's descriptors as it takes a path it opened, the raw node with the rest, and drops them when the stream says the pad has gone or closes; a setup reads a pad it was handed or one it opened without knowing which. In place of the spike's table. Checked by the reactor's tests with a fake stream, and by `handoff` and `handoff-plain`.
10. **A setup answers for its pads and names its virtual pad.** Done but for review. A pad the book will never have is answered `keep` for, told by the nodes handed over; what is left, a daemon that never answers, is [a concern](../concerns/stream-pad-unanswered.md) for the fork's step to close. `claim` when a setup has the pad or a profile that starts by itself wants it, `keep` when none does, and again when that changes; `output` when the virtual pad is announced. The first pad of a profile of two that starts by itself is kept, as decided. Checked by the reactor's tests, and by the checks for the four identities, the mixed setup, motion, the touchpad and what a game sends.
11. **A seat changing hands is heard.** Done but for review. The daemon hears its user's session come to the front of a seat or leave it, from logind, and asks again of every connected pad whether it is closed to the user, so that a profile waiting for a pad is prompted by the login that opens it. A daemon started by lingering, as a user who streams has, is the one this meets. Checked in the daemon's VM check, where a seat can be switched. The concern it closes is gone with it.
12. **The fork, made fit to offer.** Done but for review, as the fork's branch `remapper`: the isolation and the forged tag closed, then the remapper with its bounded wait, then the tool, each commit passing Moonshine's own format check, lints and tests. One branch from Moonshine's `main` in place of the spikes': the tag with the user in it; the rule and its helper giving a session's nodes by an ACL to the user's group where there is one and to the user where not; the unit before `moonshine@<user>` that has systemd make the group, by a dynamic user of its name; the socket's client with the hand-off; nothing taken into a sandbox for its tag alone; and `remapper` in the configuration. The option that withholds client pads, which was spike A's, goes. Moonshine's own tests and lints pass, and its `moonshine-session-test` stays as the check's way in.
13. **The harness kept as a VM check,** done but for review, as `packaging/nix/moonshine` and `just vm-moonshine <check>`, by hand and not in CI as the maintainer chose: `baseline`, `handoff`, `handoff-plain` and `server`, against a pinned commit of the fork until Moonshine has the changes, moved out of `spikes/` to where the other VM checks are.
14. **Packaging and the book:** done but for review. Nothing of CtrlAssist's packaging changes: the fork's own module and packages bring the group's unit. The packaging notes say so, and the book has a page, Streaming with Moonshine. As planned: the NixOS module's part, which is the group's unit where Moonshine's module doesn't bring it; the packaging notes; and a page on streaming with Moonshine that says which Moonshine is needed and what the group adds.
15. **On hardware,** everything under [On hardware](#on-hardware), on the maintainer's desktop with the fork from step 12.
16. **Offered to Moonshine,** from the fork, as a write-up first: what was found, a pad taken into a stream for a tag anyone can write among it as one of the reasons and not a report of its own; the changes; and the VM check that shows them. Drafted here for the maintainer, who posts it.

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
- **Spike A could not meet decision 5,** as feared, and is gone. A tag is whatever its maker writes. If a rule can't give ownership by it without letting one user plant a device in another's stream, A fails on the first thing it is judged by, and B stands alone.
- **What was chosen is the larger change to offer Moonshine,** and puts a second way of finding pads in the daemon. It is also the only one in which Moonshine knows a daemon is there, which the start of an application and the daemon's end both want.
- **Nothing here gets the maintainer's own machine playing on Moonshine 0.22.0.** That is a matter for that machine's configuration, or for running the fork there once a spike works.
- **The Steam Controller identity in a stream** is the least known: Moonshine's own handling of that pad is in the one commit after 0.22.0, and its hidraw node is what Steam reads.

## Deviations

- **Spike B passes no descriptors.** The plan had Moonshine hand each client pad's open descriptors to the daemon over a socket, and the daemon name its virtual pad by a descriptor. With a stream's devices their user's own, which both spikes were given as a start, the daemon opens the pads itself and the tag delivers the virtual pad, so B was built as the asking alone, on top of A. A hand-off of descriptors, which also keeps a stream's pads closed to their user's own desktop programs, was spiked afterwards at the maintainer's asking: see [What the spikes showed](#what-the-spikes-showed).
- **The socket is the daemon's, and Moonshine connects to it,** where the plan had Moonshine serve it. Moonshine then knows at once whether a daemon is there, by whether it can connect, and waits on nothing where none is.
- **The spikes' code in CtrlAssist is in the crates,** not under `spikes/moonshine/a` and `b`: a daemon is one binary, and the spike is in what it does with a stream's pads. It is on this branch alone and marked as a spike where it is. `spikes/moonshine` holds the harness and the checks.
- **The harness is a flake of its own,** `spikes/moonshine/flake.nix`, so the workspace's lock doesn't carry the fork. Its `fast.nix` runs a check from what cargo built in the two working trees, under `--impure`, for working on a spike: a change then costs about a minute, where both projects built from nothing cost ten or more.
- **The maintainer's answers of the night of 2026-12-12,** before the spikes: to go through both spikes and stop; to leave the choice to the maintainer; and for the spikes to keep an application from ever having a client pad a setup then takes, and to measure what that costs.
- **What was chosen is neither spike as planned.** The plan had the choice between A and B. B was built as a claim with no descriptors, then the hand-off was spiked on it at the maintainer's asking, and the choice is that third thing, with the access to a stream's nodes left to what the system has. The losing checks were deleted and not the losing code alone: the daemon's spike code is shared by the claim and the hand-off, and it goes step by step from step 5.
- **The fork's branches of what lost are left on the fork,** `spike/tag`, `spike/claim` and `spike/acl`, and no longer built here. Deleting a pushed branch is the maintainer's to do.
- **Step 5 asks and doesn't open, and is checked in the daemon's VM check.** The plan had `ready()` probe a pad. Opening an event node can wait on whoever makes the pad, for up to 30 seconds, so the node's mode and ACL are asked instead, which sees what a rule or a seat does and not what a security module might. The plan named the device VM check, which runs no daemon; the daemon's has the profiles and the rules. What is published is `closed`, not "refused", which the daemon already says of three other things, and the tray's and the window's own reckoning of which profiles could start leaves a closed pad out as the daemon's does.
- **The protocol is JSON, a message a line,** where the spike spoke words. The maintainer chose it on 2026-12-13 for what it leaves room to add; the role keeps the name `remapper` in Moonshine's configuration; and whether Moonshine should look for the socket at a known place with nothing configured is left to ask Moonshine's maintainer. The fork's `spike/handoff` speaks it too, and the checks pass on it.
- **A pad never answered for is answered for from both sides,** as the maintainer chose on 2026-12-13 over leaving [the concern](../concerns/stream-pad-unanswered.md): the daemon answers `keep` for a pad it was asked about and sets aside or doesn't take for a pad, which is a step of its own before the fork's; and Moonshine, in the fork's step, gives a pad to the game when no answer has come in a short while, so that it depends on no remapper's answering. The fork's branch is to be `remapper`, in a few commits a reviewer can take one at a time, with the tools that test it offered along with it.
- **The fork's group is not optional where the fork's unit is installed.** Decision 12 has the group something a system may have or not, and the rule's helper does fall back to the user. But `moonshine@.service` as the fork ships it requires `moonshine-group@.service` and runs with its group, so on a system whose systemd can't make a dynamic user, Moonshine's service doesn't start until both lines are taken out. Whether to ship it so, or as a drop-in a packager adds, is a question for Moonshine's maintainer.
- **Moonshine's wait for an answer is half a second,** the fork's own choice of a number: answers were measured at ten milliseconds at most. A pad given to the game for want of an answer is taken out again if the remapper claims it later. Checked with a socket that takes a connection and says nothing.
- **The checks build the fork's `remapper`,** all four passing on it from clean builds.
- **The maintainer's answers on the fork, 2026-12-13:** the group's unit stays required by Moonshine's service as the fork ships it, the question left for Moonshine's maintainer; `spike/handoff` is archived as the fork's fourth closed pull request and deleted; the VM checks, once moved, are run by hand and not in CI until Moonshine has the changes; and the maintainer's machine gets its stopgap committed, then the fork and this branch laid over it uncommitted for the maintainer to switch to.
- **The maintainer's machine is made ready for step 15 and not switched.** Its configuration, uncommitted on a branch of its own over the committed stopgap, takes the fork's `remapper` with the fork's own NixOS module in place of nixpkgs', and this branch of CtrlAssist, with `sandbox.remapper` set to the daemon's socket. The system builds. Switching to it and everything under [On hardware](#on-hardware) are the maintainer's.
- **On hardware, the first try hung at "Starting", for the 63 bytes found earlier and not acted on.** A virtual DualSense for the maintainer's stream had a `phys` of 64 bytes: the daemon's process was numbered in seven digits there, where the virtual machine's had three. The kernel cut it short, and the daemon waited for good on udev's word of a pad at the string it had asked for. A virtual pad's `phys` is now the marker, the process in five digits of base 36 and the pad's number, and one that would still be too long, as after a longer session name than Moonshine's server uses, is refused with why and waited for by nothing.
- **On hardware, a profile started by hand in the middle of a stream changes nothing for Steam,** though everything on the host is as planned. Seen on the maintainer's machine, 2026-12-13, with two client pads and Steam Big Picture already running in the stream: the setup ran, the window's live view followed the client's pads, the client pads' nodes were out of the sandbox, the virtual DualSense's were in it and closed to the user's own programs by the group, and Steam went on with the two client pads and never listed the virtual one. Two things of how Steam's SDL finds pads in a container, read from Steam's own log:
  - **It lists pads from sysfs, which the sandbox has whole, and a pad it has open stays open.** Taking a node out of the sandbox's `/dev` takes nothing from a program that already opened it, and the pad is still in sysfs, so SDL never counts it gone. A client pad a game has can't be taken from it by unmounting.
  - **A pad it finds in sysfs and can't open, it never tries again.** Steam's log has the virtual DualSense found the moment the daemon made it, `couldn't open /dev/hidraw17: No such file or directory`, a tenth of a second before Moonshine mounted that node, and nothing of it after. What prompted the look was Moonshine taking the client pads' nodes out. SDL, with no udev in a container, looks when a `hidraw` node comes or goes in `/dev` and at no other time.
  The virtual machine checks did not see either: their stand-in for a game starts SDL afresh every second. What this means for the design is not settled: a pad changing hands in the middle of a stream has to be a pad unplugged and plugged in again to the game, which for a client's pad only Moonshine can do, and a virtual pad's node has to be in the sandbox before anything prompts SDL to look. A profile that has the pads before the game starts, one that starts by itself or was left running, is expected to work as built, and is what to try next.
