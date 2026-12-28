# A state for a daemon that doesn't answer, in place of a wait

While a client's connection hasn't found out whether anybody is at the socket, a call waits up to two seconds for it, the protocol's own time for a service to be found. That happens when something accepts the socket connection and is slow to admit the zenoh session, as a daemon that is stalled. It is the one duration the connection adds, and it is in the [SDK's table of them](../../crates/ctrlassist/README.md#durations).

The idea is a third state beside "connecting" and "no daemon": somebody is there and hasn't answered. A call made in that state would fail at once as unavailable, and the wait would go.

**Why deferred.** The wait reuses an existing limit and is rarely met. Without it, the first call to a daemon that is merely slow to start would fail where it now succeeds, unless that state waited on zenoh's own ten seconds.

**Would bring it in.** A client that needs to tell "starting" from "stalled", as a window that shows which; or the two seconds being found too long or too short in use.
