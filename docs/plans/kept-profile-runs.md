# A kept profile is the one that runs

## State

- **Status:** planned with the maintainer on 2026-12-25, by question and answer, while planning [the interface model](interface-model.md)'s requests. Nothing is built.
- **Branch:** `feat/kept-profile-runs`, next on the linear stack, on top of the interface model's requests (`feat/interface-requests`) as they stand, the tray and the window not yet moved onto the one asking, as the maintainer chose on 2026-12-26; not from `main`: the maintainer's stack is one line. CI runs for it all the same, the workflow having been taught to run for a pull request into any branch.
- **Next action:** `stale`, the update rpc and its cost removed, with the window's Update dialog, the terminal interface's Update row and `ctrlassist update`, as a pull request of its own at the top of the stack: the daemon's tests drive an update through that rpc and are rewritten first. Built: a put has the setup running its profile take the change up, and answers with what came of it; a busy setup owes the change; and a setup says why it runs another text than is kept.

## Goal

A setup always runs its profile as the daemon keeps it. Whenever a profile is kept, by any client, or read again from a file changed by hand, the daemon has the setup running it take the change up: as it runs where it can, and by a restart where it can't.

Today that is so for a reload and not for a put. A reload already sets each running setup whose profile it found changed to taking it up, with nobody asking. A put only marks the setup as running another text than is kept, and the client that put it asks for the update: the window and the tray right after a change of their own, the terminal interface when the person asks. So the same change takes effect at once from a file and only when a client says so from an interface.

## What is there now

Read whole on 2026-12-26, in the daemon's `setups.rs` and `reactor.rs`. The plan's first account, that nobody takes a reloaded change up, was wrong, and was said to the maintainer so; this is as the code has it.

- **The update,** `Reactor::update`, is one path with two askers, `Updating::Client`, owed an rpc's reply, and `Updating::Reload`, the daemon itself, which logs what came of it.
  - It refuses a profile no longer kept, one that is wrong, and one that would leave a Steam Controller to games.
  - A setup that is running or held, has the virtual pads the new profile makes and hides its pads the same way takes the change as it runs: its pads are bound again, any it brings are opened off the reactor, and the input thread is handed the graph.
  - Any other running or held setup is stopped and started again, and a failed one cleared and started afresh.
  - One that is starting, stopping, restarting for an earlier change or taking one is refused as busy, saying which.
  - Asked without `apply` it changes nothing and says which of the two it would be.
- **A reload** (`Reactor::reload`) calls `update_reloaded` for the profiles it found changed, which runs that update as `Updating::Reload` for each that has a setup, and reports their names as `updating`. One it couldn't update stays as it runs, and the log says why.
- **A put** (the profile rpc in `reactor.rs`) keeps the profile and calls `profile_changed`, which only works out and publishes `stale`.
- **`stale`** is published by `profile_changed`, called after a put, a delete and a reload: the text kept is another than the text the setup took.
- **A client's part:** the interface model's request for keeping a change asks for the update after it, as the tray's did; the window's Update dialog and the terminal interface's Update row ask what it costs and then ask for it, for a setup left stale.

## Decisions

- **The daemon takes every kept change up,** a put as it already does a reload, by the one update path with the daemon as its asker. Nothing is left to a client, so a change takes effect the same however it came to be kept.
- **A profile kept short of its pads is not taken up.** It is kept as not set up, which a running setup can't become; the setup goes on as it was until the profile is whole again, as the clients have it today.
- **A profile deleted leaves its setup running** what it took, as now.
- **`stale`, the update rpc and the question of cost go from the protocol.** A setup runs what is kept, or says why it couldn't take it. No field or rpc is kept for an older client: the protocol's minor version moves.
- **Keeping a profile answers with what came of it for a setup running it:** nothing ran it, it was taken as it ran, or the setup was started anew, with its start number, so that the client that asked can say a restart once and tell it from news.
- **A change kept while its setup is starting or held is taken when the setup next can,** kept at once and owed until then; nothing is refused for when it was asked.
- **A change the setup can't take leaves it running what it had, and the setup says why,** in its published state, for as long as that holds; every interface lists it with what is amiss. The daemon tries again when the profile is next kept and when a pad connects. So a change can be prepared for a pad about to be turned on. It is said too in the answer to the client that kept it, and for a reload in what the reload reports.

## Steps

Each is a commit that passes `prek run -a`. The tests that make pads are CI's, which judges this pull request though it is stacked.

1. This plan, and the update path read whole, which is the account above.
2. A put takes its change up as a reload does. A setup that is busy owes the change and takes it when it next can, where a reload's is dropped with a line in the log today; the same for a reload. The update rpc still there, with nothing left for it to do. Verified by the daemon's setups tests of an update, asked by a put instead.
3. Keeping a profile answers with what came of it; a reload's report says which setups took a change, which restarted and which couldn't.
4. `stale`, the update rpc and its cost removed from the protocol, the daemon and the SDK; the clients' uses with them. The architecture's rows.
5. The plan retired.

On a screen: the window's Update dialog and the terminal interface's Update row go, which the maintainer looks at once. Nothing is owed on hardware beyond a restart seen from a game, which the existing update already is.

## Open

- Nothing, as answered on 2026-12-26; what the first step's read of the update path turns up goes here.

## Deviations

- **A put's answer came with the put taking its change up,** in one step where the plan had two: a client that kept a change and then asked for the update would have found the setup busy taking the first. So the interface model's request no longer asks for it, and the window's own keeping of a change doesn't either.
- **What a put says of a change not taken is the refusal an update would have been given,** its code and its words, so that a client can still go by the code.
- **A busy setup owes the change,** as decided: the daemon's own asking isn't refused as a client's still is, the put says `owed`, and the setup takes the change once it has started or finished taking an earlier one. It is asked again too at each pad that comes or is opened to the daemon's user, which is when a change refused for the want of a pad can be taken.
- **Not asked again when a pad is let go by another setup stopping,** which is no pad coming: a change refused because a pad was in use is taken when the profile is next kept or a pad next comes. Open, whether a setup's stopping should ask too.
- **Why a setup runs another text than is kept is published as `behind`,** beside `stale` until that goes: the profile is gone, or kept short of its pads; what the setup is on its way to; or the refusal's own words. Every interface says it first among what is amiss, "Runs an older version: …", through the interface model.
- **The update rpc is still called by the window's Update dialog, the terminal interface's Update row and `ctrlassist update`,** for a setup left running another text than is kept, which a busy one still can be; they go with the rpc.
- **`ctrlassist profile put` says what keeping the profile did to a setup running it,** in the words `ctrlassist update` had: applied without a game noticing, restarted, or kept with its setup running what it had and why. Nothing for a profile nothing runs.
- **The SDK's tests of an update asked after a put read the put's answer in its place;** those that ask what an update would cost only to wait for the daemon's turn are left until the rpc goes.
