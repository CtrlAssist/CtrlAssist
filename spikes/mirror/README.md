# Spike: a pad's state out of the input thread

Throwaway code for the last step of [the GUI plan](../../docs/plans/gui.md), the live view of a pad. The plan asks what must be shown before that step is designed: that a pad's state can be sampled at a display's rate, only while a client asks, from a copy the input thread writes without waiting. Its findings are in the plan, under "Spike: a pad's state out of the input thread".

It makes no pad, real or fake, and opens no window. The input thread is stood in for by a thread that steps the bench's graph a thousand times a second; the daemon by a zenoh session as the daemon's is, a router on a Unix socket in a temporary directory; and a client by this program run again as a child, a connect-only peer as every client is, so that it can be stopped or killed under the daemon's stand-in.

## What it runs

| Part | Asks |
|---|---|
| `slot` | What offering a state costs the thread that offers it: a flag read and found off; a put into a one-slot mailbox as the device crate's is for a pad's output, read by a sampler at a display's rate; and a put that also wakes a taker. Flat out against a reader that never stops, whether a state is ever read torn. |
| `matching` | Whether the daemon can tell that a client subscribes a pad's key, from a publisher's matching status: one pad's key and every pad's, a client that undeclares, one that closes its session, one that is killed, one that is stopped. |
| `pacing` | What reaches a client and what it costs each side, with a pad at 1,000 frames a second: the latest state each time the last publish has returned, as the architecture describes; the latest every frame of a display by a clock of the daemon's; and the latest when the client asks, every frame of its own display. Each as the slot's 136 bytes and as JSON, which every other payload of the protocol is. |
| `stall` | What a client that stops reading for three seconds does to the daemon's publish, to its memory and to another client, under each of zenoh's two congestion controls, and what the stopped client is handed when it reads again. |

## Running it

From this directory:

```fish
nix develop ../.. -c cargo run --release
```

It prints its tables to standard output, about a minute and a half for all four parts; a part's name as the one argument runs that part alone. The times are of a machine of ordinary scheduling: nothing here asks for real-time priority, which the input thread does.

Deleted by the build step that carries a pad's state to a client.
