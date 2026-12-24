# Keeping the input thread's memory out of swap

When a machine runs short of memory, the kernel puts pages that weren't used lately out to swap, and drops pages of programs it can read back from their files. Nothing exempts the daemon. If a page the input thread needs is out, the next event waits for it to be read back, and where the wait is long the kernel's buffer for the pad overflows and events are lost. The daemon then reads the pad's state again, so nothing stays held, but the player has a hitch or a missed tap.

The daemon could lock what the input thread uses into memory (`mlock`, or `mlockall` with `MCL_ONFAULT` for what it has touched). It would help every package.

**What was measured.** With the AppImage's spike, on 2026-12-23, in a virtual machine, driving a stick 1000 times a second with all of the user's memory pushed out once a second, which is far harsher than a game. The daemon ran from the disk, as a package's does:
- With swap on a disk, two runs of three lost 2 and 4% of the stick's events. The third lost none, and its slowest took 97 ms.
- With compressed swap in memory (zram), none was lost, and the slowest took 1.5 to 3.1 ms.

The bench's own memory was pushed out too, so not all of the loss is the daemon's.

**Not known.** Whether locking ends it: it wasn't tried. How much there is to lock, the daemon's other threads being in the same process. Whether it fits a user's limit on locked memory (`RLIMIT_MEMLOCK`, 8 MB by default), or needs the packages' drop-in to raise it as it does the real-time one.

**Why deferred.** Nobody has reported it, and a machine that swaps this hard stutters in the game as well.

**Would bring it in.** A report of lost or late input on a machine short of memory with swap on a disk; or a wish to hold the latency tail down under load, with [real-time scheduling](../concerns/realtime-refused.md).
