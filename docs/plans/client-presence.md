# One link for every client, and each says it is there

## State

- **Status:** built, and reworked after three rounds of review. Every step is done: both spikes, the SDK's link, the tray on it, the token and its list, `status`, and the docs. Three reviewers read the whole change on 2026-12-24, at the maintainer's word, for correctness, for what the reworking had left behind, and for the design, its claims and what the tests reach; and read it again after each time it was reworked. What they found each time and what was done of it is under Reviewed, Reviewed again and Reviewed a third time.
- **Open:** [#147](https://github.com/CtrlAssist/CtrlAssist/pull/147), marked ready, with the first two reviews' changes pushed. The run that followed its being marked ready skipped the tests, the packages and the Flatpak all the same, so nothing there has run the tests that make pads yet; the next push is the first that does.
- **Passed here:** every gate but the tests, the doctests among them, which is how the README's example went unbuilt until the third review ran it; and of the tests the SDK's, the protocol's, the tray's and the window's, the daemon's of its socket's watch, and the command's of `status`; the SDK's client and presence tests 40 times over. Not run here, the maintainer's own session being in use: the tests that make pads, in the SDK, the command and the terminal interface, which CI runs once the pull request is marked ready.
- **Seen on the maintainer's session, 2026-12-24,** before the review: this branch's daemon, tray and window started by the dev recipes in place of the installed ones, and `ctrlassist status` saying `clients: gui 0.5.1, tray 0.5.1`.
- **Left:** the maintainer's own session through a daemon's restart, a suspend and a log out, with the tray, the window and the terminal interface open, on the reworked build. The plan is retired after it.
- **Next action:** the maintainer's reading of the three reviews, and the hands-on session.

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
- **A session for each lifetime of the daemon,** chosen from what the second spike found. The SDK's link watches for the socket's file for the client's whole life. With no session it tries one that gives up at once, and where nobody is listening waits for the file to be made and tries again. A session is let go of as the daemon's token goes from it, and the wait begins again; one let in by a daemon that holds no token, as one that is stopping, is let go of as the socket's file is made anew.
- **zenoh's own retry where no event says when to try:** one open told to keep trying, on a thread of its own, which is let in at zenoh's next try. For somebody at the socket who didn't let the session in, as a daemon that is stalled; for a refusal right after the file was made, the instant between a socket bound and listened on, which 300 tries never hit; and for a socket that can't be watched for.
- **The watch is the one the daemon waits for the hiding service's socket by,** moved to the protocol for both: it follows the socket's directory being made, or made again, and makes nothing itself.
- **A client given a link by its caller keeps that one,** as a command does that opened its own to fail at once: nothing is watched or reopened for it.
- **A command that runs once declares none.** Each `ctrlassist pads`, and each press of Tab, would send every client two events for nothing. What ran a report says so in the report.
- **The tray's old token goes, and its new one keeps the old one's promise:** declared after its rpcs, on the link they are on. `TrayClient` follows `ctrlassist/alive/client/tray/**` as the tray's lifetime, there while any tray's token is. Its `info` rpc stays whole: beside the settings file it lists the keys a client hydrates from.
- **A session holds its daemon's liveliness tokens, whole and current,** from one subscription that asks for those there already, and one question after it whose answer's end is the history's. The daemon's presence, the tray's, a call's giving up and the list of clients are all read from that set, and nothing else in the SDK subscribes to a token. A session's tokens are over once its daemon's has gone.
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
10. **The docs:** the control plane's key table, and what it says of the tray's token, of clients that keep trying to connect and of the session opened for one question; Found, moved to the architecture under what the platform does; the spikes' tests deleted, but for the one check the SDK keeps; the guide where it names the old key, if it does. The plan retired in the PR's last commit.

Nothing here needs a pad. The spikes are run on this machine; the rest is covered by tests over a live daemon. Before it merges, the maintainer's own session through a daemon's restart, a suspend and a log out, with the tray, the window and the terminal interface open: what the tests can't stand in for.

## Found

Both spikes' findings are in the architecture, under [A router and its clients](../architecture.md#a-router-and-its-clients): which link a token reaches the others from, what zenoh 1.10 removed, how a link in client mode waits and comes back, and the order in which a session may ask and subscribe. The spikes themselves, `presence_spike.rs` and `link_spike.rs` in the protocol crate's tests, are in this branch's history and deleted in its last commits.

**What they left to choose,** and what was chosen:

| | The link for the client's life | A link for each lifetime of the daemon (chosen) |
|---|---|---|
| Waits for the daemon by | a blocked open on a thread of its own | a watch on the socket's directory, then an open that gives up at once |
| After a restart | zenoh redials | the link is dropped as the daemon's token goes, and the watch is waited on again |
| How soon | zenoh's retry: up to a second, then up to four, or as short as it is set | milliseconds, by the event |
| Timers | zenoh's own, none of ours | none |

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

## Reviewed

Three reviewers, 2026-12-24, each reading the change against `main` and none building or running it. What they found that was wrong, and what was done:

- **A client could be stranded beside a daemon that was there.** An open that failed for any reason was taken for nobody listening, and the socket's file was waited for, which a daemon already running never makes again: a daemon stalled past zenoh's limits, or a client out of descriptors, left the client without one until the daemon restarted, where the peer it replaced redialed. An open that fails now asks the socket itself whether anybody is there, and where somebody is, or it can't be told, zenoh's own trying takes over.
- **A daemon's token could be read as absent after a call was answered,** the client's mirror subscribing to it on a task of its own, later than the call: `status` could say no daemon was running of one that was, and a start could fail as gone against a daemon just started. The session's tokens are known before it is the link's, and whether the daemon's is there is read from them.
- **A call could be sent to a daemon whose release wasn't asked,** the check passing on the answer of the daemon before it. A settled answer is one session's, and the check and the call are of one session.
- **The watch went deaf where its directory was removed and made again, or its queue overflowed,** and a client that couldn't make it wouldn't start. A bare file name for `--socket` couldn't be watched at all, and a client that only reads made directories. The daemon's own watch for the hiding service's socket already had all of this right, and is shared.
- **A service's presence could stay unknown, a client stay listed after it went, and two trays' token read as there with none,** each from reading what a session's daemon held as it opened some time after, or from a second subscription. One subscription and one set, read by all.
- **A pad's mirror kept past its client would have spun,** its `changed` returning at once for good, and an announcement ended with the client where it promised to last as long as it was kept. Each keeps the link.
- **What the reworking left behind:** two sentences of the architecture still telling of peers and of the tray's second link; `beside` and `with_session` returning errors they can't have, and the window carrying a tray client that might not be; `connect` awaiting nothing; six forms of a task ended by a drop; a link's state in two channels; "link" for one session in some places; tests and comments named for a lookup that is gone, and for a session that keeps dialing. All changed.
- **A claim that was false as written:** that `zenoh::open` never returns with no router. Only when told to wait without limit; by default it fails at once, which the design rests on. And why a question asked after a subscription's history is answered wrongly was found in zenoh's source, and is in the architecture.

Left as it is, and why:

- **The instant between a socket bound and listened on, where the client's watch was placed after the bind:** a refusal then has no file made after it to be heard. zenoh keeps a lock beside its socket that would tell a daemon coming up from a file left behind, and testing it means taking that lock for a moment, which a daemon starting just then would find held and fail on.
- **Two trays on one socket** still serve the same rpcs and publish one key, as before this change. The session bus keeps a second from starting wherever there is one. The list now tells them apart, which is said in the architecture.
- **A future client's token of another shape,** with more parts or other characters, is listed by no release that came before it: its key isn't read. A kind's word alone is free.

## Reviewed again

The same three reviewers, on the reworked change, each told to take the account above for claims and not facts. What was wrong in the rework:

- **A daemon that was killed was never noticed,** by a client that found it already there. The rework had subscribed asking for no tokens already there, and asked for them instead; zenoh, in the client's process, remembers a token to take back at a lost session only if it came by a subscription. The token stayed, the next daemon was redialed on the same session, and a call went to it on the dead one's release. Two reviewers traced it in zenoh's source, and a test with a daemon killed as a process of its own failed 5 times of 5: the first form of that test passed, its client having connected before the token was declared. Subscribed to with their history, with the question kept only for the end of its answer, the tokens go as the session is lost.
- **A daemon just started could still read as absent after it answered,** the set being changed by a task a moment after the session was sent the token. The subscription's own callback keeps the set.
- **A daemon that dies and one that comes in its place could be taken for one,** where both were heard before anything looked. A session's tokens are over once its daemon's has gone.
- **The link could stay looking with nobody there,** on zenoh's timer, where the socket's file had been heard made while a session was had, or a daemon made its socket and died. Nobody is said whenever nobody is found, and the file is listened for while zenoh tries.
- **The watch, moved from the daemon, had two gaps that matter to a client:** a directory made between the try at it and the watch on the one above was never heard, as at a first login with the tray and the daemon starting together; and a watch that couldn't be placed again waited for nothing.
- **A session its caller gave, closed later, still read as a daemon.** Its tokens end with its subscription, and the client reads nobody from then.
- **One tray replacing another kept the first one's release.** A client follows the tray whose token it found, and begins again with the next.
- **The first open held a thread of the runtime's** for as long as zenoh took to give up on a daemon that was stalled. Every open has a thread of its own.
- **What the architecture said of where zenoh passes over a token was wrong:** it is the session's own side, in the client's process, and not the router. And a watch for the file made doesn't hear it going.
- **Of the rework's own shape:** a flag that only repeated the set, a pair for a coming or a going, a closure for saying nobody, a predicate nobody passed but one way, a module of 870 lines under one allowance for one `unsafe` call, "link" for a session in a dozen places, and tests named for what they didn't count.

Left as it is, and why:

- **`ctrlassist status` asks zenoh for the daemon's token itself,** on a session of its own before a client is made on it, and says what it found where a client would only read. The architecture says everything in the SDK reads the link's set, which it does.
- **Lines of the watch no test reaches:** its queue overflowing, which takes more files than a test should make, and its being interrupted as it reads.
- **The window's reload and its start,** which need a window.

## Reviewed a third time

Three reviewers again, on 2026-12-24 at the maintainer's word, on the change as the second review left it. One of them put the link through 70 lifetimes of a daemon of 0 to 150 ms each, with the socket's directory removed after every third, and through 200 clients connecting while four others came and went: every client converged, with no event doubled or out of order and no client listed that wasn't there. What was wrong:

- **A daemon that let a session in and was then ten seconds late with its tokens was taken for nobody,** and the client waited for a file that a running daemon never makes again: 2 runs of 19 behind a stand-in that passed zenoh's keepalives and held the rest back. An answer that ends in an error is taken with what came, and the subscription brings the rest; that is what the other 17 runs had come to by zenoh's own timer.
- **zenoh's trying failing once stopped the file being listened for,** for good, where the watch still worked. The file is waited for alone from then.
- **The README's example didn't build,** `connect` no longer being awaited, and the doctests hadn't been run.
- **The test that holds zenoh to the order was wrong one run in three on a busy processor:** it also asserted that the answer holds nothing, which is a matter of timing. It asserts the order alone, and passed 60 times of 60 on one processor.
- **A thread left trying for each wait that was dropped,** and one for each try while a file came and went. One open is begun for each session waited for and waited on through every try; the one thread it can leave is said where it is made.
- **A client that found two trays there kept the first one's release** as that one went. A lifetime ends as any token it began with goes.
- **A call to a daemon that was killed ended as one that wasn't answered, and not as one whose daemon went,** as it did on `main`, 12 runs of 12: zenoh ends what is asked on a lost session before it takes the session's tokens back. It says the link is lost before either, through a listener of its unstable API, which a test written to find out showed 140 times of 140. Each session listens, and any call that ends unanswered on a lost link is one whose daemon went, at once, at the maintainer's word; the call's waiting is the session's own to do now, the release check's among it.
- **Somebody found where nobody was read as nobody still,** so a call was refused at once where it is given its time.
- **`status` listed two releases of one kind in the order of their sessions' ids,** which no two runs share. In order of kind and release.
- **Of the shape:** a session's tokens kept in three places and in step by hand, which is one channel of one state now, with the lock, the second channel and a type parameter that was there for tests gone; two waits run by flags; an `Arc` around what is shared already, twice; a task that did nothing, to fill a field; a wait for tokens whose sender has gone, written out twice; and names that said one word five ways or nothing at the call (`says`, `of`, `apart`, `kept`, `Zenoh`, `next`).
- **Of the tests:** one that could pass with no session ever open; a stand-in process left running by a test that failed; one that polled for what is an event; a tray's coming said to say nothing and not looked at.
- **Of what is written:** where zenoh passes over a token, in the command's own comment; why another subscriber on the client's session costs it its tokens, which is zenoh ending every interest in those keys and not one interest shared; and this plan's own State and Deviations.

Left as it is, and why:

- **The two seconds a call waits while nobody is found out yet** are the protocol's own, for a service to be found, and are in the README's table. A state for somebody who doesn't answer would make it an event, at the cost of a first call to a stalled daemon waiting zenoh's ten.
- **The lines that take an answer ended in an error** are reached only behind a daemon stalled for ten seconds, which no test here waits out.
- **`session`, `with_session` and `Announcement::on` hand zenoh's own types across the SDK's edge.** A way to serve on each session without them would hide it, and is more than this change.
- **Two tests that pass in silence for a user who may read anything,** where they should say they skipped.

## Deviations

- **Steps 6 to 8 are one commit:** the tray's lifetime following the new key, the tray declaring it and the old key's removal don't pass the gates apart.
- **A client says so by `announce`, after it connects,** and not by naming its kind as it connects: the tray has to say so on the session it serves on, after its rpcs, which only it knows the moment of. So there are two ways in, `DaemonClient::announce` for a client that only reads and `Announcement::on` for one that serves.
- **The list of clients is read from the link's tokens,** which every session has whole: the plan's separate subscription for it, and the two ways it was first filled for a client that is followed and for a command's, went with the review.
- **The About page's line for the tray names the new key,** `ctrlassist/alive/client/tray/**`, and its screenshot was made anew for it.
- **A session let go of is dropped and not closed:** closing it as the daemon's token went failed a call that had just taken it as a closed link, where it should have said the daemon went away, once in 25 runs of one test. It closes as the last to hold it lets go.

- **`serve_while_daemon` stays, on the client's session:** the plan had it removed with the tray's second link. What it does, serve while a daemon is there, is still the tray's to do; what went is the link it opened.
- **`DaemonClient::session` is new and public,** for a client that serves something itself, which today is the tray. It hands over zenoh's own session, as `with_session` already takes one.
- **Nothing makes the socket's directory,** where the answer first chosen was that the client does: the protocol's watch waits for it from the directory above, and makes nothing.
- **A client's token and its entry in the list say its `version`,** where the plan and the first build said `release`: version is cargo's word for the number, and the project's one word for it from here, at the maintainer's word on 2026-12-24. `status` says version throughout with it, its own line and its JSON's `version` as well as each client's, and so do the two messages for a daemon on another version, so that no output says both. What else was there before this change and says release, `check_release` and `ReleaseChecked` among it, is renamed with the rest of the SDK's names, by the plan for those.
- **`--no-autostart` on the tray, the window and `ctrlassist tui`,** which the plan didn't have: with it, a client doesn't ask the session bus for a daemon, or the window for a tray, that it doesn't find. The dev recipes pass it. Started together by the editor's task, the dev tray or window found nobody before the dev daemon was listening and asked the bus, which started the installed daemon in its place, twice on 2026-12-24; whether this change made that likelier than it was wasn't measured.
- **`look_up` is gone from both clients** with nothing in its place to call: presence is known from the link by itself. A client over a session its caller gives must be given it before the caller subscribes to liveliness on it.

- **One `unsafe` call in the SDK,** in `link/appearing.rs`: tokio takes a descriptor to wait on only through `AsyncFd::register`, its safe form being deprecated as unsound. The descriptor is the watch's own. The other way was a thread that polls, as the daemon's watch on logind's seats is built, with a second descriptor to wake it as the link is dropped.
- **An rpc asked with nobody on the socket is unavailable at once,** where it waited two seconds for a service to be found: nobody listening is known. Only while that isn't found out yet is it waited for, for as long as a call gives a service to be found in.
- **A pad's mirror follows the link too,** which the plan didn't say: kept through a daemon's restart, it is subscribed again on the next session. `mirror_pad` no longer fails where it couldn't subscribe; it says so in the log and tries on the next session.
- **The tests that proved a dropped client lets go of its link counted the daemon's peers,** which a client in client mode isn't: one of them passed with nothing behind it once the link changed. They count the daemon's links now.

- **The plan grew on 2026-12-24** from the token alone to the link it is declared on, after the first spike found that a client's own link can't carry it and a second showed that a link in client mode carries everything. The decision that the SDK would open a second link for the token, written on 2026-12-23, is replaced by one link.
