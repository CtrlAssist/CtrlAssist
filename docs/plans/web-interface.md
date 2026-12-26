# A web interface

## State

- **Status:** the approach, planned with the maintainer on 2026-12-25 by question and answer. Nothing is built but the rendering spike, whose two programs are throwaway. The decisions below are theirs; what is still open is listed, and the steps are an order of work, not yet commit-sized.
- **Next action:** the maintainer's choice of what renders the page, from [what else could render it](#what-else-could-render-it), below; they have had both of the spike's programs working in a browser. Then the open questions, and this plan's steps made commit-sized. The shared interface model is being built under it, on the same stack.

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

## The rendering spike

Built on 2026-12-26, under [`spikes/web-interface/`](../../spikes/web-interface/README.md): the same one screen, the profiles with their statuses and a Start or Stop for each, kept up as the daemon's state changes, drawn two ways. Both are a client on the daemon's socket and get everything they show and ask from the interface model.

**Seen:**

- **Both run, against a daemon that was running here,** and serve the same page: the profiles in the model's order, each with its status, its line and its button. Fetched with `curl` here; the maintainer then had both working in a browser.
- **A request for another host, or from another page's origin, is refused** with 403 by both.
- **The two files differ only in how the page is made:** 300 lines by hand and 319 with Leptos, about 90 of each being the page.

| | Plain strings | Leptos, rendered in the service |
|---|---|---|
| Crates, beyond the SDK's 234 | 29, axum's | 135: axum's, and 106 of Leptos's |
| What comes with it unused | nothing | `wasm-bindgen`, `web-sys`, `js-sys`, `server_fn`, its reactive graph and hydration: all built for the host, none of it run |
| Escaping | by hand, a call at each value: one forgotten is a pad's name or the daemon's own words put into the page as HTML | by the `view!` macro |
| The HTML | as written | with a `<!>` marker at each dynamic part, for a hydration nothing does |
| The build | plain `cargo build` | plain `cargo build`, without hydration |
| Debug binary | 247 MB | 288 MB |

**Read from it:**

- **With the logic in the service, Leptos is a template language here and nothing more.** What it is for, a reactive page, runs in the browser as wasm, which this plan set aside; what is left costs 106 crates to do what the macro of a small template crate does.
- **Plain strings are not it either:** the escaping by hand is one missed call from an injection, and a pad's name is whatever its maker wrote.
- **Not tried, and likely the answer:** plain axum with a small template crate that escapes by itself, as maud or askama.
- **Sending the whole body at each change is enough for this screen and not for a form:** a field being typed in would be swapped out from under the cursor. A profile's fields need either parts sent one at a time, each with a key, or a script that changes only what differs.
- **The focus is put back by the button's id after each swap,** in the script. Whether that holds for a pad steering the page in Steam's overlay is the maintainer's to see.

**Not measured:** build times; licenses, neither set of crates having been through `just deny`; a release build's size.

**Recommended, for the maintainer to decide:** axum with a template crate that escapes by itself, and no Leptos, unless the page's logic is one day moved into the browser.

## What else could render it

Read up on 2026-12-26, after the maintainer had both spike programs working in a browser and asked for the choices set side by side. Nothing in this section was built or measured here; each claim is from the project's own pages or its crate's, linked at the end, and the versions are as those pages gave them on that day.

There are two choices, and they are independent but for the two frameworks that make both at once:

- **what makes the HTML in the service,** from the interface model's values;
- **what keeps the page up in the browser:** applies what the service sends, and sends what was picked.

### What makes the HTML

| | Where the page is written | Escapes by itself | Its text for gettext | What it brings | Standing |
|---|---|---|---|---|---|
| Plain strings (spiked) | Rust, `format!` | no | Rust calls, read by `xgettext` as the rest is | nothing | |
| [maud](https://maud.lambda.xyz/) | Rust, an `html!` macro beside the model's calls | yes | Rust calls inside the macro; that `xgettext` reads them there is to be tried | a proc macro; its axum support is a feature | 0.27, which takes axum 0.8; long kept, slow to change |
| [hypertext](https://docs.rs/hypertext) | Rust, maud's syntax or JSX's | yes | as maud | a proc macro; also checks element and attribute names when compiling | 0.12, younger, one maintainer |
| [askama](https://github.com/askama-rs/askama) | `.html` files in Jinja's syntax, checked when compiling | yes | in the template files, which `xgettext` doesn't read: every sentence would be passed in from Rust, or a second extractor added | a derive macro and a parser | 0.16; rinja merged back into it in 2025, and it is the busiest of these |
| minijinja | `.html` files, read when run | yes | as askama | an interpreter; a template's mistake is found when the page is asked for | kept |
| Leptos, in the service (spiked) | Rust, a `view!` macro | yes | Rust calls | 106 crates more than plain, most for a browser build that isn't made | 0.8, busy |

### What keeps the page up

| | What is ours to write | A field being typed in, when the page changes | Channel | Script carried in the binary | Standing |
|---|---|---|---|---|---|
| Our own script, swapping the body (spiked) | about 30 lines | lost: the field is replaced | WebSocket | ours alone | |
| Our own script and [Idiomorph](https://github.com/bigskysoftware/idiomorph) | about 30 lines; the service still sends whole pages | kept: only what differs is changed, and the field with the focus keeps its value | WebSocket | one more file, no dependencies | 0.7; htmx's authors', and what htmx 4 has built in |
| [htmx 4](https://four.htmx.org/) | attributes in the HTML in place of a script | kept, by the same morph, built in | its requests, and a WebSocket or server-sent events by an extension | htmx and one extension | 4.0 came out in August 2026, a rewrite of 2; 2 stays kept |
| [Datastar](https://data-star.dev/) | attributes; the service sends patches through its Rust crate's axum types | kept, by a morph of its own | server-sent events, and a request for each pick; no WebSocket | one file | 1.0 this year, after a year of changes to its attributes; its crate is 0.4 and needs Rust 1.89, under the workspace's 1.95 |
| [Dioxus liveview](https://docs.rs/dioxus-liveview) | components in Rust; it makes the HTML as well | kept: it sends differences of its own tree | WebSocket | its interpreter | 0.7; its own pages say the page is blank until the socket opens, a discussion there says it doesn't connect again after the socket drops and that the project is moving away from it |
| Leptos islands, or any page in wasm | components in Rust, compiled for the browser | kept, in the page | ours to choose | a wasm bundle | set aside above, for what it needs of the protocol crate and the packages |

### Read from them

- **Every one of the templates but plain strings closes the escaping gap,** so that isn't what decides between them. What does is where the page's own sentences are: this project's text is gettext read out of Rust, and a template in a file of its own puts them where the extractor doesn't look. That favors a macro in Rust (maud, hypertext) over files (askama, minijinja), unless every sentence is to come from the interface model, which most do already.
- **The form is what decides the other choice.** A profile's fields can't be swapped whole; all four of the rest keep a field. The least that does is our own script with Idiomorph: the service goes on sending the whole page, as the spike does, and nothing else about it changes.
- **htmx and Datastar replace a script of about 30 lines with attributes and a library.** What they are for, requests made and parts swapped by what the HTML says, is worth more to a site of many pages than to one page kept by one socket. Either can be taken up later without changing what makes the HTML.
- **Datastar's channel is not a WebSocket,** which the decision above chose over WebTransport, not over server-sent events. Events and a request for each pick would do here as well: nothing the page sends is frequent. It is open again if Datastar is wanted.
- **Dioxus liveview is the only one that is this plan's shape as a product,** logic in the service and differences sent to the page, and the one with the least certain future.

**Recommended, for the maintainer to decide:** maud for the HTML; our own script with Idiomorph for the page; and a third spike program that has one text field in it, to see a field survive a change from the daemon while it is typed in, and to see a pad's focus survive it in Steam's overlay. If maud's macro hides its text from `xgettext`, the page's own sentences move to the interface model, where the other interfaces' are.

**Sources:** [maud](https://maud.lambda.xyz/) and [its 0.27 release](https://newreleases.io/project/cargo/maud/release/0.27.0); [hypertext](https://docs.rs/hypertext); [askama](https://github.com/askama-rs/askama) and [its merge with rinja](https://blog.guillaume-gomez.fr/articles/2025-03-19+Askama+and+Rinja+merge); [Idiomorph](https://github.com/bigskysoftware/idiomorph); [htmx 4's release](https://github.com/bigskysoftware/htmx/releases/tag/v4.0.0) and [its morphing](https://four.htmx.org/docs/morphing-swaps-guide); [Datastar's Rust crate](https://github.com/starfederation/datastar-rust); [dioxus-liveview](https://lib.rs/crates/dioxus-liveview) and [a discussion of it](https://github.com/DioxusLabs/dioxus/discussions/3378); [the Leptos book on islands](https://book.leptos.dev/islands.html).

## Deviations

None yet.
