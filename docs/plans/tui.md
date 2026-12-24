# A terminal interface

## Goal

`ctrlassist tui`: what the settings window does day to day, in a terminal. For a machine with no tray and no desktop (a couch box reached over SSH, a gamescope session), and for anyone who would sooner stay in a terminal. It shows what the daemon publishes and asks it for what the person picks, as the tray and the window do, and holds nothing of its own.

## What it does

Asked of the maintainer, 2026-11-29: it matches the window's daily use, no more.

- **Pads:** every known pad, connected first, then those remembered, then the virtual pads that exist; for the one under the cursor its model, how it is connected, which setup has it and whether it is hidden or grabbed, and the profiles that name it. Identify buzzes it; Forget drops one that isn't connected, after asking.
- **Profiles:** every profile with its status, running ones first, each marked as the window's sidebar marks it: running, waiting for a pad, failed, starting. Start and stop. While it runs: its phase, its pads and virtual pads, who has control at each node that selects, and handing over. Update, when the kept profile differs from what runs, saying first whether a game would notice.
- **Editing a preset profile,** from the fields the daemon serves: the mode, each pad, the identity and the rest, each picked from its choices, every pick kept at once as the window keeps it. New, duplicate, rename and delete. A profile in the full form is listed, started and stopped, and shown as text.
- **The daemon's health** in a line: whether it is there, its version if it is another than this command's, how pads are hidden, and Reload.

Not in it: the window's Settings page, which is the tray's notification switches and the window's own couch mode, and its About page's diagnostic bundle; graph editing; anything read from a pad.

## Decisions

- **A subcommand of `ctrlassist`,** in a library crate `ctrlassist-tui`, and not a binary of its own as the window is. The window is apart so that the command and the daemon don't link a toolkit; a terminal library is small, and a machine that wants this interface is one where a single binary is what is installed and reached.
- **ratatui on crossterm,** the pair the idea named, at their current releases. Both are MIT. They come in through `[workspace.dependencies]`, and any second version of a crate they bring is first worked around and only then listed in `deny.toml` with its reason, as the build doc has it.
- **Three parts, as the tray is built:** a snapshot of what the client mirrors; the interface's own state, moved by keys in a function with no terminal and no daemon in it, which answers with what to ask of the daemon; and drawing, from the two. So the keys and the drawing are tested as values and text, the second on ratatui's test backend, and only a thin loop touches the terminal.
- **Every pick is an rpc and nothing is assumed of its answer:** the list changes when the mirror does. A refusal is shown on the status line until the next key.
- **Keys:** arrows or `hjkl` to move, Tab between the two pages, Enter to act on what is under the cursor, Esc to go back, `?` for the keys of the page, `q` to leave. The window's couch-mode keys are a subset, so a remote that sends arrows, Enter and Esc drives it.
- **Colors are the terminal's own sixteen,** by name, so it follows the terminal's theme; a mark's meaning never rests on color alone, each having its own shape as in the tray.
- **The terminal is always given back:** on leaving, on a panic and on a signal, the screen and the cursor are restored before anything is printed.
- **No timers.** It redraws on a key, on the terminal's resize and on the client's events, the watcher's own five-minute tick turned off. Identify's buzz length is the command's own default.

## Steps

1. This plan. The crate with its dependencies in, the gates passing with them (`just deny`, `just licenses-html`), and `ctrlassist tui` opening an empty frame and leaving on `q` with the terminal restored. Verified by the gates and by running it here.
2. The snapshot, and the Pads page drawn from it, with the daemon's line. Tests on the test backend over made-up snapshots.
3. The interface's state and keys for the Pads page: the cursor, Identify, Forget with its question, the help. Tests of keys in, requests out.
4. The Profiles page read-only: the list with statuses, a profile's detail, a running setup's pads and selections, the full form as text.
5. Its actions: start, stop, hand over, update with what it costs, reload.
6. The preset form: picking each field from the served choices and the known pads, kept at once; new, duplicate, rename, delete, each with its question.
7. The loop: the terminal, the client's events, the requests sent and their refusals shown. A test that drives it against a live daemon with fake pads, from keys to a started setup, where pads can be made.
8. The command's reference and completions regenerated, a section in the guide's Command Line page, the architecture's crates table and clients, the packages' contents unchanged (one binary). The idea doc goes; this plan is retired after the maintainer has used it.

## State

Steps 1 to 7 are built, in fewer commits than steps: the snapshot, the keys and the drawing depend on each other too closely to land apart with the gates passing. `ctrlassist tui` shows the two pages, starts and stops profiles, hands over, updates, reloads, edits a preset's fields and makes, renames, copies and deletes profiles. 39 unit tests cover the keys and the drawing, and two tests drive it against a live daemon, reading its screen: one makes, changes and deletes a profile, one starts and stops a setup over fake pads. All passed here with the whole gate on 2026-11-30, and it merged as #77 on 2026-12-10. It was run in a pseudo-terminal with no daemon, where it says so, shows its keys and leaves with the terminal restored. Nobody has yet used it with real pads. Step 8's docs are written: a section of the guide's Command Line page with the keys, the architecture's crates table, and the idea doc gone. The plan stays while the interface settles: it has had little use, and the guide doesn't yet set it beside the GUI, the tray and the command line. It is retired after the maintainer has used it, and has read the choices under For review.

## For review

Decisions made alone overnight, for the maintainer to read.

- **A subcommand, not a binary of its own,** `ctrlassist tui`. It adds ratatui and crossterm to the one binary the daemon and the tray also are.
- **It opens on Profiles,** the everyday page, with Pads on Tab. The window opens on Pads.
- **A profile that isn't running reads `Stopped`,** where the window tells Ready from Waiting by working out which pads a start would bind. That working out lives in the window's crate; sharing it is the [runtime crate](../ideas/runtime-crate.md) idea's kind of move, not made here.
- **Stopping asks first, starting doesn't,** as in the window. `s` does either from the list.
- **A pad that is away or in another setup can still be picked for a part,** marked as such, where the window won't offer it: the daemon keeps such a profile, and starting it waits for the pad.
- **Picking for one part the pad another part has swaps the two,** as in the window.
- **A new profile is kept at once** as the first preset with no pads, not set up, where the window holds a draft until its picks make a profile.
- **Rename is a put under the new name and a delete of the old,** two rpcs, there being no rename in the daemon. If the delete is refused both names are kept, and the line says so.
- **Update asks what it costs first, then asks the person,** in the two sentences the guide uses.
- **Nothing is asked of the daemon until its state has arrived:** every key but `?` and `q` does nothing meanwhile.
- **Requests run beside the loop,** so a start that waits doesn't hold up keys, and their answers come back as a line at the foot of the screen, cleared by the next key.
- **`lru` is in the tree twice,** 0.16 from zenoh-ext and 0.18 from ratatui-core, listed in `deny.toml`. Turning ratatui's layout cache off doesn't remove it.
- **The marks are the tray's** (▶ ⏸ ■ ⟳), with ○ for not set up, ! for wrong, ● and ○ for a pad connected and away, ◆ for a virtual pad. They need a terminal font with those glyphs.
- **Not built:** the mouse, scrolling a pick longer than the screen with a visible bar (it scrolls with the cursor), copying a pad's id, and opening a profile's file.

## Deviations

- **Steps 2 to 7 landed as one commit,** for the reason under State.
- **The test backend is wrapped by the tests of the loop,** so that they can read the screen while the interface runs on another task; the loop is generic over ratatui's backend and over where its keys come from for that, and nothing in it is for tests alone.
- **A review of the pull request changed six things.** A running profile is not renamed or deleted from here: its setup goes by its name, and would have gone on running with nothing in the list to stop it by. The cursor in a profile's detail is kept by the row it is on and not its place, rows appearing above it as a setup starts or its profile changes, and the cursor in each list is put on the row it shows from the start, where it had followed whichever sorted first until first moved. A preset's fields are asked for beside the loop, where the asking had been in it and a daemon slow to answer froze every key; a refusal is said, and `r` asks again. The question of an update's cost isn't opened over something else or after the cursor has left that profile. A pad a profile names by its model is found in a pick and swapped. And the watcher's tick is off, the plan having said nothing is timed. The fields' asking has no test of a daemon that never answers.
- **What is asked of one profile is asked in the order asked,** on the SDK's lanes (`ctrlassist::lanes`), as the window and the tray ask. The decision above had every request beside every other, so a start, an update or a hand-over keyed after a change could reach the daemon before the change did. A stop is still asked at once, past what is under way on its profile's lane, and a start, an update or a hand-over that waited there is never asked; a start the stop ended isn't said as refused. What is asked of a pad, a reload and an update's cost wait for nothing.
- **A refused rename puts the cursor back on the old name,** where it had gone ahead to the new one and stayed waiting on it. An answer comes back with its request for that, which holds the old name while the rename is asked.
- **The interface holds its own changes until the daemon publishes them,** where it was to hold nothing: a second pick keyed before the daemon had published the first was built on the profile without it, and undid it. Each change is held by the SDK's `ctrlassist::picks`, the tray's holding moved there for both, and the last is shown over what the daemon keeps until it keeps the same; a refused change is shown no longer, and a profile gone or changed from elsewhere ends its hold. The window's holding, of a form's values and a draft, is its own still.
