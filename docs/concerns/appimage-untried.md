# The AppImage, untried on real hardware

The [AppImage](../../packaging/README.md#appimage) has run only in NixOS virtual machines (`just vm appimage`, on dbus-broker and dbus-daemon, with fake pads) and, as far as its release and a `status`, in containers of five distributions.

Not seen:

- **A real pad, a real desktop's panel, or a file manager opening the file.**
- **A restart after `system install`.** The check sees the rule applied and the modules loaded at once, and never boots again on the files.
- **A system with SELinux,** Fedora's atomic systems and Bazzite among them. The daemon and the tray run from a copy in the runtime directory, and nobody has seen whether a policy lets them. Where the directory is mounted `noexec` they run from the AppImage's mount; a refusal by policy isn't looked for.
- **SteamOS.** That its glibc is new enough is one user's report; whether the keep list under `/etc/atomic-update.conf.d` keeps the rule across an update is from reading.
- **arm64,** beyond what CI's runner sees: the command unpacked and run, no window and no daemon.
- **A release.** Its signatures and `just verify-assets` were rehearsed with a stand-in for GitHub's, and run for the first time at the next tag.

**Risk.** Medium for its own users, none for a package's. It is named experimental wherever it is offered, and the guide says what has been tried. A copy that can't run is loud: the window finds no daemon, and the journal has the unit's failure.

**Mitigation.** The release checklist in [`packaging/README.md`](../../packaging/README.md#releasing) has the AppImage opened before a draft is published.

**Closes when.** It has been gone through on Fedora atomic or Bazzite and on an ordinary distribution, with real pads, a restart and a login, and what each showed is written in [the architecture](../architecture.md#from-an-appimage). SteamOS's line stays open until someone with the hardware answers it.
