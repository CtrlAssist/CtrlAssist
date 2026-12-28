# A web interface

## State

- **Status:** the approach, planned with the maintainer by question and answer from 2026-12-25 to 2026-12-27, and changed on the last of those days by what [the spikes](#what-the-spikes-found) showed: the web interface is the settings window's own Slint, running in the browser. Nothing is built but the spikes, which are throwaway and stay on [their draft pull request](https://github.com/CtrlAssist/CtrlAssist/pull/162).
- **Branch:** a GitHub Stack, one pull request for each piece of work, from `main`: the removal (#169), this plan (#182), the model's changes (#183), what builds for a browser and the SDK's seam (#184), the bridge (#185), the web service.
- **Next action:** the window's driver built for a browser, a `platform` module at a time, so that the settings window takes the place of the text the page shows now. Built, and seen in Chrome on 2026-12-28: `ctrlassist service web` serves a page in which the SDK's own client, carried by the bridge over a WebSocket, shows the daemon's live state, loses it when the service stops and has it again when the service returns, with nothing reloaded. Before any package ships it: the token for the port.

## Goal

The settings window's daily use in a browser on the same machine, so that somebody playing in Steam's Big Picture reaches it from the overlay's browser without leaving the game. The window can't be reached from there, and the terminal interface needs a terminal.

It is a client as the others are: it shows what the daemon publishes and asks it for what the person picks, and holds nothing of its own.

## Premise

The maintainer has seen all three of these in Steam's overlay browser, and said so on 2026-12-25; none was run again for this plan:

- it opens a page at a loopback address;
- a pad steers a page there;
- its on-screen keyboard comes up for a page's text field.

One run of the finished interface from the overlay, on a real session with a setup running, is owed before this plan retires.

Seen by the maintainer on 2026-12-27, and by nobody else: the spike's page of the window's Slint, compiled to WebAssembly, loads in the overlay's browser and can be steered there.

## Decisions

By the maintainer, on the days given.

- **A service of its own,** as the tray is: a process that is a client on the daemon's socket and serves HTTP. The daemon gains no HTTP code, and nothing in the web service can take the virtual pads down with it. It declares a client token of a kind of its own, `web`, beside `tray`, `gui` and `tui`. (2026-12-25)
- **The page is the settings window's Slint, compiled for the browser** and painted on a canvas. It was the best looking of everything the spikes built, and it is the window's own look for as long as the window's changes. Chosen over the recommendation of a page of HTML in the window's colors; what that gives up is under [What this costs](#what-this-costs). (2026-12-27)
- **One driver, for the window and for the page.** What turns the daemon's state into the window's rows, the profile's form, which pane is shown and the steering by keys and by a pad is the same code in both. It reaches what is outside it through one seam, which the desktop fills with what the window uses today and the browser with what a browser has. Nothing is written twice, and the page has every pane. (2026-12-27)
- **The web service relays.** It is a client of the daemon and passes to the page what the SDK gathers, the snapshot and each watched pad's state, as JSON over a WebSocket, and the interface model's requests back. Nothing changes in the daemon, and zenoh stays out of the page. (2026-12-27)
- **So the protocol crate's plain parts and the interface model build without zenoh,** which the first approach here had avoided: the payloads, a profile's form, which pads a start binds, and the model's own functions are plain Rust over plain data, and the page needs them as the window does. (2026-12-27)
- **Loopback only.** Reaching it from another machine is an [idea](../ideas/web-interface-on-the-network.md), and the first design isn't shaped around it. (2026-12-25)
- **A loopback port is guarded, where the socket needs no guard.** The runtime directory keeps other users off the daemon's socket; a port on loopback is open to every user of the machine and to a script on any page a browser has open. For a first version: the fixed port 7878, so that it can be bookmarked in the overlay, and any request whose Host or Origin isn't that address refused. No token yet, so another user of the machine could reach it; that is open below. (2026-12-26)
- **Started by hand for a first version,** as `ctrlassist service web`. (2026-12-26)
- **The Nix package and the dev shell build the page first.** The deb, rpm, Arch and Flatpak packages ship without the web interface until each is taught the second compiler target, one at a time. (2026-12-27)
- **A virtual pad's row moves into the interface model** from the window's own code, so that every interface says it one way. (2026-12-27)
- **The port can be named, and the service stops when told to.** `--port` serves on another port than 7878 when another program has it, which closes what was open here; nothing looks for a free one, since an address that moves can't be bookmarked. An interrupt or systemd's request to stop ends the service with status 0, as it does the daemon: it holds nothing a page can't ask for again, so stopping is dropping what it serves. (2026-12-28)

## The seam

What the driver asks of the outside, as it was counted on 2026-12-27; the first steps settle its exact shape.

| What the driver needs | On the desktop | In the browser |
|---|---|---|
| The daemon's state, and a pad's as it changes | the SDK's client, over zenoh | the service's WebSocket, the same values as JSON |
| What is picked asked of the daemon, each in its turn | the interface model's `perform`, on the client | the same request, sent to the service, which performs it |
| The clipboard | `wl-clipboard-rs`, and the portal | the browser's |
| An icon by its names | the desktop's themes, through `ctrlassist-icons` | a request to the service, which looks in the same themes |
| A link opened, a folder shown | `webbrowser`, the file manager's bus name | a new tab; no folder to show |
| Starting at login, the tray's and the hiding service's health | D-Bus | the service, which is on the session bus, or left out |
| Its sentences | gettext | open, below |
| Fonts and the accent color | fontique, the desktop's settings | the browser's |

The window's driver is 7,482 lines, and 17 of its files touch something in the middle column somewhere; about 60 of its lines name the daemon's client. Nearly all the rest is the plain work the page shares.

## What this costs

Set down so that it is chosen knowingly; each was seen in the spike or is Slint's own word.

- **The page is one canvas.** Nothing in it is an element a screen reader or a browser's own find and zoom can see. [Slint's documentation](https://docs.slint.dev/latest/docs/slint/guide/platforms/web/) says its web target is for demonstration. The steering is the window's own, by keys, which is why the driver's navigation has to come along whole.
- **6.6 MB to load,** 2.2 MB compressed, against 36 kB for the page of HTML. On loopback that is a moment; it is the parse that is felt.
- **A second compiler target in every package that ships it,** with `wasm-bindgen`'s tool matched to the lock file's version, and `wasm-opt`.
- **No translation as Slint is built for the browser:** its gettext doesn't build there. Only English ships today.
- **A refactor of the window and the SDK before any page shows,** guarded by the window's tests.

## Looked at and set aside

- **A page of HTML made by the service,** maud with Datastar, each pad's card drawn by the service as SVG, in the window's columns and colors. The recommendation of every spike: no script of the project's own, one toolchain, elements a pad and a screen reader find, translations. Set aside by the maintainer for the window's own look. It is what to return to if the canvas proves wrong in use.
- **A second driver for the browser,** grown from the spike's: a first page sooner, and every feature written twice from then on.
- **The page as an application in the browser,** in Leptos: pleasant to write, and the screen's shapes written out a second time.
- **The page's own script written in Rust** under a page of HTML: more than the script it replaces, and the toolchain for it.
- **The browser speaking zenoh,** by zenoh's remote-API plugin and its TypeScript client: no relay, but a plugin in the daemon, every key open on a port, and TypeScript in the page. Not tried.
- **WebTransport for the channel:** on loopback nothing is lost for its datagrams to save, and it brings a QUIC and TLS stack and a certificate to make and renew.
- **The terminal interface in a browser** (Ratzilla runs ratatui there): the same need for a relay, and a terminal's look.

## Open

- **How the service knows who asks:** a token, beside the checks of Origin and Host. Where the browser gets it, when the address has to be one a person can type or bookmark in the overlay.
- **How it is started and stopped** after the first version: a unit of its own, a session bus name, or only the command.
- **Its sentences in another language.** Slint can carry translations inside the module in place of gettext; whether the window's templates can feed that is not looked at.
- **What the page leaves out or changes of the window:** starting at login, the tray's settings, showing a profile's folder, the diagnostic bundle's copy. One by one as the seam is drawn.
- **The canvas smaller than the window's least size,** as in a small overlay: the page scrolls, where a narrower layout would be the window's to gain.
- **In a Flatpak,** and whether the Flatpak carries it at all.
- **Its names:** the crate of the page, the crate of the service, the binary and the command.

## Steps

An order of work, each a pull request or a few commits; made commit-sized as each is reached.

1. [The shared interface model](interface-model.md) as far as its requests and its notices, and a kept profile run by the daemon. Done: #158 to #161, merged on 2026-12-27.
2. The protocol crate's plain parts behind a feature that leaves zenoh out, and the SDK's interface model with them, each built for `wasm32-unknown-unknown` in a gate so that it stays so. What the model's one asking needs of tokio is settled here.
3. A virtual pad's row in the interface model, and the window on it.
4. The seam drawn in the window's driver, a file at a time with the window's tests passing at each: the daemon first, then the clipboard, the icons, links, D-Bus, fonts. No behavior changes, and nothing is built for the browser yet.
5. The driver's shared part as a crate that builds for the browser, and the window as that crate with the desktop's side of the seam.
6. The web service: its connection to the daemon, its guard, the relay, the page's files; and the browser's side of the seam. The dev shell and the Nix package build the page. `ctrlassist service web`.
7. The run from Steam's overlay on a real session with a setup running; what the page leaves out, settled; the guide, the architecture.
8. The other packages, one at a time; the plan retired.

[The removal](kept-profile-runs.md) of `stale` and the update rpc comes first, under this branch, as the maintainer chose on 2026-12-27: it takes an rpc and a field out of what the page would otherwise have to carry. The rest of the interface model, the window's rename as one request and the tray onto the one asking, comes after or beside these steps.

## Whether the page can speak zenoh

Asked by the maintainer on 2026-12-27, before the seam for reaching the daemon was designed: if the page were a zenoh client itself, the SDK's client would build for a browser as it is and the web service would be a plain zenoh peer with a WebSocket to listen on, with no relay of ours. Looked into the same day, by building and by reading; nothing was run against a daemon.

**Found:**

- **zenoh's own Rust client doesn't build for a browser.** `cargo check -p zenoh --target wasm32-unknown-unknown`, at the 1.10 this project uses, fails in `mio`, which says the target is unsupported; the WebSocket link is on the same sockets.
- **There is work upstream to change that, unreviewed.** A series of ten draft pull requests of September 2026, [zenoh#2790](https://github.com/eclipse-zenoh/zenoh/pull/2790) to [#2799](https://github.com/eclipse-zenoh/zenoh/pull/2799), adds `wasm32` support crate by crate. Each says it was generated by an AI and not yet verified by a person; none has a review or a comment, the one read has conflicts, and it says a publisher's `put` isn't wired through yet.
- **[zenoh-nostd](https://github.com/eclipse-zenoh/zenoh-nostd), the project's no-std port in Rust, builds for a browser with a WebSocket link.** Its subscribe and query examples built here for `wasm32-unknown-unknown` with this project's toolchain, as its README says they do. It has put, subscriber, publisher, get, querier and queryable. It calls itself early development.
- **zenoh-nostd has no liveliness and no interests,** the second by its own list of limitations ([#10](https://github.com/eclipse-zenoh/zenoh-nostd/issues/10)); and nothing of `zenoh-ext`. Its keys are `'static` and it allocates nothing, which suits a microcontroller more than a client whose keys are made as it runs.
- **The SDK leans on exactly those.** It knows a service is there, and that it has gone, by liveliness tokens; and its mirrors are `zenoh-ext`'s advanced subscribers, which ask a publisher's cache for what was published before they joined and again for what they missed.
- **The route zenoh itself offers a browser is TypeScript:** [zenoh-ts](https://github.com/eclipse-zenoh/zenoh-ts), over a WebSocket to the remote-API plugin of a router, which calls itself not ready for production. It would put TypeScript in the page and the SDK's logic there a second time.

**Not done:** a page subscribing to and asking the real daemon through a zenoh peer. This project's zenoh is built with the Unix socket alone, so it wants a peer built with the WebSocket link beside it; with liveliness missing it wouldn't have changed the answer.

**Read from it:** the page can't be the SDK's client over zenoh today. Three things could make it so, none of them ours alone: the upstream series reviewed and finished; liveliness and interests in zenoh-nostd, with the advanced subscriber's asking done over plain queries, which it is underneath; or the SDK asking less of zenoh, at a cost in how it knows the daemon is gone. A relay of ours that forwards keys does today what a zenoh peer would, and what sits above it in the SDK is the same either way, so it could give way to zenoh in the page later without the driver knowing.

**For the maintainer,** who said that a partial answer would mean more research, or talking of contributing upstream: which of these to look into, and whether the page waits for it.

## The bridge

How the page reaches the daemon, as the maintainer chose on 2026-12-28 after [the page was found unable to speak zenoh](#whether-the-page-can-speak-zenoh): the SDK's own clients, built for the browser with the same methods, over a relay of ours that forwards keys. It replaces the Decision above that the web service passes the SDK's snapshot and the model's requests: the service passes keys, and knows nothing of what they mean. Nothing is taken upstream for now, and zenoh in the page could take the bridge's place later with nothing above it changed.

**Where the SDK is cut.** Its clients, mirrors, handshake and watcher reach zenoh through one thing, the session its connection keeps (`connection.rs`), and ask six things of it: a call by key; a subscription to a family of keys, with what was published before; which services' liveliness tokens are there; a token of the client's own; the session's id, which tells one lifetime of the daemon from the next; and whether the link is lost. Above that, only the mirrors name a zenoh type, a sample. So the cut is under the session: on the desktop it is zenoh as now, in a browser a WebSocket to the bridge, and the session offers the same six either way.

**What crosses it.** Text frames of JSON, the payloads being JSON on zenoh already and passed as they are:

| From the page | The bridge answers |
|---|---|
| a call: a number, a key, a body, whether it may wait without limit | the reply under that number: the service's answer, its refusal, or that nobody answered, as a call on zenoh ends |
| a subscription: a number and a key expression | each sample under that number, a put with its body or a delete, starting with what was published before, in order |
| an end to a subscription | nothing |
| a token to declare for the page | nothing; the token goes when the socket closes |
| | the services' tokens, whole at each change |
| | the session's id, and whether its link to the daemon is lost, at each change |

Only keys under `ctrlassist/` are taken. The frames' types are a plain module of the SDK, so both ends are one definition. As built, each thing the page asks names the session it is asked on, and one asked on a session that has gone is not done: the page declares again on each session, as a client's own mirrors do, in place of the bridge doing it for the page.

**Both ends live in the SDK.** The page's end is the connection built for a browser. The service's end is a function of the SDK's that takes a socket's two halves and serves one page on the SDK's own connection, so that it finds the daemon, waits for it and loses it exactly as a client does; the web service hands it each WebSocket and is otherwise the guard and the page's files. One test then runs a client through both ends against a daemon, with no browser.

**What else a browser lacks under the clients,** each behind a function of the SDK's with a side for each target: starting a task (tokio's on the desktop, the browser's scheduler there), and a clock, a wait and a time limit (tokio's, and the browser's timers, tokio's being unable to run there and `std`'s clock panicking). About 60 places.

**In order,** each a pull request:

1. The SDK's upper layers off zenoh's types: a sample of the SDK's own, and nothing but the connection touching the zenoh session. Desktop only; nothing changes in what it does.
2. The frames, and the service's end, with a test that speaks the frames to it by hand.
3. Tasks and time behind their functions.
4. The page's end: the connection for a browser, and the SDK with its `client` feature built for `wasm32-unknown-unknown` in the gate; the test of a client through both ends.

Then the window's driver, as the steps above have it.

**Found on reaching the fourth,** on 2026-12-28, which is more than one step:

- **The protocol's rpc table is tied to zenoh where the page needs it.** The markers a client calls by (`setup::Start` and the rest, with each rpc's key, its types and whether it may wait) are made by the same macro as the daemon's side of them, which takes zenoh's query; and a call's error carries zenoh's own error. The markers and the error have to be had without the `transport` feature, the daemon's side staying behind it.
- **The page's end is better a second kind of session at run time than the browser's at compile time.** Written against a pair of channels of frames, it builds on the desktop too, and the test the design promises, a client through both ends against a daemon with no browser, can be written; only what turns a browser's WebSocket into those channels is the browser's alone. The cost is that the SDK's session becomes one of two kinds where it was one, and a client gains a way to be made on a bridge.
- **The third step came to one file,** the clock: a task was in one place already, and the browser's sides of both are written with the page's end, where they first compile.

## The bridge, out of the SDK

Decided with the maintainer on 2026-12-28, who asked what keeps the bridge from being cruft once zenoh runs in a browser. It revises [The bridge](#the-bridge) above in where things live, not in what crosses.

- **The SDK has a seam and no bridge.** One trait says what a session can do, the six things its upper layers ask; zenoh's is its one implementation in the SDK. A client can be made on whatever gives it sessions of that trait.
- **The bridge is a crate of its own, `ctrlassist-bridge`:** the frames, the service's end, and a session over a pair of channels of frames that implements the SDK's trait. The web service and the page depend on it, and nothing else does. The frames and `serve`, first written inside the SDK, are there.
- **Tested on the desktop,** a client through both ends against a daemon, the bridged session being plain Rust over channels. Only what turns a browser's WebSocket into those channels is the browser's alone.
- **The seam is public and hidden:** out of the docs, and said to be for this project's crates and to change without notice.
- **So that it can go.** If zenoh's own client comes to build for a browser, the web service opens a zenoh listener and the crate is deleted, with nothing to take out of the SDK. If it comes as another implementation, as zenoh-nostd is, that plugs in at the same seam.
- **Nothing is planned around upstream,** whose series is unreviewed: the bridge is built as if it stays.
- **The page tries its socket again after a second,** fixed, in the browser's side alone: there is no event for a web service that has come back.

In order: the protocol's rpc table and call error without `transport`; the seam, with zenoh's side of the SDK behind a feature of its own so that the clients build without it; the crate, with the test through both ends; the browser's socket, tasks and clock, and the gate.

## What the spikes found

Three rounds, on 2026-12-26 and 2026-12-27, each program run in Chrome against the installed daemon; their programs and their full findings are on [the spike's pull request](https://github.com/CtrlAssist/CtrlAssist/pull/162), in its copy of this plan. In short:

- **Plain strings against Leptos rendering in the service:** Leptos there is a template language and 106 crates more.
- **maud against askama for the HTML:** even; maud chosen, its gettext calls being plain Rust.
- **Our own script with Idiomorph, htmx 4, Datastar to keep a page of HTML up to date:** all three work. Datastar alone needs no script of ours, and alone brought a pad's card back by itself after the service restarted.
- **A pad's card drawn by the service as SVG** keeps up with 60 states a second, at 3% of one core.
- **The page's script in Rust, a Leptos application, and the window's Slint, all in WebAssembly:** all three load and work. The window's `.slint` files compiled for the browser unchanged.
- **The `.slint` files are the look and not the behavior:** which pane is shown, the history, the selection and the steering are in the window's driver and did not come along, which is what One driver above answers.
- **The service can find the desktop's icons and send them,** for a canvas or a page alike.
- **A stylesheet of 100 lines gives a page of HTML the window's look.**

## Deviations

- **A virtual pad is listed one way, the window's,** by the interface model (`interface::listed_virtual_pads`): every virtual pad of every running profile, made or not, under the name a game sees it by, cut as a pad's is. The terminal interface had its own, which listed only those made and named each `couch / virtual`, the profile and the name there; it now lists what the window lists, and says the profile and the part in the detail. Not asked of the maintainer, who had chosen the window's wording wherever the interfaces differed; theirs to turn back if the terminal's row was the better.

- **The SDK's clients are behind a feature, `client`,** on by default, and moved out of the crate's root into a module of their own so that they could be: `DaemonClient`, `TrayClient` and the watcher, with the connection, the handshake, the mirrors and zenoh. Every name is where it was for whoever uses the crate. Without the feature the SDK is the snapshot, the lanes, the picks and the error as plain values, and with `interface` the model over them, all but `perform`, which asks a client. `just wasm` builds that for a browser too. Two things were settled on the way, neither asked of the maintainer:
  - **A browser has no gettext, so there the model says its sentences as they are written.** gettext is a dependency of every target but a browser's, by the target and not by a feature, so `interface` means what it meant and no crate that uses it changed.
  - **The SDK names what of tokio it uses,** a task and a channel for the model's asking, and what its clients add, in place of the workspace's list, which has the network and signals and doesn't build for a browser.

- **The protocol crate's zenoh side is behind a feature, `transport`,** on by default: the socket, the calls, their serving and the watch on the socket, with zenoh, tokio, rustix and tracing. Without it the crate is the payloads, the rpcs' shapes, the keys, a profile's schema, its form and which pads a start binds, and builds for a browser. `just wasm` checks that it does, a gate and a commit hook, the toolchain file naming `wasm32-unknown-unknown` so that the dev shell and CI both have it. The SDK is the step after, apart from this one: its client is the crate's root and has to be moved before anything can be left out.

- **The interface model's one asking is told how its work is run,** where the steps had only the crates built without zenoh. Shown first, on 2026-12-27, as the maintainer asked before anything was changed: the SDK's own `asking.rs` and `lanes.rs`, compiled for the browser unchanged in the spike (`wasm/asking`), build, and the first thing asked panics with "there is no reactor running, must be called from the context of a Tokio 1.x runtime"; inside a runtime made and entered it is asked and never answered, nothing in a browser driving the runtime. Of the two ways to mend it the maintainer chose that the caller says how work is run (`interface::Spawn`) over the asking polling plain futures itself: as tasks of tokio's on the desktop, which is what `Asking::new` has, so that a request still goes on while nobody waits on the asking, a panic in one is still kept to it, and no caller changed; and some other way in a browser, whose work needn't be fit to send between threads.

- **The approach changed after the spikes,** on 2026-12-27: from the interface's logic in the service with a rendered page, to the window's driver in the browser with a relay. The Decisions above are the new ones; the old are in this file's history.
