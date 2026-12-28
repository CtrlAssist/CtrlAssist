# Draft: the sandbox's gamepads, between users and by a tag anyone can write

For hgaiser/moonshine, as an issue. Not posted.

---

**Title:** Sandbox gamepads: two users' sessions share them, and any device with the tag is taken in

Thanks for the sandbox and the uhid pads. I maintain [CtrlAssist](https://github.com/CtrlAssist/CtrlAssist), a controller remapper for Linux, and while making it work with 0.20 and later I ran the sandbox's gamepad handling in a NixOS virtual machine with two users who each stream. Three things came out of that which have nothing to do with CtrlAssist, and I have changes for them on a fork. I'd like to know whether you want them, and in what shape, before I open a pull request.

Everything below is against `main` at f803a21.

### What I found

**1. Two users' sessions share their gamepads.** A session's devices carry the tag `moonshine/<session>/` at the start of `phys`, and the server names every session `moonshine`. With `moonshine@alice` and `moonshine@bob` both streaming, each sandbox's device task takes every device with that tag, so each user's application gets the other client's gamepads as well as its own. The udev rule also gives every session's nodes to the one `moonshine` group, which both services run with.

**2. A device comes into a sandbox for its tag alone.** The device task takes a device by its `phys` (`session_phys`). A `phys` is whatever the device's maker wrote, and `60-moonshine.rules` lets the user at the seat, and the `input` group, make uinput and uhid devices. So any such user can make a gamepad with `phys` `moonshine/moonshine/x` and have it mounted into another user's running session, where the game reads it. On a machine with one user this is nothing; with two it is one user's input in the other's game.

**3. SDL in the sandbox reads the host's list of raw HID devices.** With no udev in the container, SDL lists raw devices from `/sys/class/hidraw` and opens their nodes in `/dev`, and looks again only when a `hidraw` node comes or goes in `/dev`. The sandbox has the host's `/sys`, so the list has every raw device of the host whether or not its node is in the sandbox. A device SDL lists and cannot open it does not try again, and one it has open it keeps for as long as the device is listed. I hit this hard with a remapper moving gamepads in and out of a running session (Steam kept a pad that had been taken out, and never opened one that came in). On `main` by itself I have not reproduced a failure: what is there is a window at connect, between the kernel listing a pad's raw device and the device helper mounting its node, in which an application that looks loses that pad's raw device for good. You may prefer to take this one with the remapper, or not at all.

### What the branch does

[`post/isolation`](https://github.com/CtrlAssist/moonshine/tree/post/isolation), three commits ([compare](https://github.com/hgaiser/moonshine/compare/main...CtrlAssist:moonshine:post/isolation)):

1. **A session's devices are its own user's Moonshine's, and none comes in by its tag.**
   - The tag names the user: `moonshine/<uid>/<session>/`, and the uinput proxy's device is `moonshine-uinput-<uid>-<session>`.
   - The sandbox takes the client's gamepads by Moonshine's own record of the devices it made (by their place in sysfs, so a node name the kernel gives to the next device is not mistaken for the last), and what an application made through the uinput proxy by the proxy's record. `session_phys` no longer lets anything in.
   - The udev rule gives a session's node, by an ACL, to a group of that user's Moonshine alone, `moonshine-<uid>`, and to the user where there is no such group. The group is made by a new unit, `moonshine-group@<uid>.service`: a oneshot with `DynamicUser=yes` and `User=moonshine-%i`, so systemd makes and numbers the group for as long as the service runs, nothing is written to `/etc/group`, and the user is not a member. It is named by the user's ID, as the tag is, so that every user has a name systemd takes for a dynamic user; `moonshine@.service`, named by the user's name, can't tell the ID, so it is left as it is, and a drop-in for the user's service requires the group's unit and adds the group. The install script and the NixOS module write the drop-in, and TIPS.md says how to by hand. With the group, the user's own desktop programs can't open a streamed session's gamepads, as they can't on `main`; without it they can.
   - The rule's helper, `/usr/lib/udev/moonshine-device-owner`, is a shell script run by udevd as root. It takes nothing of the device from its command line (udev splits a command line at spaces, and a `phys` may have them): it reads the tag from sysfs by the event's `DEVPATH`, accepts only a numeric user ID, and touches only the event's own `DEVNAME` if it is an input or hidraw node. It needs `setfacl` (`acl` is added to the packages' dependencies) and falls back to the shared `moonshine` group without it.
2. **The sandbox lists the raw HID devices whose nodes it has, and no others.** `/sys/class/hidraw` in the sandbox is a tmpfs of the sandbox's own, with a link for each raw node the device helper has mounted, made after the node and removed before it, in the sandbox and in each namespace nested in it. A node made and removed in `/dev` after each change has SDL look again.
3. **`moonshine-session-test`,** a tool beside `moonshine-sandbox-test` and `moonshine-pad-test`: it reads the server's configuration file, launches an application as the server does, and takes the client's part (a gamepad arrives, its state, it goes) from a FIFO. It needs no GPU and no client, which is what let me check all of this in a virtual machine. Take it or leave it apart from the rest.

### How it was checked

- Moonshine's own `cargo fmt`, `clippy -D warnings` and tests pass at each of the three commits.
- NixOS VM checks, kept in CtrlAssist's repository ([`packaging/nix/moonshine`](https://github.com/CtrlAssist/CtrlAssist/tree/docs/moonshine-plan/packaging/nix/moonshine)): `baseline` runs `main` and shows findings 1 and 2; `isolation` and `isolation-plain` run the branch, with the group and without, and show two users' sessions apart, a forged tag left out, a device made through the uinput proxy taken in, a `phys` written to have the helper touch `/etc/shadow` doing nothing, and an SDL that stays running picking up a pad that arrives after it first looked.
- On my own machine (NixOS, the module in `nix/`), with Moonlight on Android, a DualSense and a DualShock 4, and Steam: with the remapper branch on top, not this branch alone.
- Not checked: any distribution but NixOS, the nfpm packages, the install script, the atomic update path, AppArmor. I changed those files by reading them.

### What I'd like your view on

- **The tag's format changes.** Anything of a user's that matches `moonshine/<session>/` exactly would stop matching. The shipped rules match `moonshine/*` and still do.
- **The group unit's drop-in.** The group is named by the user's ID so that any user name works, which leaves `moonshine@.service` unable to name it, so it takes a drop-in per user. The install script and the NixOS module write it; a user of the nfpm packages writes it by hand, as TIPS.md says, or goes without the group, with the devices then the user's. You may prefer the packages to do it some other way, or no group at all, and the ACL to the user only: simpler, and it gives up only keeping the user's own desktop programs out.
- **A helper run by udev as root.** I kept it small and in shell so it can be read in one sitting, but it is a new thing to trust. The alternative I see is a fixed rule per user written at install time, which the packages can't do for users made later.
- **Finding 3,** whether you want it here.

I'm glad to split, rework or drop any of it.
