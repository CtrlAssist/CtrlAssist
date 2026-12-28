# The SDK depends on three things zenoh does and doesn't promise

A client's connection to the daemon is built on what zenoh 1.10.2 was seen to do, and read to do in its source, in three places where its documentation promises nothing. Each is in [the architecture](../architecture.md#a-router-and-its-clients) with how it was seen.

- **The answer to a liveliness query ends after the subscription's history has arrived.** A session's set of tokens is taken as whole at that moment. If a release delivered the two out of order, a client could read a daemon or a tray as absent that is there, until the token's next change.
- **A token that came by a subscription is reported gone when the session's link is lost.** A killed daemon is noticed by it. A token learned only from a query's answer is not reported gone, which is why the SDK subscribes with history and uses the query only for its end.
- **A lost link is reported before the calls pending on it are ended.** A call to a killed daemon fails as `Error::Gone` by it, and not as one that wasn't answered. This one comes through `link_events_listener`, which is part of zenoh's unstable API.

**Risk.** Low while zenoh is pinned: `zenoh-ext` is held to `~1.10` in the workspace for its unstable API. Medium at each upgrade of zenoh's minor version.

**Mitigation.** One SDK test holds zenoh to each: `zenoh_has_told_a_session_its_tokens_by_the_time_it_answers_which_there_are`, `a_daemon_that_dies_is_gone_to_a_client_that_found_it_there` and `zenoh_says_a_link_is_lost_before_it_ends_what_was_asked_on_it`. A release that changes one fails that test by name.

**Closes when.** zenoh documents each as its behavior, or gives a liveliness subscriber a marker for the end of its history and a stable way to hear of a lost link.
