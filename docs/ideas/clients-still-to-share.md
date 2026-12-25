# What the clients could still share

The tray, the settings window and the terminal interface share what they once each wrote: `ctrlassist-runtime` holds what the services link in common, and the SDK holds a client's snapshot, a preset's fields and a pad's tag ([the crates](../architecture.md#crates)). Two things were left where they are.

- **Which pads a start would bind** is worked out twice: by the tray, for its tooltip and its menus, and by the window, for its dropdowns and to tell a profile that is ready from one that waits, each by an implementation of its own with one set of cases run against both ([the tray](../architecture.md#the-tray)). The terminal interface has neither, and shows a profile that isn't running as `Stopped`. One implementation in the SDK, over a snapshot, would serve all three.
- **The window links the device crate,** through the bundle's library, for the host report it reads of itself: `ctrlassist-runtime`'s `host` feature brings it. The tray and the terminal interface link no daemon, device crate, hiding client, PipeWire or Opus.

**Why deferred.** Neither is in anyone's way. The two implementations are held together by their shared cases, and the window uses what it links of the device crate, to read its own host report.

**Would bring it in.** For the first, the terminal interface wanting Ready and Waiting, or a third copy of the working out. For the second, a [Flatpak](../../packaging/README.md#flatpak) of the window alone, or any build of the window that shouldn't carry the kernel side: the reader's use of the device crate would be looked at then.
