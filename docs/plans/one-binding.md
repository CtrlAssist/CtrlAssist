# One working out of which pads a start binds

## State

- **Status:** planned with the maintainer on 2026-12-25, by question and answer; the decisions below are theirs. All but the last step is built: the daemon publishes a pad's place in the order the pads connected; the rule is `ctrlassist_protocol::binding`, which the daemon binds by; and the window, the tray and the terminal interface call it, their own copies gone. The architecture and the idea say so already.
- **Branch:** `refactor/one-binding`, from `main` as of [#156](https://github.com/CtrlAssist/CtrlAssist/pull/156)'s merge.
- **Next action:** CI's verdict on the tests that make pads, which were not run here, and the maintainer's look at the terminal interface's Ready and Waiting. Then this plan retired.

## Goal

Which pad each part of a profile gets when it starts is the daemon's to decide, and three clients show it before it happens: the tray's tooltip and menus, the window's dropdowns and its Ready and Waiting, and the terminal interface's picks. Each wrote the rule for itself, and they don't agree.

This plan writes the rule once, in the protocol crate, for the daemon and every client, and has the daemon publish the one thing the clients lacked to follow it exactly. [The idea](../ideas/clients-still-to-share.md) asked for the clients' half of that.

## What is there now

Four implementations of the binding:

| Where | What |
|---|---|
| the daemon, `setups.rs` | `bind`, at a start; `ready`, for a profile that starts by itself; `rebind`, for a running setup taking a change. The one that counts. |
| the tray, `tip.rs` and `menu.rs` | `bind`, `ready`, `names`, `named_exactly`; `wanted`, `pads_taken`, `pads_meant`, `picked_pad`, `pick` |
| the window, `status.rs` and `profiles.rs` | `bind`, `taken`, `meant`, `names`, `wanted`, `named_exactly`, `of`; `pad_parts`, `pads_taken`, `pads_meant`, `picked_pad`, `change_places` |
| the terminal interface, `view.rs` and `app.rs` | none of the binding; `pad_named` and a pick of its own in `picked` |

Where they differ:

- **The order of a model's pads.** The daemon gives a part named by model the first pad of the model to have connected (`Book::fitting`, by a count of connections it keeps for each pad). It doesn't publish that count, so the tray and the window go by the order the pads are published in, by id. With two free pads of one model, a menu can show one and a start take the other.
- **The terminal interface's pick** isn't the rule of `swap_cases.txt`, which the tray and the window are each tested against. For a part named by model it takes the first listed pad of the model, whatever a start would give it, and a part whose pad is picked is always given the other's or left to choose.
- **The terminal interface has no Ready,** showing every profile that isn't running, isn't wrong and has its pads as `Stopped`.
- **Which pad an id means.** The daemon and the protocol crate's `PadRef::matches` compare ids as `PadRef::is_same_id` does; the tray's and the window's `names` compare them as text.

## Decisions

- **The rule is in the protocol crate, and the daemon uses it too.** A module of pure functions beside the profile schema they read: no session, nothing awaited. The daemon's start gives it its book's pads and a client gives it a snapshot's, so there is one statement of the two passes for all four. Nothing checks a rule written twice but a cases file; written once it needs none to agree with itself.
- **The daemon publishes the order it binds by.** A pad's published state gains the count of connections at which it last connected, lower being earlier, which is what `Book::fitting` sorts by. It is absent while the pad isn't connected, as a pad's `bus` is. The clients bind by it, and so name the pad a start takes.
- **What moves is everything the tray and the window both have:** the binding, the pad each part has while its setup runs (`taken`), the pad to show for a part that has none (`meant`), a pick worked into a profile's values, and whether a profile could start now (`ready`).
- **A profile's status word stays each client's own.** The window has states the others lack (Saving, Applying, Unfinished). Each works out Ready from the shared `ready`.
- **The terminal interface moves onto all of it.** It shows Ready and Waiting where it showed Stopped, and its pick is the shared one.
- **`swap_cases.txt` moves with the rule** and is run once, against the one implementation. Each client keeps a test that its pick reaches it.

## Steps

Each step is a commit that passes `prek run -a`. The tests that make pads run in CI.

1. **The daemon publishes a pad's connection count.** The field in `payload::Pad`, set from the book's row. The architecture's account of a pad's state follows. Verified by the book's tests of two pads of a model connecting in turn, and the SDK's hand-written pad payloads given the field.
2. **The binding in the protocol crate, and the daemon on it.** The two passes as one function, with tests of its own; the daemon's `bind` and `ready` call it, keeping their refusals. `rebind` keeps what is its own, which pads a running setup keeps, and calls it for a part found a pad as at a start. Verified by the daemon's start tests unchanged.
3. **`taken`, `meant`, `ready` and the pick,** over a pad list, the setups, a preset's fields and a profile's values, with `swap_cases.txt` moved beside them and run there.
4. **The window on them,** its copies and its run of the cases gone.
5. **The tray on them,** likewise.
6. **The terminal interface on them:** Ready and Waiting, and the shared pick. Verified by its view and app tests, with a case its old pick got wrong.
7. **The plan retired.** The architecture's account of the tray's pick is made the rule's own, and the idea cut down to the device crate the window links, as the clients move.

One thing changes on a screen: the terminal interface's status column, which the maintainer looks at once. Nothing is owed on hardware.

## Not in it

- **Whether a profile's virtual pads can be made,** which the daemon's `ready` also asks and no client's does.
- **`rebind`'s own rule,** which pads a running setup keeps through a change.
- **A shared status type.**

## Answered

By the maintainer, 2026-12-25.

- **Where the rule lives:** the protocol crate, with the daemon on it too.
- **The order:** the daemon publishes it, as `connection` on a pad, absent while the pad isn't connected, as its `bus` is.
- **The terminal interface:** all of it, Ready and Waiting and the shared pick.
- **What moves:** the binding, `taken`, `meant`, the pick and `ready`; no shared status type.
- **Pull requests:** one.

## Deviations

- **A part that is found a pad after its setup started, and one a change left without, go by the rule too,** which the plan didn't list: the daemon had five uses of the order, not three, and `Book::fitting` is gone for the pads read as candidates.
- **The daemon keeps its refusals and its own check of the pads named exactly** in `bind`, `rebind` and `ready`, calling the rule for the pads it gives. Its `ready` asks whether a pad is closed now, where the book says what it last heard, so it stays apart from the clients' `is_ready`.
- **`picked_pad`, `pad_named` and `parts` moved too,** the tray and the window each having had them.
- **The terminal interface's statuses take the window's tones,** at the maintainer's word on 2026-12-25: Ready blue as Starting is, Waiting dim, and Held yellow where it was blue. Neither the window nor the tray has a mark for Ready or Waiting, so their marks stay blank.
- **The terminal interface's pick opens on the pad the part means,** as the window's dropdown shows it, where it opened on the first listed pad of a model.
