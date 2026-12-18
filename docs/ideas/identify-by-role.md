# Identify a pad by its part

A pad picked for a part of a profile is identified as the pick is kept, so the pick can be checked against the pad in hand. That says which pad, and not which part: a pick that makes two pads change places signals the one picked alone, and the other's new part is left to follow from it.

Each pad could say its part instead: one pulse of its buzz and one blink for the profile's first part, two for its second, and so on, for every pad of the profile after a pick, or asked for from a running profile's row. Then a look at each pad would say who is the primary and who assists, with no menu open.

**Why deferred.** `identify` takes a duration and what to tell the pad by, and has no count: the request, the input thread's blinking and a free pad's would each take one. Counted pulses are hard to read on a pad with only rumble, and a third of a second per pulse makes a third part's signal two seconds long. The maintainer chose the picked pad alone on 2026-12-18, when identifying on a pick was built.

**Would bring it in.** People who can't tell, after a pick that swapped two pads, which is now which.
