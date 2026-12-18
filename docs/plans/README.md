# Plans

Working space for in-progress plan docs. Which changes need one, and the steps from plan to merge, are in the [contributing guide](../../.github/CONTRIBUTING.md#how-changes-land).

## What a plan holds

- The goal, and why it's worth doing.
- The decisions, each with its reason.
- Commit-sized steps, and how each will be verified: by tests, or on hardware where tests can't reach.
- Deviations, added as the work goes: what changed from the plan and why, in the commit that departs from it.

## Convention

- One file per plan, `kebab-case.md`, listed under Active plans below.
- Plans live here while the work is active. In the PR's last commit, migrate the long-term content (decisions worth re-reading, war stories, deferred work pointers) into a durable home in `docs/` and delete the plan file. Plan-driven PRs keep their commits through a merge commit, so git history is the archive.
- Suggested destinations for the typical sections:
  - **Architecture / decisions** → `docs/architecture.md`.
  - **Field-test findings / failure modes** → `docs/concerns/`.
  - **Deferred follow-up work** → `docs/ideas/<topic>.md` with an index entry in `docs/ideas/README.md`.
  - **Process retrospectives / experiment receipts** → fold into the destination doc as a "Lessons" subsection rather than carrying forward as a plan.
- After a plan is migrated, sweep inbound references (`grep -rn 'docs/plans/<name>' --include='*.rs' --include='*.md'`) and re-point them at the new home.

## Active plans

- [`gui.md`](gui.md) — the settings window, on TisVlay's GUI: what is copied, the panes, and the build steps. All are built, the last, the live view of a pad, in review; the looks owed on a screen hold the plan open.
- [`steam-controller.md`](steam-controller.md) — Valve's new Steam Controller as a pad CtrlAssist reads, and whether it can present one: research, a fake, the build, and an identity behind a spike.
- [`tui.md`](tui.md) — `ctrlassist tui`: the settings window's daily use in a terminal, on ratatui.
- [`evdev-upstream.md`](evdev-upstream.md) — the fixes carried in `vendor/evdev` moved to a fork, pinned from there, and offered upstream one pull request each.
- [`review.md`](review.md) — the workspace review made before 0.5.0, which is released: every finding triaged by area, the hiding service without root, and the fix batches. Every finding is ticked; what it leaves to the maintainer is in its State.
- [`face-buttons.md`](face-buttons.md) — the two upper face buttons by position for every pad family: which drivers report them by label, and the conversion at both edges.
- [`pad-audio.md`](pad-audio.md) — a DualSense's speaker, headphone jack, microphone and audio haptics routed by a profile, as audio nodes in the graph: by PipeWire's links for a pad on USB, then by reports of its own for one on Bluetooth. Researched, spiked on both and its steps written; the USB half is built: the core's audio nodes, the profile schema, the route into the daemon's state, the audio thread, audio haptics with feedback, what `ctrlassist status` and `setups` say of it, the presets' choices in the tray, the window and the terminal interface, the packages, and the guide.
- [`identify-light-and-sound.md`](identify-light-and-sound.md) — `identify` flashing a pad's lights and playing a tone from its speaker beside the buzz, for a free pad, one a setup holds and a virtual pad. Planned, for a DualSense and a DualShock 4, and spiked on both connections; lights and the tone are built for held, free and virtual pads, and seen on the maintainer's; the clients' words, the hiding service's part and the docs are owed.

Remove the entry when the plan retires and its file deletes (per Convention above). Git history is the archive, so there is no retired-plans list here.
