# One diagnostic bundle for every client

## State

- **Status:** planned, its questions answered by the maintainer on 2026-12-23, and brought up on 2026-12-24 to the client presence change ([#147](https://github.com/CtrlAssist/CtrlAssist/pull/147)) and the SDK's renaming ([#149](https://github.com/CtrlAssist/CtrlAssist/pull/149)), both merged to `main` and `main` merged into this branch. All five steps are built: the renderer is the crate `ctrlassist-diagnostic`, which the window calls with its bundle unchanged; and the daemon serves its host report by the `host` rpc, read by `ctrlassist_daemon::host::read`, which a client calls of itself. The bundle is schema 2, gathered by `Inputs::collect`, and the window's button copies it when it is done; `ctrlassist diagnostics` prints it, with or without a daemon. Open as draft [#150](https://github.com/CtrlAssist/CtrlAssist/pull/150).
- **Next action:** the two runs on hardware that the plan owes, which are the maintainer's: one on X11 with a pad connected, and the window's button. A pad hidden by the hiding service was seen on 2026-12-24, on Wayland: its event node and its raw node both in the group `ctrlassist-hider`, with no ACL, closed to the client. Then the pull request marked ready, CI's verdict on the tests that make pads, and this plan retired.

## Goal

`ctrlassist diagnostics` prints the [bundle](../diagnostics.md) the settings window's About pane copies, so that a bug report can carry one from a machine where the window doesn't open: an X11 session, a machine reached over SSH, or one with no daemon running. The window is built for Wayland alone, and its button is the only way to the bundle today.

It is made so that each client after that has it for a call: the terminal interface, which is to reach the window's features, and a web interface, thought of for a browser such as the Steam overlay's.

The report that asked for it also shows what the bundle lacks. A person on X11 has a Switch Pro Controller listed as `no access`, with error 13, while Steam and emulators read it. Their node's mode is 0660 and they are in the group `input`, and neither says why: a free pad's node and one the hiding service has hidden both have that mode. What would tell is the node's group, whether it has an ACL, which driver made it, and whether the person can read it when the daemon can't. The bundle has none of these, so it gains them.

## What is there now

- **The renderer** is `diagnostic.rs` in `ctrlassist-gui-app`: `Inputs` in, text out, with no Slint in it. Its one tie to that crate is `CTRLASSIST_BUILD_TARGET`, which the crate's build script sets.
- **The parts** are read off the About pane's rows. `says` is the row's chip, which goes through gettext, so in a translated window the bundle would hold translated words.
- **The rest** is the SDK's mirror (`daemon_state`, `list_pads`, `list_setups`, `list_profiles`), which the command already waits for in `pads::hydrated`, without starting a daemon.
- **The clients connected** are `DaemonClient::list_clients`, since the presence change: each one's kind, instance and version, whole at once for a command's client. `ctrlassist status` already prints them.
- **A pad's `closed`** is the daemon's own answer, from `accessat` on the event node (`closed_to_us` in `setups.rs`), which opens nothing. It is published only of a pad that is free and shown.
- **The connected pads' nodes** come from `ctrlassist_device::connected()`, which reads udev and opens nothing.

## Decisions

- **A verb of its own, `ctrlassist diagnostics`,** named as the window's button is. It prints JSON to stdout and has no `--json`, there being no other form. To a file or a clipboard is the shell's work.
- **It always prints a bundle.** With no daemon, or one of an incompatible version, `daemon` is null, `daemon_problem` says why in one fixed word (`unreachable`, `no-token`, `incompatible`), and the machine and the nodes are there all the same. It exits 0: a report was asked for and made. The words are fixed because the errors' own text names the socket, a path under `/run/user/<uid>`, which the bundle leaves out.
- **It doesn't start a daemon,** as `status` and `pads` don't: that one isn't running may be the bug.
- **Each side says what only it can, and one library puts it together.** Three parts, so that no client has logic of its own:

  | Part | Holds | Where |
  |---|---|---|
  | The host report | the kernel, the distribution, `uinput` and `uhid`, the process's groups, the user's sessions, the programs that take pads, and each pad's nodes with the access this process has to them | read by one function in `ctrlassist-daemon`'s library; its type is in the protocol |
  | The bundle | the daemon's host report and the client's, the parts, the mirror; the schema; the masking | a new crate, `ctrlassist-diagnostic`, on the SDK and that function |
  | The way out | the clipboard, stdout, a page | each client |

- **The daemon serves its own host report,** by a new read rpc, `ctrlassist/rpc/daemon/host`. It is the daemon that opens the pads and `uinput`, so its access is the one that counts, and a client's is only a guess at it: the client may be in newer groups, another sandbox or another login. It is served on the daemon's own session, as its other rpcs are, and reached over the client's one connection. It is asked for and not published as state, nothing needing it but a report, and read when asked so that which programs run is as of then; nothing announces a program starting. The payload would be the same published, so publishing it later for a client that shows it live is an addition. It is read off the reactor's task, so that a slow `/proc` holds up nothing.
- **The client reads the same report of itself, by the same function.** With no daemon it is all there is, which is when a report is most wanted, so the bundle can't be the daemon's to make. With one, the two are set side by side: a node the client can read and the daemon can't is a daemon with groups from before the person was added to one.
- **The daemon doesn't render the bundle.** Besides there being no bundle without a daemon, the client's version, its session and why it can't reach the daemon are the client's to know.
- **Masking is the library's, once, over the finished text.** The numbers that tell two pads apart hold only within one pass. The host report travels unmasked, over the socket that already carries the pads' ids to the same user.
- **A web interface gets the finished text from its server.** A page can't read a node or reach the socket, so something on the host serves it, and that is the client here: it calls the library as the others do, and the page shows or copies what it is given, already masked. Whether that server is the daemon or a process of its own isn't decided by this. Nothing here needs the library to build for WebAssembly.
- **The reading is in the daemon's library, not the new crate,** so that the daemon doesn't link the client SDK to read its own access. Every client links that library already. Agreed by the maintainer, with the [runtime crate](../ideas/runtime-crate.md) likely next after this, as a plan of its own: this moves with the rest then.
- **The clients in `parts` are those that announce themselves,** read from `DaemonClient::list_clients`: `parts.clients` is that list, so two terminal interfaces, or a window left running from before an upgrade, each show. With no daemon there is nobody to relay them, and it is null; what made the report is in `made_by` either way, a command declaring no token. The daemon and the hiding service stay as they are, with a fixed `state` word each. The window no longer reads the tray's version from its About row for the bundle, nor runs `ctrlassist --version` for it.
- **Nothing is opened to learn of a pad's node.** Access is asked with `accessat`, as `closed_to_us` asks it. Opening a Steam Controller's raw node would take its joystick from games, so raw nodes aren't touched.
- **Schema 2, with no trace of 1,** agreed by the maintainer. `window` becomes `made_by`, with a `client` of `gui` or `cli`. `parts.<name>.says` goes, and a fixed `state` word takes its place; the tray, the window and the command leave `parts` for `parts.clients`. `machine` splits: the desktop and the session's type are the client's and go in `made_by`, and the rest is in `hosts.daemon` and `hosts.client`, the first null with no daemon.

## A pad's node

In each host report, one entry per connected pad's event node, CtrlAssist's own virtual pads left out:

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
| `readable`, `writable` | the access of the process that made this report, the daemon or the client |

A pad's raw nodes are listed the same way under `raw`, unopened: their group and ACL say what Steam's rules opened, and whether a PlayStation pad is wholly hidden.

An owner or a group is named only if it is a system one, with an id under 1000, and is `other` otherwise: a person's own group usually has their name. A pad the daemon calls connected and that has no entry has no node now, as one that is `away` has none.

## The rest of a host report

Asked of the maintainer, 2026-12-23: all of these go in.

- **`groups`:** the system groups the process runs with, by name, those with an id under 1000. The daemon's without `input` beside the client's with it is a daemon from before the person was added. A person's own groups stay out.
- **`sessions`:** the user's sessions as logind has them, each with whether it is active, whether it is on a seat, whether it is remote, and its type. Seat access to a pad is given to the active session at the seat, so this is what says why an ACL is missing. No session's id, no user's name.
- **`programs`:** which of Steam, joycond and InputPlumber run, by process name, in place of `steam_running`. Each can take a pad or change who may open it.

## Steps

1. **The library.** `diagnostic.rs` and its tests move to `crates/ctrlassist-diagnostic`, with the build target's line of the build script, and a function that fills its inputs from the SDK's clients. The window calls it, and its bundle is unchanged. Verified by the tests that moved and the window's `about_pane` tests.
2. **The host report.** Its type in the protocol, the function that reads it, and the rpc, with the SDK's method for it. The architecture's key table gains the rpc. Tests: an owner over 1000 as `other`; the rpc over a live daemon; and, where fake pads can be made, a real node's group and access, and the same after its mode is taken away; a session's and a group's rendering from made-up text.
3. **Schema 2.** `made_by`, `hosts`, `state` for `says`, and `daemon_problem`. The window gives a part's state from its health and not from its chip. [diagnostics.md](../diagnostics.md) follows in the same commit. Tests: each state's word, that no text of a chip gets in, and that a pad's id is masked alike in `pads` and in both reports.
4. **The command.** The verb in `ctrlassist-cli`: the library's call and a write to stdout, over a session of its own that fails at once with no daemon, as `status` opens one. Tests against a live daemon and against no daemon, the second checking that none was started and that no path but a node's is in the text. `just docs-gen` for the reference.
5. **Where people are sent.** The issue form's Diagnostics field, the troubleshooting page and the command line page name the command, first for anyone the window doesn't open for. The architecture's crates table and the project's structure list gain the crate. The plan is retired in the PR's last commit.

On hardware: one run on X11 with a pad connected, and one with a pad hidden by the hiding service, to see `ctrlassist-hider` there.

## Since

What the presence change and the SDK's renaming changed for this one, 2026-12-24.

- **The clients' list is there to read,** where this plan had only said it would be. Nothing of it is this plan's to build.
- **A client has one connection, with a session in client mode,** a new session for each lifetime of the daemon. The bundle's library asks through `DaemonClient` and never holds a session of its own, so nothing here changes with it; the window's bundle, made by a client that is followed, reads the list its subscription has heard, and the command's reads it whole at once.
- **With no daemon, a command's session doesn't open at all,** which is the `unreachable` of `daemon_problem`. `no-token` is a socket that opens with no daemon's token behind it, and `incompatible` a daemon of another release line, as `status` tells them.
- **Both are merged,** and this branch has `main`. A release before this one merges is not expected: all three change what the clients agree on, and go out as one minor release.
- **The host report's reader has since moved** to `ctrlassist_runtime::host`, with [the runtime crate](runtime-crate.md); where this plan says the daemon's library, read that.
- **The names here are the SDK's new ones:** `list_clients`, a client's *connection*, a build's *version*. New code follows [the naming rules](../conventions.md#names): the rpc's method is `fetch_host_report`, as an rpc that only returns what the service has.

## Not in it

- **The logs.** They can hold what the masks don't know of, and the form has a field for them with a warning.
- **The terminal interface's own way to it,** later, as the maintainer chose. The library serves it as it stands; what is left is how the text gets out, copying from a terminal going by an escape sequence (OSC 52) that not every terminal takes. It belongs with the work that brings that interface level with the window.
- **The web interface.** Only that this doesn't stand in its way.
- **The cause of the report above.** This makes it visible; the fix is its own change.

## Answered

By the maintainer, 2026-12-23.

- **What the host report holds:** all of what was offered, as above.
- **Where its reader lives:** the daemon's library, the runtime crate likely next.
- **An rpc, not published state.**
- **Schema 1 is broken outright.**
- **The window's part:** from a presence token every client declares, in a plan of its own that goes first, and not from the session bus or a run of `ctrlassist-gui --version`. That plan is built.
- **The terminal interface's way to the bundle:** later.

## Deviations

- **The sessions are read through systemd's login library,** chosen by the maintainer on 2026-12-24 over logind's D-Bus interface and the files under `/run/systemd/sessions`. So no test reads a session from made-up text, as step 2 had it: the library can't be given any. What is tested is a session's shape on the wire.
- **A node's change of mode is tested on a file,** not on a fake pad's node, which belongs to root and can't have its mode taken away by a test.
- **A system user or group with no entry is given by its number,** which names nobody.
- **A node's fields are the event node's own, with `raw` beside them:** `node`, `mode`, `owner`, `group`, `acl`, `readable` and `writable` are one type, used for the event node and for each raw node.
- **The command's client is the SDK's own connection, not a session opened first,** as `status` opens one: with nothing listening the version check fails at once all the same, and the library asks through `DaemonClient` alone. With no socket to name at all, as without a runtime directory, the bundle is made with no client and says `unreachable`.
- **`groups` holds only the groups that open pads,** of `input`, `plugdev`, `uinput` and `ctrlassist-hider`, where the plan had every system group: the maintainer's choice on 2026-12-24, on seeing a real bundle name `docker` and `jellyfin` in a report meant for a public issue.
- **The parts' state words,** chosen by the maintainer on 2026-12-24: the daemon's are `running`, `incompatible` and `absent`, and the hiding service's `running`, `absent`, `looking` and `unknown`. The library derives them from the SDK's client, so the window gives it nothing but its kind, and its About rows no longer feed the bundle at all.
- **The window's button copies when the bundle is done,** also the maintainer's choice: the bundle asks the daemon for its host report, so it is gathered off the event loop.
- **A client in `parts.clients` has its kind and version, without its instance,** a session's id, which says nothing a report needs; two of a kind are two entries all the same.
- **With a daemon that answers nothing, `daemon_problem` is `unreachable`,** there being three words: a daemon whose token is present and whose version check times out is as good as not there.
- **`uinput` and `uhid` are asked, not opened,** as the nodes are, where the bundle's `Machine` opens both for writing.
