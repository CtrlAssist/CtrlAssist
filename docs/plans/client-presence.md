# One link for every client, and each says it is there

## State

- **Status:** both spikes are run and written up, under Found and Found of one link, and the maintainer chose from them on 2026-12-24. On 2026-12-24 the maintainer chose to fold the move to one link in client mode into this plan, breaking changes being made anyway. Nothing else is built.
- **Built:** step 3. `link.rs` in the SDK is the link: the watch on the socket's directory, the open, and the session dropped as the daemon's token goes. The daemon's and the tray's mirrors, the rpcs and a pad's mirror follow whichever session the link has. The tray still serves on a second link of its own, and each client still opens a session to ask whether a daemon is there: both are step 4's. Passed here on 2026-12-24: every gate but the tests, and of the tests the SDK's own (30 in the crate, the 20 of its client and 3 of its profiles over a live or a stand-in daemon), the protocol's, the tray's and the window's. Not run here, the maintainer's own daemon being up: the tests that make pads, in the SDK, the command and the terminal interface.
- **Built:** step 4, the same day. The tray declares its settings, its rpcs and its token on its client's own session, which `DaemonClient::session` hands it; its second link, the session each client opened to ask whether a daemon was there, and `client_config_resilient` are gone. Whether a service is there is known from the link: no session once one was tried for, or a session whose daemon held no such token as it opened. The same gates and tests passed, with one of the daemon's own that used the removed config.
- **Open:** [#147](https://github.com/CtrlAssist/CtrlAssist/pull/147), a draft, pushed after step 3 so that CI's fast checks run; the tests that make pads run once it is marked ready.
- **Built:** steps 5 to 8, the same day. The key is in the protocol. The SDK declares a client's token (`DaemonClient::announce`, and `Presence::on` for the tray, which says so only once its rpcs are declared), keeps the list (`DaemonClient::clients`, `StateEvent::ClientsChanged`), and takes the tray for there while any tray's token is. The tray, the window and the terminal interface each say so; `ctrlassist/alive/tray` is gone. `mirror_pad` returns its mirror with no failure to handle, as the maintainer chose. The same gates and tests passed, with three new ones over a stand-in daemon.
- **Next action:** the maintainer's review of steps 5 to 8, then step 9, `status`, and step 10, the docs. Nothing is pushed past step 3 until the plan is built, as the maintainer chose.

## Goal

A client of the daemon can't tell which other clients are connected. The tray alone announces itself, by a liveliness token of its own; the settings window and the terminal interface announce nothing, so nothing can say that a window from before an upgrade is still open, or that two terminal interfaces are running. More kinds of client are coming: the terminal interface is to reach the window's features, and a web interface is thought of.

Every client that stays connected declares one token, of one form, that says its kind and its release. Any client reads the list.

And every client reaches the daemon as zenoh means a router's clients to: by one link in client mode. The clients are peers today only because a link in client mode can't be opened before the daemon is there, and that one choice is behind the tray's second link, the session each client opens only to ask whether a daemon is there at all, and the second link this plan would otherwise have given every client. The daemon is a router on one socket and nothing ever talks past it, which is zenoh's router and clients, not its peers. The first to use it is the diagnostic bundle from the command line, whose plan is on the `refactor/diagnostic` branch and waits on this one.

## What is there now

- **The tray's token** is `ctrlassist/alive/tray`, declared on a link in client mode that the tray opens while the daemon's token shows (`serve_while_daemon`), after its rpcs: a client that sees the tray alive must find them declared. The daemon, as the router, relays it.
- **The SDK's `TrayClient`** follows that one key as a service's lifetime (`LifetimeMirror`), asks the tray's `info` rpc for its release and the keys it publishes from a cache, and refuses an incompatible tray.
- **Every long-running client's own link** is a peer that only connects (`client_config_resilient`), so that it can be opened before the daemon is there. The tray's second link exists because what it serves had to be declared in client mode to be relayed.
- **The window** owns a name on the session bus and nothing on zenoh. **The terminal interface** has neither.

## Decisions

Asked of the maintainer, 2026-12-23: a token per running instance, the release in its key, the tray moved to it, and this plan before the bundle's.

- **The key is `ctrlassist/alive/client/<kind>/<instance>/<release>`.** `<kind>` is `tray`, `gui` or `tui`, and a later client's own word. `<instance>` is the id of the zenoh session that declares it, which is the instance's for as long as it lives. `<release>` is the client's release as written, checked to be a release before it is put in a key or taken from one.
- **The token is the whole of it.** No client serves an rpc to be listed, and what is known of one is in its key: a token that is there is a client that is there, with no second question to ask it.
- **The SDK declares it,** from the kind the client names as it connects, on the client's one link, and holds it in a handle whose drop withdraws it. A client can't forget its own form of the key.
- **One link in client mode for each client,** owned by the SDK. What a client declares, a token or the tray's rpcs, goes on it and is relayed. `client_config_resilient`, the tray's `serve_while_daemon` and its second link, and `LifetimeMirror::look_up` with its session go: the link being open is the daemon being there.
- **A link for each lifetime of the daemon,** chosen from what the second spike found. The SDK watches the socket's directory for the client's whole life. With no link it tries one that gives up at once, and on a refusal waits for the socket's file to appear and tries again. A link is dropped as the daemon's token goes from it, and the wait begins again; one that was let in by a daemon with no token, as one that is stopping, is dropped as the socket's file is made anew.
- **A refusal right after the file appeared falls back to zenoh's own retry:** one open told to keep trying, on a thread of its own, which is let in at zenoh's next try. It is the one place a timer of zenoh's is leaned on, for the instant between a socket bound and listened on, which 300 tries never hit.
- **A client makes the socket's directory if it isn't there,** the user's alone, so that there is always something to watch. The daemon finds it there as after any earlier run.
- **A client given a link by its caller keeps that one,** as a command does that opened its own to fail at once: nothing is watched or reopened for it.
- **A command that runs once declares none.** Each `ctrlassist pads`, and each press of Tab, would send every client two events for nothing. What ran a report says so in the report.
- **The tray's old token goes, and its new one keeps the old one's promise:** declared after its rpcs, on the link they are on. `TrayClient` follows `ctrlassist/alive/client/tray/**` as the tray's lifetime, there while any tray's token is. Its `info` rpc stays whole: beside the settings file it lists the keys a client hydrates from.
- **The list is mirrored like the rest:** the SDK keeps the tokens under `ctrlassist/alive/client/**` and says when they change, and a session opened for one question can ask for them and know when it has them all, as `status` asks for the daemon's.
- **No compatibility with the old key.** It is a change of what the clients agree on, so a `feat`, and a tray of the release before is refused by its release already.

## Steps

1. **A spike: which link a token must be declared on.** Done; see Found.
2. **A spike: the wait and the restart.** A link in client mode opened before the router, on a thread of its own: whether it returns as the router comes, and what becomes of it if the client leaves first. The socket file watched for, and a link opened as it appears: what a file left by a daemon that died does, and whether a link opened the moment the file appears can be too early. A router gone and back under a link in client mode: whether the link redials, and whether its token and its subscriptions are there again without being declared again. Found, and the maintainer's reading.
3. **The SDK's link.** One link in client mode, waited for and kept by what step 2 found. The mirror and the rpcs on it. Tests over a live daemon: a client started first, a daemon restarted under it, a client leaving while it waits.
4. **The tray on it.** Its rpcs and settings declared on the SDK's link; `serve_while_daemon`, `look_up` and `client_config_resilient` removed.
5. **The key.** In the protocol: the kinds, the key made from its parts and parsed back, the expression for all of them and for one kind. Tests: there and back; a release that isn't one refused.
6. **Presence in the SDK.** Declaring, on the one link; the mirrored list and its event; the one question for a command. Tests over a live daemon: two instances of one kind both listed, each with its release; one leaving is gone from the list; all gone when the daemon is.
7. **The tray's token** by the SDK, the old key removed from the protocol, `TrayClient` on the new expression. The tests that stand in for a tray declare the new one.
8. **The window and the terminal interface** name their kinds. The window's About row for the tray reads as before, from the list.
9. **`ctrlassist status` lists the clients:** each kind with its release and how many, in words, and one object each under `clients` in `--json`. Tests over a live daemon with stand-in clients. `just docs-gen` if the reference changes.
10. **The docs:** the control plane's key table, and what it says of the tray's token, of clients that keep trying to connect and of the session opened for one question; Found, moved to the architecture under what the platform does; the spike's test deleted; the guide where it names the old key, if it does. The plan retired in the PR's last commit.

Nothing here needs a pad. The spikes are run on this machine; the rest is covered by tests over a live daemon. Before it merges, the maintainer's own session through a daemon's restart, a suspend and a log out, with the tray, the window and the terminal interface open: what the tests can't stand in for.

## Found

Seen on 2026-12-23 with zenoh as pinned, by `presence_spike.rs` in the protocol crate's tests: a bare router on a temporary socket for the daemon, sessions opened as a long-running client's own link is (a peer that only connects) and as a command's is (client mode).

| A token declared on | A session that asks is told of it | A peer's subscriber hears it |
|---|---|---|
| a peer's link | yes | no, neither as it is declared nor as history, nor its going |
| a link in client mode | yes | yes, both ways |

- **A router relays a client's token to peers and doesn't relay a peer's.** So the window and the terminal interface, whose own links are peers, can't announce on them: every other long-running client reads by a subscriber. This is why the tray opens a second link, and the same is needed here.
- **Reading needs nothing new.** A peer's subscriber hears a token on a client link as it comes and as history, so the SDK's mirror reads the list on the link it has.
- **A peer's token declared before the router is told once the router is there,** within two seconds of it. It doesn't help, a subscriber still not hearing it.
- **Gossip changes none of it.** Asked for by the maintainer and run the same day: with `scouting/gossip/enabled` on in the router and in every session, each line of the table and of this list came out as without it. A peer here listens nowhere, so gossip gives the others nothing to connect to, and the router still doesn't pass one peer's token to another.
- **This is zenoh as it is meant, not a fault.** A router takes peers joined to it for able to reach each other, and passes nothing between them; they are meant to learn of each other from its gossip and connect directly, which ours can't, listening nowhere. zenoh's guides for earlier releases give two ways for peers that can't reach each other: the router's `peers_failover_brokering`, or client mode for the one that must be relayed. The first was removed on purpose by zenoh's Regions work ([its issue 2224](https://github.com/eclipse-zenoh/zenoh/issues/2224), closed as done on 2026-04-01, which lists the removal among its breaking changes and points to "multiple peer subregions" in its place): in 1.10.2, pinned here, the setting is read, warned of and without effect. That leaves client mode, or a subregion for each peer.
- **A client's own link in client mode would do both jobs, and can't be opened before the daemon.** Asked about by the maintainer and run the same day, the own link set to client mode with everything else as it is: with a router there first, its token is told, heard by another such link's subscriber, heard as history and heard going, all on the one link. With no router, `zenoh::open` never returns, and a time limit put on it never runs either, so the open holds its thread. This is what `client_config_resilient` already says of client mode, still true in 1.10.2. So one link would serve only a client that knows the daemon is there before it opens anything, which today it learns from its peer link.
- **What a second link costs,** from the processes running on this machine: the tray, which holds two sessions, had 39 threads and 21 MB resident; the terminal interface, which holds one, 40 threads and 18 MB. zenoh's threads are the process's and not a session's, so a second link is a socket and a few megabytes at most.
- **Not tried:** a subregion for each peer (`gateway.south`), which zenoh now points to. A subregion is an entry of the router's own settings, matched by a peer's id, mode or region name, and our clients come and go with ids of their own, so each would need a region name of its own and the daemon an entry for it before it connects.
- **The spike is held to five seconds a run,** at the maintainer's word: over a Unix socket what is coming comes in milliseconds, so it waits a third of a second for each thing and takes what hasn't come as not coming. An earlier form of it waited three seconds for each, and also took the router away and brought it back, which this one doesn't: the peer redialed, and its token was told again, later than 3 seconds and within 30.

## Found of one link

Seen on 2026-12-24 with zenoh 1.10.2, by `link_spike.rs` in the protocol crate's tests, run three times with the same answers; a bare router on a temporary socket for the daemon, each test held to five seconds.

**Waiting for a daemon that isn't there yet**

- **A link told to keep trying returns open once the router comes,** opened on a thread of its own, since the open holds its thread. It comes back at zenoh's next try and not at the router's coming: zenoh tries again after a second, then two, then four at most, a setting of its own (`connect/retry`). With that set to 50 ms it returned within a millisecond of the router.
- **The socket's file appearing is an event,** heard by a watch on its directory. A link that gives up at once, opened the moment the file was heard, was let in every time: 300 of 300, in 3 ms at the middle and 12 at most. The file is made as the socket is bound and the router listens on it in the same call, so a link opened in between would be refused; none was.
- **A file left by a router that died** is still there, and a link to it is refused at once. A router starts over it all the same, zenoh keeping a lock file beside the socket and making the socket's file anew, which the watch hears as the file going and coming. A router that closes takes its file away, and that is heard too.

**A daemon gone and back**

- **Every link in client mode redials by itself,** one told to give up at once included: that setting is of the first open alone. Nothing closed, opened or declared again by the client.
- **Its token and its subscriptions are there again without being declared again.** Another client hears the token go as the router goes and come as it is back; the client hears the router's own token go, within a millisecond, and come; each once more and no oftener.
- **How soon is zenoh's timer again:** a second after the router went, in what was seen, the router having been back for half of it; 11 ms after it was back with the retry set to 50 ms.

**Asking and subscribing on one session,** found while step 4 was built, by the same file:

- **A session asked which tokens there are right after it subscribed to them is told there are none,** 10 times of 10, wrongly: the token was there. Asked a third of a second later it is told rightly. `status.rs` already said as much of the daemon's token.
- **Asked first and subscribed after, both are right,** 10 of 10: the token is told, and the subscription made after still hears it.
- **So the question is asked as a session opens, before anything subscribes on it,** by the link, of every token at once; each mirror reads its own from the answer. That is what let the session opened only to ask go.

**What it leaves to choose,** between two ways that both work:

| | The link for the client's life | A link for each lifetime of the daemon |
|---|---|---|
| Waits for the daemon by | a blocked open on a thread of its own | a watch on the socket's directory, then an open that gives up at once |
| After a restart | zenoh redials | the link is dropped as the daemon's token goes, and the watch is waited on again |
| How soon | zenoh's retry: up to a second, then up to four, or as short as it is set | milliseconds, by the event |
| Timers | zenoh's own, none of ours | none |
| Code of ours | least | the watch, and its directory not being there yet |
| Fits the SDK as it is | its mirror already makes its subscriptions anew for each lifetime, which a link that brings them back by itself would have to be squared with | a new link for each lifetime is that same rule, one level down |

## Not in it

- **A page that shows the list.** `status` and the bundle read it. The window's About and the terminal interface naming clients other than the tray comes with the terminal interface's parity work, as the maintainer chose.
- **A web interface's kind,** which comes with it.
- **Anything a client says beyond kind and release,** such as its session's type or its settings file.

## Answered

By the maintainer, 2026-12-23 and 24.

- **The move to one link in client mode is in this plan,** on this branch, and not a plan of its own.
- **The wait and the restart are spiked both ways before either is chosen.**
- **Chosen:** a link for each lifetime of the daemon, by the socket's watch; zenoh's retry behind a refusal at the file's appearing; the client makes the directory; step 3 alone before the next review.
- **`status` lists the clients,** in this plan.
- **The window and the terminal interface show the other clients later.**
- **A command that runs once declares no token.**
- **The kinds' words** are `tray`, `gui` and `tui`, as the crates are named; nobody objected.

## Deviations

- **Steps 6 to 8 are one commit:** the tray's lifetime following the new key, the tray declaring it and the old key's removal don't pass the gates apart.
- **A client says so by `announce`, after it connects,** and not by naming its kind as it connects: the tray has to say so on the session it serves on, after its rpcs, which only it knows the moment of. So there are two ways in, `DaemonClient::announce` for a client that only reads and `Presence::on` for one that serves.
- **The list a followed link keeps comes from its subscription alone,** and not from what the daemon held as the session opened: a token that went between that question and the subscription would be listed until the daemon's next lifetime, nothing saying it went. A command's client, over the session it opened itself, does start from that answer, being read once and at once.
- **The About page's line for the tray names the new key,** `ctrlassist/alive/client/tray/**`, which the screenshot of that page doesn't show yet.

- **`serve_while_daemon` stays, on the client's session:** the plan had it removed with the tray's second link. What it does, serve while a daemon is there, is still the tray's to do; what went is the link it opened.
- **`DaemonClient::session` is new and public,** for a client that serves something itself, which today is the tray. It hands over zenoh's own session, as `with_session` already takes one.
- **`look_up` is gone from both clients** with nothing in its place to call: presence is known from the link by itself. A client over a session its caller gives must be given it before the caller subscribes to liveliness on it.

- **One `unsafe` call in the SDK,** in `link.rs`: tokio takes a descriptor to wait on only through `AsyncFd::register`, its safe form being deprecated as unsound. The descriptor is the watch's own. The other way was a thread that polls, as the daemon's watch on logind's seats is built, with a second descriptor to wake it as the link is dropped.
- **An rpc asked with no link waits for one** for as long as a call already gives a service to be found in, two seconds, and is then unavailable: a client that asks as the daemon starts was answered before, and still is.
- **A pad's mirror follows the link too,** which the plan didn't say: kept through a daemon's restart, it is subscribed again on the next session. `mirror_pad` no longer fails where it couldn't subscribe; it says so in the log and tries on the next session.
- **The tests that proved a dropped client lets go of its link counted the daemon's peers,** which a client in client mode isn't: one of them passed with nothing behind it once the link changed. They count the daemon's links now.

- **The plan grew on 2026-12-24** from the token alone to the link it is declared on, after the first spike found that a client's own link can't carry it and a second showed that a link in client mode carries everything. The decision that the SDK would open a second link for the token, written on 2026-12-23, is replaced by one link.
