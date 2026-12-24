# Every client says it is there

## State

- **Status:** the spike of step 1 is run three ways, with and without gossip and with a client's own link in client mode, and written up under Found. Nothing else is built.
- **Next action:** the maintainer's reading of Found, then step 2.

## Goal

A client of the daemon can't tell which other clients are connected. The tray alone announces itself, by a liveliness token of its own; the settings window and the terminal interface announce nothing, so nothing can say that a window from before an upgrade is still open, or that two terminal interfaces are running. More kinds of client are coming: the terminal interface is to reach the window's features, and a web interface is thought of.

Every client that stays connected declares one token, of one form, that says its kind and its release. Any client reads the list. The first to use it is the diagnostic bundle from the command line, whose plan is on the `refactor/diagnostic` branch and waits on this one.

## What is there now

- **The tray's token** is `ctrlassist/alive/tray`, declared on a link in client mode that the tray opens while the daemon's token shows (`serve_while_daemon`), after its rpcs: a client that sees the tray alive must find them declared. The daemon, as the router, relays it.
- **The SDK's `TrayClient`** follows that one key as a service's lifetime (`LifetimeMirror`), asks the tray's `info` rpc for its release and the keys it publishes from a cache, and refuses an incompatible tray.
- **Every long-running client's own link** is a peer that only connects (`client_config_resilient`), so that it can be opened before the daemon is there. The tray's second link exists because what it serves had to be declared in client mode to be relayed.
- **The window** owns a name on the session bus and nothing on zenoh. **The terminal interface** has neither.

## Decisions

Asked of the maintainer, 2026-12-23: a token per running instance, the release in its key, the tray moved to it, and this plan before the bundle's.

- **The key is `ctrlassist/alive/client/<kind>/<instance>/<release>`.** `<kind>` is `tray`, `gui` or `tui`, and a later client's own word. `<instance>` is the id of the zenoh session that declares it, which is the instance's for as long as it lives. `<release>` is the client's release as written, checked to be a release before it is put in a key or taken from one.
- **The token is the whole of it.** No client serves an rpc to be listed, and what is known of one is in its key: a token that is there is a client that is there, with no second question to ask it.
- **The SDK declares it,** from the kind the client names as it connects, and holds it in a handle whose drop withdraws it. A client can't forget its own form of the key. It is declared on a link in client mode, opened as the daemon's token shows and dropped as it goes, which is what the spike found is needed and what the tray does today: `serve_while_daemon` moves from the tray into the SDK, and the tray declares its rpcs on the link the SDK gives it.
- **A command that runs once declares none.** Each `ctrlassist pads`, and each press of Tab, would send every client two events for nothing. What ran a report says so in the report.
- **The tray's old token goes, and its new one keeps the old one's promise:** declared after its rpcs, on the link they are on. `TrayClient` follows `ctrlassist/alive/client/tray/**` as the tray's lifetime, there while any tray's token is. Its `info` rpc stays whole: beside the settings file it lists the keys a client hydrates from.
- **The list is mirrored like the rest:** the SDK keeps the tokens under `ctrlassist/alive/client/**` and says when they change, and a session opened for one question can ask for them and know when it has them all, as `status` asks for the daemon's.
- **No compatibility with the old key.** It is a change of what the clients agree on, so a `feat`, and a tray of the release before is refused by its release already.

## Steps

1. **A spike: which link a token must be declared on.** Done; see Found.
2. **The key.** In the protocol: the kinds, the key made from its parts and parsed back, the expression for all of them and for one kind. Tests: there and back; a release that isn't one refused.
3. **The SDK.** Declaring, on a link in client mode held while the daemon is there, taken from the tray; the mirrored list and its event; the one question for a command. Tests over a live daemon: two instances of one kind both listed, each with its release; one leaving is gone from the list; all gone when the daemon is.
4. **The tray.** Its token by the SDK, the old key removed from the protocol, `TrayClient` on the new expression. The tests that stand in for a tray declare the new one.
5. **The window and the terminal interface** name their kinds. The window's About row for the tray reads as before, from the list.
6. **`ctrlassist status` lists the clients:** each kind with its release and how many, in words, and one object each under `clients` in `--json`. Tests over a live daemon with stand-in clients. `just docs-gen` if the reference changes.
7. **The docs:** the control plane's key table and what it says of the tray's token; Found, moved to the architecture under what the platform does; the spike's test deleted; the guide where it names the old key, if it does. The plan retired in the PR's last commit.

Nothing here needs a pad. Step 1 was run on this machine; the rest is covered by tests over a live daemon.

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

## Not in it

- **A page that shows the list.** `status` and the bundle read it. The window's About and the terminal interface naming clients other than the tray comes with the terminal interface's parity work, as the maintainer chose.
- **A web interface's kind,** which comes with it.
- **Anything a client says beyond kind and release,** such as its session's type or its settings file.

## Answered

By the maintainer, 2026-12-23.

- **`status` lists the clients,** in this plan.
- **The window and the terminal interface show the other clients later.**
- **A command that runs once declares no token.**
- **The kinds' words** are `tray`, `gui` and `tui`, as the crates are named; nobody objected.

## Deviations

None yet.
