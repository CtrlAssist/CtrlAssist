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

- [`steam-controller.md`](steam-controller.md) — Valve's new Steam Controller as a pad CtrlAssist reads, and whether it can present one: research, a fake, the build, and the identity. Built and merged; held open for a real pad.
- [`tui.md`](tui.md) — `ctrlassist tui`: the settings window's daily use in a terminal, on ratatui. Merged; kept while it settles.
- [`evdev-upstream.md`](evdev-upstream.md) — the fixes carried in `vendor/evdev` moved to a fork, pinned from there, and offered upstream one pull request each.
- [`face-buttons.md`](face-buttons.md) — the two upper face buttons by position for every pad family: which drivers report them by label, and the conversion at both edges. Merged; kept until its table on hardware is played.
- [`moonshine.md`](moonshine.md) — a Moonshine stream's pads as a setup's, for two users streaming at once: read from the host, kept from the stream's applications, and the virtual pad delivered into that stream alone. The harness and both spikes are run against a fork of Moonshine; the choice between them is the maintainer's, and nothing that ships is built.
- [`pad-audio.md`](pad-audio.md) — a DualSense's speaker, headphone jack, microphone and audio haptics routed by a profile, as audio nodes in the graph: by PipeWire's links for a pad on USB, then by reports of its own for one on Bluetooth. Both halves are built and merged but for the microphone over Bluetooth, which is on a branch of its own and waits on a way round the kernel's driver.
- [`diagnostics-command.md`](diagnostics-command.md) — the About page's bundle from one library for every client, `ctrlassist diagnostics` first, with the daemon's own report of what it can open. Built and merged; held open for a run on X11 with a pad and a click of the window's button.
- [`interface-model.md`](interface-model.md) — what an interface shows and what it asks, written once in the SDK for the window, the terminal interface and the tray, with its text in a gettext domain of its own. Planned; nothing built.
- [`web-interface.md`](web-interface.md) — the settings window's daily use in a browser on the same machine, for Steam's overlay: a service of its own that runs the interface's logic and sends the page what changed. The approach only; the shared interface model comes first, in a plan of its own.
- [`kept-profile-runs.md`](kept-profile-runs.md) — the daemon has a setup take its profile up whenever it is kept or read again, with the stale mark, the update rpc and its cost removed. Planned; nothing built.
- [`virtual-dualsense-bluetooth.md`](virtual-dualsense-bluetooth.md) — a setup's virtual DualSense on Bluetooth, on request, so GE-Proton pairs it and writes it a game's haptics, passed on to the Bluetooth pads behind it. Planned; nothing built.

Remove the entry when the plan retires and its file deletes (per Convention above). Git history is the archive, so there is no retired-plans list here.
