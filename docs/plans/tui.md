# A terminal interface

## Goal

`ctrlassist tui`: what the settings window does day to day, in a terminal. For a machine with no tray and no desktop (a couch box reached over SSH, a gamescope session), and for anyone who would sooner stay in a terminal. It shows what the daemon publishes and asks it for what the person picks, as the tray and the window do, and holds nothing of its own.

## What it does

Asked of the maintainer, 2026-11-29: it matches the window's daily use, no more.

- **Pads:** every known pad, connected first, then those remembered, then the virtual pads that exist; for the one under the cursor its model, how it is connected, which setup has it and whether it is hidden or grabbed, and the profiles that name it. Identify buzzes it; Forget drops one that isn't connected, after asking.
- **Profiles:** every profile with its status, running ones first, each marked as the window's sidebar marks it: running, waiting for a pad, failed, starting. Start and stop. While it runs: its phase, its pads and virtual pads, who has control at each node that selects, and handing over. Update, when the kept profile differs from what runs, saying first whether a game would notice.
- **Editing a preset profile,** from the fields the daemon serves: the mode, each pad, the identity and the rest, each picked from its choices, every pick kept at once as the window keeps it. New, duplicate, rename and delete. A profile in the full form is listed, started and stopped, and shown as text.
- **The daemon's health** in a line: whether it is there, its release if it is another than this command's, how pads are hidden, and Reload.

Not in it: the window's Settings page, which is the tray's notification switches and the window's own couch mode, and its About page's diagnostic bundle; graph editing; anything read from a pad.

## Decisions

- **A subcommand of `ctrlassist`,** in a library crate `ctrlassist-tui`, and not a binary of its own as the window is. The window is apart so that the command and the daemon don't link a toolkit; a terminal library is small, and a machine that wants this interface is one where a single binary is what is installed and reached.
- **ratatui on crossterm,** the pair the idea named, at their current releases. Both are MIT. They come in through `[workspace.dependencies]`, and any second version of a crate they bring is first worked around and only then listed in `deny.toml` with its reason, as the build doc has it.
- **Three parts, as the tray is built:** a snapshot of what the client mirrors; the interface's own state, moved by keys in a function with no terminal and no daemon in it, which answers with what to ask of the daemon; and drawing, from the two. So the keys and the drawing are tested as values and text, the second on ratatui's test backend, and only a thin loop touches the terminal.
- **Every pick is an rpc and nothing is assumed of its answer:** the list changes when the mirror does. A refusal is shown on the status line until the next key.
- **Keys:** arrows or `hjkl` to move, Tab between the two pages, Enter to act on what is under the cursor, Esc to go back, `?` for the keys of the page, `q` to leave. The window's couch-mode keys are a subset, so a remote that sends arrows, Enter and Esc drives it.
- **Colors are the terminal's own sixteen,** by name, so it follows the terminal's theme; a mark's meaning never rests on color alone, each having its own shape as in the tray.
- **The terminal is always given back:** on leaving, on a panic and on a signal, the screen and the cursor are restored before anything is printed.
- **No timers.** It redraws on a key, on the terminal's resize and on the client's events. Identify's buzz length is the command's own default.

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

Step 1 under way.

## For review

Decisions made alone overnight, for the maintainer to read.

## Deviations
