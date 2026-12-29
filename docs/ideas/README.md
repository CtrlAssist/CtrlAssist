# Ideas

Deferred work and designs set aside, one file each. An entry says what the idea is, why it was deferred, and what would bring it back.


## Clients

- [`status-says-how-pads-are-hidden.md`](status-says-how-pads-are-hidden.md) — `ctrlassist status` saying how pads are hidden and whether real-time scheduling was granted, as the tray's menu does.
- [`bundle-keys-in-reading-order.md`](bundle-keys-in-reading-order.md) — the diagnostic bundle's keys in the order its doc shows, where they are printed alphabetically.
- [`profile-reset-all.md`](profile-reset-all.md) — one reset for every field of a profile in the settings window.
- [`live-view-only-while-seen.md`](live-view-only-while-seen.md) — the window following a pad's state only while it is seen, not minimized or covered.
- [`interfaces-still-apart.md`](interfaces-still-apart.md) — what the window, the terminal interface and the tray still each do their own way, where the interface model has a rule or could.
- [`clients-shown-in-the-uis.md`](clients-shown-in-the-uis.md) — a row for each connected client on the window's About page and in the terminal interface.
- [`serve-without-zenoh-types.md`](serve-without-zenoh-types.md) — a client serving on each of its sessions through the SDK, without holding zenoh's session.
- [`unanswered-state-for-a-stalled-daemon.md`](unanswered-state-for-a-stalled-daemon.md) — a state for a daemon that doesn't answer, in place of the two seconds a call waits to find out.
- [`zenoh-in-the-browser.md`](zenoh-in-the-browser.md) — the web interface's page as a zenoh client itself, and the bridge deleted: what was found of zenoh for a browser, and what would bring it in.
- [`web-interface-token.md`](web-interface-token.md) — a secret a browser has to hold for the web interface to answer it, so that another user of the machine is kept out.
- [`web-interface-on-the-network.md`](web-interface-on-the-network.md) — the web interface listening on the network, for a phone or a laptop in the room.
- [`cli-watch.md`](cli-watch.md) — a verb that stays running and prints each change.
- [`graph-editor.md`](graph-editor.md) — editing a graph visually.
- [`switch-chords.md`](switch-chords.md) — a button chord as the switch.

## Pads

- [`non-gamepad-pads.md`](non-gamepad-pads.md) — wheels, flight sticks and levers.
- [`pad-nicknames.md`](pad-nicknames.md) — a name the user gives a pad.
- [`identify-theme-sound.md`](identify-theme-sound.md) — the desktop sound theme's `device-added` played by `identify` in place of the tone the daemon makes.
- [`identify-by-role.md`](identify-by-role.md) — each pad of a profile saying its part by counted pulses, where a pick now identifies the picked pad alone.
- [`identify-free-pad-raw-node.md`](identify-free-pad-raw-node.md) — the hiding service handing the daemon a free PlayStation pad's raw node, for its lights and its tone where the seat user can't open it; a udev rule is the way not taken.
- [`identify-lights-of-other-pads.md`](identify-lights-of-other-pads.md) — `identify` blinking a Switch, DualShock 3 or Xbox 360 pad's lights, which the kernel gives through files only root writes.
- [`live-view-of-a-free-pad.md`](live-view-of-a-free-pad.md) — the window drawing a pad that no profile is running with, which nobody reads today.
- [`pad-drawings-by-family.md`](pad-drawings-by-family.md) — a LIVE drawing for each family of pad, a Switch Pro Controller's and an Xbox pad's own among them, in place of one generic layout; and a DualSense's mute button, which its driver keeps.
- [`dualsense-edge-and-ds4-adapter.md`](dualsense-edge-and-ds4-adapter.md) — a DualSense Edge and Sony's USB adapter for a DualShock 4 read through their raw nodes, for their motion, touchpad and lights, as a DualSense and a DualShock 4 are.
- [`bundled-tile-glyphs.md`](bundled-tile-glyphs.md) — the profile tiles' glyphs carried with the window, for themes without Breeze's.
- [`profile-new.md`](profile-new.md) — a preset profile from command-line flags.
- [`choice-descriptions.md`](choice-descriptions.md) — a choice's own sentence, where it is chosen.
- [`restart-warning.md`](restart-warning.md) — saying that a game may need restarting after its virtual pad is replaced.
- [`low-battery-notification.md`](low-battery-notification.md) — a word from the tray when a pad in a running profile gets low, which the desktop says already.
- [`relative-controls.md`](relative-controls.md) — a mouse and a keyboard, the controls of movement that aren't carried.
- [`gyro-bias-at-rest.md`](gyro-bias-at-rest.md) — measuring each pad's gyroscope bias while it lies still, in place of the bias the pad stores.
- [`show-who-has-the-motion.md`](show-who-has-the-motion.md) — the tray and the window saying whose motion sensors the game has, as they say who has control.
- [`touchpad-movement-blended.md`](touchpad-movement-blended.md) — in average, one finger that moves by the mean of both pads' fingers' movement.
- [`larger-pad-state.md`](larger-pad-state.md) — more than 64 buttons or 16 axes.
- [`steam-controller-extras-to-games.md`](steam-controller-extras-to-games.md) — a Steam Controller's left trackpad and back buttons reaching a game that doesn't read one, through another identity.
- [`steam-controller-held-by-steam.md`](steam-controller-held-by-steam.md) — finding a Steam Controller that Steam already holds, by its HID device.
- [`demux-identity-per-output.md`](demux-identity-per-output.md) — an identity for each virtual pad of a unicast or multicast preset, as the full form gives each sink.
- [`divide-controls.md`](divide-controls.md) — one pad's controls shared out among several virtual pads, as a flight stick's as two.
- [`help-each-other.md`](help-each-other.md) — two players who each step over to assist the other, and something that shows who is where.

## Platform

- [`survive-daemon-restart.md`](survive-daemon-restart.md) — keeping virtual pads across a daemon restart.
- [`inputplumber.md`](inputplumber.md) — cooperating with InputPlumber.
- [`tisvlay-sdk-names.md`](tisvlay-sdk-names.md) — the SDK's and the protocol crate's names, renamed here to the conventions, carried to TisVlay's copies of the same modules.
- [`web-page-own-derivation.md`](web-page-own-derivation.md) — the web interface's page built by a Nix derivation of its own, where the package builds it inside its own build.
- [`flatpak.md`](flatpak.md) — what the experimental Flatpak leaves out, and why it is on the releases only.
- [`flatpak-run-in-ci.md`](flatpak-run-in-ci.md) — the Flatpak's bundle installed and run in CI, where it is only built, and the wait that needs finding first.
- [`flatpak-start-at-login.md`](flatpak-start-at-login.md) — the Flatpak's daemon restarted when it fails, and started in a session with no desktop: user units the guide gives.
- [`flatpak-host-hiding-service.md`](flatpak-host-hiding-service.md) — the hiding service alone on a host that can't take a package, for the Flatpak to use as it uses one already there.
- [`virtual-pad-permissions.md`](virtual-pad-permissions.md) — access to virtual pads for other users or sandboxes.
- [`appstream-metainfo-and-icon.md`](appstream-metainfo-and-icon.md) — a release list for the metainfo a software center reads, and an icon of CtrlAssist's own, where the Flatpak has Breeze's pad and the packages the theme's.
- [`clients-still-to-share.md`](clients-still-to-share.md) — what the clients could still share: the device crate the window links for its host report.
- [`hider-rebind-options.md`](hider-rebind-options.md) — the two ways an unprivileged hiding service can have a pad's driver re-bound, and the root kept and shrunk that was set aside.
- [`uhid-behind-the-service.md`](uhid-behind-the-service.md) — the hiding service could make the virtual DualSense so the seat user needs no uhid grant; the form that closes the risk puts a process in every report's path.
- [`hider-reload-on-upgrade.md`](hider-reload-on-upgrade.md) — a reload that has the hiding service exit once its last connection closes, so an upgrade shows no hidden pad.
- [`steam-blacklist-consent.md`](steam-blacklist-consent.md) — a way to keep CtrlAssist out of Steam's config.
- [`more-identities.md`](more-identities.md) — more virtual pad identities.
- [`virtual-steam-controller.md`](virtual-steam-controller.md) — what the virtual Steam Controller leaves undone: a touch taken from either player, and typing and pointing with no Steam running.
- [`virtual-dualsense-on-bluetooth.md`](virtual-dualsense-on-bluetooth.md) — a virtual DualSense that says it is on Bluetooth, for Steam's battery icon: tried for a day, the icon stays full whatever the level, and games may give a pad on Bluetooth less.
- [`custom-modes.md`](custom-modes.md) — documenting custom modes.
- [`translation-followups.md`](translation-followups.md) — what the first translation still needs, the window's installed catalogs among it, and what of the tray's is unchecked on a desktop and in CI.

## Feedback

- [`rumble-routing-model.md`](rumble-routing-model.md) — the alternatives to level-based rumble routing and the prior art behind the choice, kept in case it is revisited.
- [`steam-controller-haptics.md`](steam-controller-haptics.md) — a Haptics choice of its own beside Rumble, for a trackpad's clicks to go to whoever touches it.
- [`virtual-dualsense-haptics-to-usb-pads.md`](virtual-dualsense-haptics-to-usb-pads.md) — a game's haptics, written to a Bluetooth virtual DualSense, passed on to a USB pad behind it too.
- [`virtual-dualsense-game-speaker.md`](virtual-dualsense-game-speaker.md) — the speaker sound a game writes to a Bluetooth virtual DualSense sent on to the pads' speakers.
