# The Flatpak's bundle run in CI

CI's `flatpak` job builds the bundle and stops there. A `just flatpak-test` would install it on the runner with the runner's own Flatpak, start the daemon in the real sandbox on fake pads, start a profile, and read the virtual pad back from the host and from the command in a second instance. That would be the one standing check that a runtime's libudev hears a host's udev with the daemon and not a probe, and the guard against a permission or a path that breaks only in the sandbox.

It runs on the runner itself, not in a builder container: a container has a network namespace of its own and no `/run/udev`, which are the two things under test. The `ci` job already loads uinput, uhid and the PlayStation driver on its runner and opens them to its user, and this job would need the same.

**Why deferred.** Three things weren't known, and none could be tried without installing and running a bundle:

- **What the recipe waits on for the daemon to be up.** `ctrlassist status` answers at once whether or not a daemon is there, so a recipe has no wait of the command's own to use, and a sleep or a retry count is a time limit the project doesn't add. The daemon's socket appearing, or a verb that waits for a daemon, would be the event.
- **Whether the runner's Flatpak runs the manifest's runtime,** and whether Ubuntu's AppArmor lets its bubblewrap start: the build job turns the user-namespace limit off for the flake's bubblewrap, which says nothing of the distribution's.
- **Whether the window can be opened there.** It needs a Wayland compositor on the runner; without one, "open the window from the bundle" stays a line on the release checklist.

**Would bring it in.** A Flatpak-only regression that a build didn't catch; or the wait above found for another reason, such as a `status --wait`.
