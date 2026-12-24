# A client could stay listed after it has gone

The list of connected clients is each session's set of liveliness tokens. In zenoh 1.10.2 the router sends a new session the tokens it already holds after releasing the lock it read them under. Another client's token withdrawn at that moment can reach the new session before the token's own declaration does, and the declaration then puts back a client that has gone. It would stay in that session's list until the session ends, which is at the daemon's next restart.

This was read in zenoh's source during a review of the change. It was not seen: 200 clients connecting while four others came and went left no stale entry.

**Risk.** Low. `ctrlassist status` and the diagnostics bundle would name a client that isn't there. Nothing acts on the list: the tray's presence, which the window does act on, ends with the tray's lifetime and not with the list.

**Mitigation.** None. A command reads the list on a session of its own each time, so the stale entry is one long-running client's and not everybody's.

**Closes when.** It is seen, which would make it worth working around; or zenoh sends a session its history under the lock.
