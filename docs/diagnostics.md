# Diagnostic bundle

The settings window's About pane has a Diagnostics button that copies a JSON bundle to the clipboard, to paste into a bug report (the issue form has a field for it). It is a snapshot of what a client sees: the versions of CtrlAssist's parts and the clients connected, the daemon's report of its host and the client's own, the known pads, the setups and the profiles, enough to answer most "what's your setup?" questions without asking. After TisVlay's diagnostic blob, with CtrlAssist's own sections.

Every client makes it with [`crates/ctrlassist-diagnostic`](../crates/ctrlassist-diagnostic/src/lib.rs), so that it is the same from each. `Inputs::collect` gathers it from the SDK's client and the machine, and `bundle` renders and masks it; the renderer takes plain data, so its tests need no daemon. With no daemon the bundle is still made, and says why it has nothing of one.

## Schema (2)

```json
{
  "schema_version": 2,
  "made_by": {
    "client": "gui", "version": "0.5.1", "profile": "release", "target": "x86_64-unknown-linux-gnu",
    "desktop": "kde", "session_type": "wayland"
  },
  "daemon_problem": null,
  "parts": {
    "daemon": { "version": "0.5.1", "state": "running" },
    "hider": { "version": "0.5.1", "state": "running" },
    "clients": [{ "kind": "tray", "version": "0.5.1" }, { "kind": "gui", "version": "0.5.1" }]
  },
  "daemon": { "version": "0.5.1", "realtime": true, "hiding": "service", "config": true, "hider_version": "0.5.1", "audio": "on" },
  "hosts": {
    "daemon": {
      "kernel": "6.18.24",
      "os_id": "nixos",
      "os_version": "26.05",
      "uinput": true,
      "uhid": true,
      "groups": ["input"],
      "sessions": [{ "active": true, "seat": true, "remote": false, "type": "wayland" }],
      "programs": ["steam"],
      "nodes": [
        {
          "pad": "address:0a:1b:2c:xx:xx:xx#1",
          "driver": "nintendo",
          "node": "/dev/input/event21",
          "mode": "0660",
          "owner": "root",
          "group": "input",
          "acl": true,
          "readable": true,
          "writable": true,
          "raw": [{ "node": "/dev/hidraw4", "mode": "0660", "owner": "root", "group": "root", "acl": true, "readable": true, "writable": true }]
        }
      ]
    },
    "client": { "…": "the same, read by the client of itself" }
  },
  "pads": ["…the known pads, as the daemon publishes them"],
  "setups": ["…the setups that exist"],
  "profiles": ["…the kept profiles, with their text"]
}
```

The bundle is printed with its keys in alphabetical order at every level, not in the order shown here ([an idea](ideas/bundle-keys-in-reading-order.md) has why). `schema_version` is there so a reader goes by the version rather than guessing from what fields are present; it is bumped when a field is renamed or removed. Schema 1 had `window`, `machine` and a `says` for each part, and nothing of it is kept.

## Where each field comes from

| Path | Source |
|---|---|
| `made_by.client` | which client made the bundle: `gui` for the settings window, `cli` for the command, `web` for the web service, which makes it for its page |
| `made_by.version`, `made_by.profile`, `made_by.target` | the library's own `CARGO_PKG_VERSION`, which is the workspace's; `debug` or `release`, by `debug_assertions`; and the target triple, set by the library's build script |
| `made_by.desktop`, `made_by.session_type` | the client's `XDG_CURRENT_DESKTOP` and `XDG_SESSION_TYPE`, lowercased; `null` when unset or empty |
| `daemon_problem` | `null` with a daemon; else one fixed word for why there is nothing of one: `unreachable` (nothing answered on the socket), `no-token` (what is on the socket holds no daemon's token), `incompatible` (a daemon of a version this client can't talk to). The error's own text names the socket, a path, and is left out |
| `parts.daemon` | the daemon's version, where it gave one, and how it is: `running`, `incompatible` or `absent` |
| `parts.hider` | the hiding service's version, as the daemon passes it on, and how the daemon finds it: `running`, `absent`, `looking`, or `unknown` with no daemon to say |
| `parts.clients` | the clients that announce themselves to the daemon, each with its kind and version, so two of a kind each show; `null` with no daemon to relay them. A command announces nothing: what made the bundle is in `made_by` |
| `daemon` | the daemon's published state, field by field: its version, whether real-time scheduling was granted, the hiding mechanism, the hiding service's version, and how the setups' audio is, as `daemon.audio`, without the reason there is none, which can name a directory; `null` with no daemon |
| `daemon.config` | whether the daemon named the directory it keeps the user's files in: a bool, the path itself being left out |
| `hosts.daemon` | the daemon's report of its own host, asked of it by the `host` rpc as the bundle is made; `null` with no daemon. It is the daemon that opens the pads, so its access is the one that counts |
| `hosts.client` | the same report read by the client of itself, by the same function. A node the client may read and the daemon may not is a daemon with groups from before its user was added to one |
| `hosts.*.kernel` | `/proc/sys/kernel/osrelease` |
| `hosts.*.os_id`, `hosts.*.os_version` | `ID` and `VERSION_ID` in `/etc/os-release`, read as written, so NixOS's `26.05` stays `26.05` |
| `hosts.*.uinput`, `hosts.*.uhid` | whether the process may write to `/dev/uinput` and `/dev/uhid`, which every virtual pad, and a virtual DualSense, need; asked of the node, which isn't opened |
| `hosts.*.groups` | which of the groups a pad's node is given to the process runs with: of `input`, `plugdev`, `uinput` and the hiding service's `ctrlassist-hider`. Its other groups say what else is installed, and are left out |
| `hosts.*.sessions` | the user's sessions as logind has them, read through systemd's login library: whether each is active, on a seat and remote, and its type. Seat access to a pad is given to the active session at the seat |
| `hosts.*.programs` | which of `steam`, `joycond` and `inputplumber` run, by process name: each can take a pad or change who may open it |
| `hosts.*.nodes` | one entry per connected pad's event node, CtrlAssist's own virtual pads left out: the pad's id as `pads` has it, the kernel driver of the device above the node, and the node's mode, owner, group, whether it has an ACL, and whether the process may read and write it. Its raw nodes are under `raw`, with the same of each. Nothing is opened to read any of it |
| `pads`, `setups`, `profiles` | the SDK's mirror of the daemon |

A node's group says what has been done to it: `input` is a stock node, and `ctrlassist-hider` one the hiding service's rule has hidden. With an ACL, the mode's middle digit is the ACL's mask and not the group's access.

## What is masked or left out

- **Pad addresses are masked everywhere in the text,** after rendering: `0a:1b:2c:3d:4e:14` becomes `0a:1b:2c:xx:xx:xx#1`. The vendor half stays, which tells a maker's pad from a clone; the number is the address's place among those met, so the same address reads the same everywhere and two pads of one maker don't read alike.
- **Pad serial numbers are masked everywhere in the text** the same way, after the addresses: a pad with no address is known by its USB serial number, which names the one unit as an address does, so `serial:045e:0b12:3033363030303435` becomes `serial:045e:0b12:xxxx#1`, wherever a pad's id can be (the pads, a setup's sources and the reason it failed, a profile's text). The model stays; the number is the serial's place among those met. A marker's form of it, `serial-045e-0b12-…`, is masked too.
- **No file paths.** The directory the daemon keeps the user's files in names the home directory, and so usually the user: `daemon.config` says only whether the daemon named one, as TisVlay's bundle does. The path stays in the window, for About's buttons that open the folders. Nor does the bundle carry the tray's or the window's settings file, the daemon's state directory, or a socket under `/run/user/<uid>`. What it does carry that is a path is a node under `/dev`: a pad's event node and raw nodes in the host reports, a virtual pad's event node in `setups`, and in a failed setup's reason the node of the pad it couldn't open. Those name no user.
- **No host identity.** Hostname and user name are not collected, nor a session's id. A node's owner or group is named only if it is a system one, with an id under 1000, and is `other` otherwise: a person's own group usually has their name. A client is listed without its session's id.
- **The profiles' text is the user's own,** comments included, and goes in as written, addresses and serial numbers masked. The issue form's logs field reminds them the report is public.
