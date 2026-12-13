# A stream's pad the daemon never hears of is never answered for

A streaming host that asks the daemon about a client's pad keeps the pad from the game until it is answered ([the stream protocol](../book/src/reference/stream-protocol.md)). The daemon answers once its book knows the pad, which it learns from udev and not from the host's asking, so that the answer is about the pad the book will go on hearing of. Nothing ends the wait. A pad the host asked about that udev never announces to the daemon, or that the daemon takes for no pad of its own to use, is held back from the game for as long as the stream's connection lasts.

Seen where it would be: a host's pad the daemon sets aside. The daemon leaves alone the pads its tests make unless told otherwise, and its own virtual pads, and a host that asked about either would wait. Neither is a pad a host makes for a client. Not seen with a pad udev failed to announce.

**Risk.** Low. It takes the daemon running and reachable, and a pad it never lists; then that controller does nothing in the stream until the stream is started again or the daemon stops, which gives every pad back. With no daemon, or a daemon that has gone, the host keeps nothing back.

**Mitigation.** None in the daemon. The host's own log says a pad was held back for the remapper and that none has answered.

**Closes when.** The daemon answers `keep` for a pad it was asked about and has set aside, and the host, or the protocol, bounds the wait for one udev never announces by something other than a clock of the daemon's: the pad's nodes being handed over is word enough that it is there.
