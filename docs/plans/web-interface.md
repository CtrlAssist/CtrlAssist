# A web interface

## State

- **Status:** the approach, planned with the maintainer on 2026-12-25 by question and answer. Nothing is built. The decisions below are theirs; what is still open is listed, and the steps are an order of work, not yet commit-sized.
- **Next action:** [the interface model](interface-model.md) the window, the terminal interface and this one share, which comes first. Then the open questions here, the rendering one by a spike.

## Goal

The settings window's daily use in a browser on the same machine, so that somebody playing in Steam's Big Picture reaches it from the overlay's browser without leaving the game. The window can't be reached from there, and the terminal interface needs a terminal.

It is a client as the others are: it shows what the daemon publishes and asks it for what the person picks, and holds nothing of its own.

## Premise

The maintainer has seen all three of these in Steam's overlay browser, and said so on 2026-12-25; none was run again for this plan:

- it opens a page at a loopback address;
- a pad steers a page there;
- its on-screen keyboard comes up for a page's text field.

One run of the finished interface from the overlay, on a real session with a setup running, is owed before this plan retires.

## Decisions

- **A service of its own,** as the tray is: a process that is a client on the daemon's socket and serves HTTP. The daemon gains no HTTP code, and nothing in the web service can take the virtual pads down with it. It declares a client token of a kind of its own, `web`, beside `tray`, `gui` and `tui`.
- **The interface's logic runs in the service, not in the page.** The service links the SDK and runs natively, as the terminal interface does; the page says what was picked and is sent what changed. So the protocol crate is not split to build for wasm, and no second protocol stands beside the rpc table to be kept in step with it. Every pick is a round trip, which costs nothing on loopback.
- **Loopback only.** Reaching it from another machine is an [idea](../ideas/web-interface-on-the-network.md), and the first design isn't shaped around it.
- **A loopback port is guarded, where the socket needs no guard.** The runtime directory keeps other users off the daemon's socket; a port on loopback is open to every user of the machine and to a script on any page a browser has open. The service checks who asks. How is open, below.
- **Its live channel is a WebSocket.** WebTransport was looked at and set aside: on loopback nothing is lost for its datagrams to save, and it would bring a QUIC and TLS stack, a UDP listener and a certificate of the service's own to make and renew. Because the logic is in the service, the channel is behind one seam and can change if the network idea comes.
- **The three interfaces do the same things by sharing a model, which is built first, in a plan of its own.** The window and the terminal interface each have their own status with its words and tones, a pad's label, which request waits for which, a profile's rows and the flow of a pick. The one-binding plan left a shared status out; a third interface is what brings it in. This interface begins as a third renderer of that model.

## Looked at and set aside

- **The page as an application in wasm** (Leptos or Dioxus in the browser). It reacts without a round trip and would suit a slow network. It needs the protocol crate's modules that don't use zenoh split out to build for wasm, a JSON form of each rpc and each published key, a second keeping of state in the page, and a wasm toolchain in every package's build, with `wasm-bindgen`'s tool matched to the lock file's version.
- **The window's Slint compiled to wasm.** The `.slint` files would carry over. [Slint's own documentation](https://docs.slint.dev/latest/docs/slint/guide/platforms/web/) says the web is for demonstration and not for general web applications: it draws to a canvas, with no accessibility. The code that drives the window links zenoh, D-Bus, gettext and the clipboard, none of which build for wasm, so it would need what the wasm application needs as well.
- **The terminal interface in a browser** (Ratzilla runs ratatui there). The same need for a transport, and a terminal's look.
- **The browser speaking zenoh,** by zenoh's remote-API plugin and its TypeScript client: no service of ours, but the page is TypeScript, the SDK's logic is written again, and every key is open on a port.

## Open

- **What renders the page in the service:** Leptos rendering on the server, Dioxus's liveview, or plain templates with a small script that applies what is sent. A spike builds one screen (the profiles with their statuses, start and stop) the likeliest ways and compares what each costs to build, to package under Nix and in the deb, rpm and Arch packages, and to steer with a pad.
- **How the service knows who asks:** a token, and checks of a request's Origin and Host. Where the browser gets the token, when the address has to be one a person can type or bookmark in the overlay, is the question.
- **Its port:** a fixed one can be bookmarked and can be taken by another program; one the system picks can't be bookmarked.
- **How it is started and stopped:** a unit of its own, a session bus name, or a command; and whether it runs only while asked for.
- **A pad's live view:** drawn in the page from the mirror's stream, which needs a script of its own whatever renders the rest.
- **Its text:** the window and the tray are gettext; the terminal interface isn't translated. The shared model's plan has to say where a status's word lives.
- **In a Flatpak,** and whether the Flatpak carries it at all.
- **Its names:** the crate, the binary and the command.

## Steps

1. [The shared interface model](interface-model.md), with the window, the terminal interface and the tray on it.
2. The rendering spike, and its finding written here.
3. The open questions answered with the maintainer, and this plan's steps made commit-sized.
4. The service: its connection, its guard, the page.
5. The profiles and pads as the terminal interface has them; then what the window has more.
6. Packaging, the guide, the architecture; the run from Steam's overlay; the plan retired.

## Answered since

By the maintainer, 2026-12-26.

- **The rendering spike builds both** plain server-rendered HTML and Leptos rendering on the server, the same one screen each, under `spikes/web-interface/` on the stack, for the maintainer to review. Its programs are removed by a later commit, as a spike's are.
- **For a first version to try:** started by hand, as `ctrlassist service web`; loopback only, on the fixed port 7878, so that it can be bookmarked in Steam's overlay; any request whose Host or Origin isn't that address refused. No token yet, so another user of the machine could reach it: open, and not for a release.
- **The shared interface model is finished first.**

## Deviations

None yet.
