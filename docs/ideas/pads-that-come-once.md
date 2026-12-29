# Pads that come once

A game-streaming host makes a virtual pad for each pad of a client's, and the daemon remembers every one as a pad of its own. On the maintainer's machine on 2026-12-28, 27 of the 32 remembered pads were Moonshine's, from 8 sessions: each is told apart by where it is plugged in, `port:28de:11ff:moonshine/<user>/<session>/uinput<n>`, and the session's part is new each time, so none of them is ever seen again. The list fills with pads that no profile can usefully name, since the next session's pad is another.

Forgetting one takes a press and asks nothing, which makes the clearing bearable. It doesn't stop the list filling.

**What could be done.**

- **One pad across sessions:** tell such a pad apart by what stays the same from one session to the next (its model and its place among the session's pads), so a profile can name "the stream's first pad".
- **Not remembered at all:** a pad whose identity can't recur is shown while it is connected and dropped when it goes, unless a profile names it.
- **In Moonshine:** a stable name for a client's pad, from the client and the pad's index, which would also help anything else that tells pads apart by where they are plugged in.

**Why deferred.** Which of the three is right depends on what a profile should mean by a streamed pad, and that hasn't been played with enough to say.

**Would bring it in.** Wanting a profile to keep working across streaming sessions, or the list filling up again faster than it is worth clearing by hand.
