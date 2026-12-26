# A kept profile is the one that runs

## State

- **Status:** planned with the maintainer on 2026-12-25, by question and answer, while planning [the interface model](interface-model.md)'s requests. Nothing is built.
- **Branch:** `feat/kept-profile-runs`, next on the linear stack, on top of the interface model's requests (`feat/interface-requests`) as they stand, the tray and the window not yet moved onto the one asking, as the maintainer chose on 2026-12-26; not from `main`: the maintainer's stack is one line. It has no CI of its own until what is under it merges, or the workflow is taught to run for a stacked pull request.
- **Next action:** the first step, the update path read whole.

## Goal

A setup always runs its profile as the daemon keeps it. Whenever a profile is kept, by any client, or read again from a file changed by hand, the daemon has the setup running it take the change up: as it runs where it can, and by a restart where it can't.

Today the daemon only marks such a setup stale, and something else has to ask it to update. The window and the tray ask right after a change of their own; the terminal interface waits to be asked; and after a hand edit and a reload nobody asks, so the setup goes on running what is no longer kept until a person finds Update. Three clients each decide when a change takes effect, and one case has no client to decide it.

## What is there now

Read on 2026-12-25, in outline; the first step reads the update path whole.

- **One place hears that a profile changed:** `Reactor::profile_changed` in the daemon's `setups.rs`, called when a profile is put, deleted or read again. It compares the text kept with the text the setup took and publishes the setup's `stale`.
- **The update rpc** (`ctrlassist/rpc/setup/update`) takes the change up when asked with `apply`, replying whether it was disruptive and the setup's start number; without `apply` it only says what it would cost.
- **A client's part:** the tray kept a change and then asked for the update, as the interface model's request now does for every interface; the window's Update dialog and the terminal interface's Update row ask what it costs and then ask for it.

## Decisions

- **The daemon takes every kept change up,** from `profile_changed`, however the profile came to be kept. Nothing is left to a client, so it happens the same with no client running.
- **A profile kept short of its pads is not taken up.** It is kept as not set up, which a running setup can't become; the setup goes on as it was until the profile is whole again, as the clients have it today.
- **A profile deleted leaves its setup running** what it took, as now.
- **`stale`, the update rpc and the question of cost go from the protocol.** A setup runs what is kept, or says why it couldn't take it. No field or rpc is kept for an older client: the protocol's minor version moves.
- **Keeping a profile answers with what came of it for a setup running it:** nothing ran it, it was taken as it ran, or the setup was started anew, with its start number, so that the client that asked can say a restart once and tell it from news.
- **A change kept while its setup is starting or held is taken when the setup next can,** kept at once and owed until then; nothing is refused for when it was asked.
- **A change the setup can't take leaves it running what it had, and the setup says why,** in its published state, for as long as that holds; every interface lists it with what is amiss. The daemon tries again when the profile is next kept and when a pad connects. So a change can be prepared for a pad about to be turned on. It is said too in the answer to the client that kept it, and for a reload in what the reload reports.

## Steps

Each is a commit that passes `prek run -a`. The tests that make pads are CI's, which runs only for a pull request into `main`: this change to the daemon's start path isn't judged by them until the stack under it has merged, and it isn't to be merged before it is.

1. This plan, and the update path read whole: what an update does at each phase of a setup (starting, running, held, failed), and what it refuses.
2. The daemon takes a kept change up from `profile_changed`, for a put and for a reload. The update rpc still there, now with nothing left to do. Verified by the daemon's setups tests of an update, asked by a put instead.
3. Keeping a profile answers with what came of it; a reload's report says which setups took a change, which restarted and which couldn't.
4. `stale`, the update rpc and its cost removed from the protocol, the daemon and the SDK; the clients' uses with them. The architecture's rows.
5. The plan retired.

On a screen: the window's Update dialog and the terminal interface's Update row go, which the maintainer looks at once. Nothing is owed on hardware beyond a restart seen from a game, which the existing update already is.

## Open

- Nothing, as answered on 2026-12-26; what the first step's read of the update path turns up goes here.

## Deviations

None yet.
