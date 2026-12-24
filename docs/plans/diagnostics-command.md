# The diagnostic bundle from the command line

## State

- **Status:** a draft, for the maintainer's review. Nothing is built.
- **Next action:** the open questions below, then step 1.

## Goal

`ctrlassist diagnostics` prints the [bundle](../diagnostics.md) the settings window's About pane copies, so that a bug report can carry one from a machine where the window doesn't open: an X11 session, a machine reached over SSH, or one with no daemon running. The window is built for Wayland alone, and its button is the only way to the bundle today.

The report that asked for it also shows what the bundle lacks. A person on X11 has a Switch Pro Controller listed as `no access`, with error 13, while Steam and emulators read it. Their node's mode is 0660 and they are in the group `input`, and neither says why: a free pad's node and one the hiding service has hidden both have that mode. What would tell is the node's group, whether it has an ACL, which driver made it, and whether the person can read it when the daemon can't. The bundle has none of these, so it gains them.

## What is there now

- **The renderer** is `diagnostic.rs` in `ctrlassist-gui-app`: `Inputs` in, text out, with no Slint in it. Its one tie to that crate is `CTRLASSIST_BUILD_TARGET`, which the crate's build script sets.
- **The parts** are read off the About pane's rows. `says` is the row's chip, which goes through gettext, so in a translated window the bundle would hold translated words.
- **The rest** is the SDK's mirror (`daemon_state`, `list_pads`, `list_setups`, `list_profiles`), which the command already waits for in `pads::hydrated`, without starting a daemon.
- **A pad's `closed`** is the daemon's own answer, from `accessat` on the event node (`closed_to_us` in `setups.rs`), which opens nothing. It is published only of a pad that is free and shown.
- **The connected pads' nodes** come from `ctrlassist_device::connected()`, which reads udev and opens nothing.

## Decisions

- **A verb of its own, `ctrlassist diagnostics`,** named as the window's button is. It prints JSON to stdout and has no `--json`, there being no other form. To a file or a clipboard is the shell's work.
- **It always prints a bundle.** With no daemon, or one of an incompatible release, `daemon` is null, `daemon_problem` says why in one fixed word (`unreachable`, `no-token`, `incompatible`), and the machine and the nodes are there all the same. It exits 0: a report was asked for and made. The words are fixed because the errors' own text names the socket, a path under `/run/user/<uid>`, which the bundle leaves out.
- **It doesn't start a daemon,** as `status` and `pads` don't: that one isn't running may be the bug.
- **The renderer moves to a crate, `ctrlassist-diagnostic`,** which the window and the command both use. The command can't depend on the window's crate, which brings Slint. The daemon's crate would do, since both link it already, but the [runtime crate](../ideas/runtime-crate.md) idea is to have less there that isn't the daemon's. The new crate depends on the SDK and the device crate.
- **The nodes are read by the client, not published by the daemon.** No payload changes, they are there with no daemon, and the two answers can be compared: a node the client can read and the daemon calls `closed` is a daemon running with groups from before the person was added to one.
- **Nothing is opened to find out.** Access is asked with `accessat`, as the daemon asks it. Opening a Steam Controller's raw node would take its joystick from games, so raw nodes aren't touched.
- **Schema 2, with no trace of 1.** `window` becomes `made_by`, with a `client` of `gui` or `cli`. `parts.<name>.says` goes, and a fixed `state` word takes its place.

## The new section

One entry per connected pad's event node, CtrlAssist's own virtual pads left out:

```json
"nodes": [
  {
    "pad": "address:0a:1b:2c:xx:xx:xx#1",
    "node": "/dev/input/event21",
    "driver": "nintendo",
    "mode": "0660",
    "owner": "root",
    "group": "input",
    "acl": true,
    "readable": false,
    "writable": false
  }
]
```

| Field | Why |
|---|---|
| `pad` | the id `pads` has it by, masked with the rest of the text, so the two sections can be matched |
| `driver` | the kernel driver of the device above it: `nintendo` or `hid-generic` changes what the pad reports |
| `group` | `input` is a stock node; `ctrlassist-hider` is one the hiding service's rule has hidden |
| `acl` | whether it has an ACL, which is how the person at the seat is given it. With one, the mode's middle digit is the ACL's mask and not the group's access |
| `readable`, `writable` | this client's own access, to set beside the pad's `closed` |

An owner or a group is named only if it is a system one, with an id under 1000, and is `other` otherwise: a person's own group usually has their name. A pad the daemon calls connected and that has no entry has no node now, as one that is `away` has none.

## Steps

1. **The crate.** `diagnostic.rs` and its tests move to `crates/ctrlassist-diagnostic`, with the build target's line of the build script. The window calls it, and its bundle is unchanged. Verified by the tests that moved and the window's `about_pane` tests.
2. **Schema 2.** `made_by`, `state` for `says`, and `daemon_problem`. The window gives a part's state from its health and not from its chip. [diagnostics.md](../diagnostics.md) follows in the same commit. Tests: each state's word, and that no text of a chip gets in.
3. **The nodes.** The section above, read in the new crate. Tests: a made-up node's rendering, an owner over 1000 as `other`, masking of the pad's id, and, where fake pads can be made, a real node's group and access, and the same after its mode is taken away.
4. **The command.** The verb in `ctrlassist-cli`, with the tray's release from the SDK's `TrayClient`. Tests against a live daemon and against no daemon, the second checking that none was started and that no path is in the text. `just docs-gen` for the reference.
5. **Where people are sent.** The issue form's Diagnostics field, the troubleshooting page and the command line page name the command, first for anyone the window doesn't open for. The architecture's crates table and the project's structure list gain the crate. The plan is retired in the PR's last commit.

On hardware: one run on X11 with a pad connected, and one with a pad hidden by the hiding service, to see `ctrlassist-hider` there.

## Not in it

- **The logs.** They can hold what the masks don't know of, and the form has a field for them with a warning.
- **A key in the terminal interface.** Copying from a terminal goes by an escape sequence (OSC 52) that not every terminal takes; the command serves the same person. It can be an idea doc once this is used.
- **The cause of the report above.** This makes it visible; the fix is its own change.

## Open questions

1. **The window's part, from the command.** The command can't see whether a window is open. Proposed: `parts.gui` is null from the command, meaning not looked for, and not a run of `ctrlassist-gui --version`.
2. **Raw nodes.** Proposed: event nodes only. Adding the pad's `hidraw` node's mode and group, still unopened, would show what Steam's rules opened and whether a PlayStation pad is wholly hidden, at the cost of a second walk of sysfs.

## Deviations

None yet.
