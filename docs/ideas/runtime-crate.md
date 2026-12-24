# What is left for the clients to share

The runtime crate is there: `ctrlassist-runtime` holds the logging, the durable writes, the user's directories, the session bus name and the host report's reader, each behind a feature, and the tray, the settings window and the terminal interface no longer build the daemon to use them. [The plan](../plans/runtime-crate.md) that made it has a second half still to build, and this is what that half is for.

The three clients each read the mirror into a type of their own, each ask the daemon for a preset's fields in a loop of their own, and two of them have the same function for a pad's tag. The plan puts what they have in common in the SDK: a `Snapshot` of all the SDK holds of the daemon at one moment, the fields kept by the SDK as the version check's answer is, and the tag on `Pad`.

**Why deferred.** It changes the state code of three clients, and was kept apart from the moves so that a problem there couldn't hold them up.

**Would bring it in.** The plan's second pull request. This entry goes when that merges.

Still out of reach of either half: the window links the device crate through the bundle's library, for the host report it reads of itself. A [Flatpak](../../packaging/README.md#flatpak) of the window alone would want that looked at.
