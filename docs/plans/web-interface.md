# A web interface

## State

- **Status:** the approach, planned with the maintainer on 2026-12-25 by question and answer. Nothing is built but the rendering spike, whose two programs are throwaway. The decisions below are theirs; what is still open is listed, and the steps are an order of work, not yet commit-sized.
- **Next action:** this plan written again for what the maintainer chose on 2026-12-27, the window's Slint in the browser, built now: the decisions below that it overturns are marked, and how the window's driver comes to run in a browser is the first thing to settle with them.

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

By the maintainer, 2026-12-27.

- **maud makes the HTML.**
- **What keeps the page is not chosen yet.** The maintainer would sooner not have JavaScript of the project's own to maintain, and asked what leaning into WebAssembly would be, the window's Slint in the browser among it; [the third spike](#the-third-spike) builds each.
- **The web interface is the window's Slint in the browser,** chosen after [the two taken further](#the-two-taken-further) were seen side by side, over the recommendation there. It overturns two of the Decisions below, that the interface's logic runs in the service and that nothing is built for wasm, and takes up what Looked at and set aside says of Slint: a driver for the window's `.slint` files that runs in a browser, the screen's values sent to it, and a WebAssembly toolchain in each package's build.
- **It is built now,** ahead of the removal and the rest of the interface model.
- **A virtual pad's row moves into the interface model,** from the window's own code, so that every interface says it one way.
- **The spike stays a draft pull request,** a reference until the web service is built.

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
| [maud](https://maud.lambda.xyz/) | Rust, an `html!` macro beside the model's calls | yes | Rust calls inside the macro; that `xgettext` reads them there is to be tried | a proc macro; its axum support is a feature | 0.28; long kept |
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

## The second spike

Built on 2026-12-26, after the maintainer asked for the template and the page's script each to be tried: [four programs](../../spikes/web-interface/README.md) with the same two pages. A profile's name is a field to rename it, each of its parts is a list of pads, and a pad in a running setup has a card drawn from its state; the page comes back by itself when the service does. Three are written with maud and differ in what keeps the page: our own script with Idiomorph, htmx 4, Datastar. The fourth is the first again with askama.

**Seen, in Chrome, against the installed 0.5.0 daemon:**

- **All four serve both pages,** and the link between the pages works.
- **A field being typed in keeps its text, its caret and the focus when the service sends a change,** with all three scripts; the element is the same one, not a copy. A button with the focus keeps it.
- **A field typed in and then left loses its text at the next change with Idiomorph as it comes,** and keeps it with htmx and with Datastar. htmx's own pages say it departs from Idiomorph in this.
- **Each page says the service is gone within a second or two of it stopping, and comes back when it starts:** with our own script by a wait of a second written in the script, there being no event for a service that has returned; with htmx and Datastar by their own waits, which grow.
- **A rename to a name that is taken is refused and said,** sent by each program's own way: a message on the socket from our script and from htmx's attributes, a posted form from Datastar's.
- **The card's drawing draws,** given a state by hand.

**Not seen:**

- **A rename or a pick kept by the daemon.** The daemon running here is the installed one, older than this branch, and a kept profile's answer has another form since; nothing of the maintainer's was changed to try it.
- **A pad's state arriving in a card.** The only setup here was held for a missing pad, so its cards opened their channels and nothing came.
- **Anything in Steam's overlay,** or steered by a pad.

| | maud, our own script | askama, our own script | maud, htmx 4 | maud, Datastar |
|---|---|---|---|---|
| The program, lines | 184 | 134, and 63 of templates | 192 | 207 |
| Script of ours | 40 lines | 40 lines | 7 lines | none |
| Script carried | Idiomorph, 10 kB | the same | htmx and its extension, 45 kB | Datastar, 36 kB |
| Crates, beyond plain's 266 | 4 | 8 | 4 | 5 |
| What a pick is | a message of ours on the socket | the same | a message htmx makes from attributes | a posted form |

Lines are as `wc` counts them, the libraries as they are carried, not compressed. All share 433 lines that make no HTML, and the card's 57 lines of script.

**Read from it:**

- **maud and askama come out even.** The macro is one file read top to bottom beside the Rust it calls; the templates look like the HTML they make and are checked when compiling just the same. Neither needed a workaround. What separates them is still only where the page's own sentences would be for gettext.
- **maud's newest release renamed its types** (`Markup` to `Html`, and `PreEscaped` is gone from its root), so "slow to change" was wrong of it; the old name still compiles, with a warning.
- **htmx's attributes took one wrong turn.** Its pages say `hx-ws-connect` may be written for `hx-ws:connect`; it isn't read unless a setting is changed, and a form then sends itself the browser's way and loads the page anew, with nothing logged. The colon form works, and maud takes it.
- **A value of ours can't go into a Datastar expression.** An expression is script, and escaping for HTML doesn't make a name safe inside one, so `@post('/start/{name}')` would be an injection by a profile's name. The program sends every name in a hidden field of a form. This is a rule a reviewer has to hold, where the other two have none like it.
- **Datastar was the least to wire for a live page,** and its retry and its "gone" line came nearly free. Its events and requests in place of a socket were no trouble.
- **Our own script is all of 40 lines and did everything asked of it,** the unfocused field aside, which is a setting of Idiomorph's to find or a few lines more.
- **The card is ours whichever is chosen.** With our script and with htmx it is the same socket and the same lines, which neither library touches; Datastar carries the state as a signal, which is tidier and unseen with a real pad.

**For the maintainer to decide,** and to try in the overlay first: which of the three keeps the page. Recommended as before, and now seen to work: maud with our own script and Idiomorph, for the least carried and nothing in the page a reviewer can't read whole; Datastar is the one to prefer if the page's script is to be nobody's to maintain here.

## The third spike

Built on 2026-12-27, after the maintainer said they would sooner have no JavaScript of the project's own and asked whether WebAssembly had been tried: it hadn't, this plan having set it aside on paper. [Four additions](../../spikes/web-interface/README.md#the-ones-that-came-after), each a way to have what runs in the page written in Rust or not written at all. The logic stays in the service in the first two and in the third's stand-in; only the fourth moves any of it.

A pad that isn't one was added for all of them, behind `WEB_SPIKE_STAND_IN`: the program makes up its state sixty times a second, so a card can be watched with no setup running.

**Seen, in Chrome, against the installed 0.5.0 daemon and the stand-in:**

- **A card drawn by the service keeps up.** The Datastar program's third page has its card as SVG made by maud and patched in at each state. About 55 patches a second reached the page of the stand-in's 60, the element was the same one throughout, and the service took 3% of one core, built for debugging. That page has no script of ours at all.
- **The page's script written in Rust does what the script did.** `wasm/page` is `own.js` and the card's drawing again, in Rust with `web-sys`, calling Idiomorph for the morph: a rename to a taken name was refused and said with the field's text, caret and focus kept, and the stand-in's card moved.
- **The window's own `.slint` files compile for the browser as they are,** at the first try, with two of Slint's features left out (the Wayland backend and gettext). The page is the real window: its panes, its lists with stand-in rows, a pad picked with a click, the focus moved with the arrow keys.
- **The Leptos application does all the second spike's pages did,** made in the browser from JSON: the refused rename said, the focused field kept and the one typed in and left kept too, since nothing is morphed; the card moved.
- **After the service restarts, a card stays still with our own script, in either language, and with the Leptos application:** the page's channel is opened again and the card's own socket isn't, the card being the same element as before. This was there in the second spike and not seen. With Datastar each card's stream is tried again as the page's is, and the card moved again by itself.

**Not seen:** anything in Steam's overlay, which is what these are for the maintainer to try: whether it loads WebAssembly at all, and how a page that is one canvas is steered there. Nor a real pad's state, nor a rename or a pick kept by the daemon, as before.

| | Datastar, the card drawn in Rust | Our script in Rust | The window's Slint | A Leptos application |
|---|---|---|---|---|
| Where the page is made | the service | the service | the browser, on a canvas | the browser |
| Script of ours | none | 6 lines, to start it | the same 6 | the same 6 |
| Carried | Datastar, 36 kB | Idiomorph, 10 kB; the module, 84 kB; its glue, 23 kB | the module, 6.5 MB; its glue, 96 kB | the module, 265 kB; its glue, 36 kB |
| Compressed, the module | | 37 kB | 2.2 MB | 101 kB |
| Rust of ours for the page | 75 lines, the card | 210, and the card's 113 | 82, of stand-ins | 321, and the card's 113 |
| Crates built for the browser | none | 27 | 241 | 174 |
| A second toolchain in each package | no | yes | yes | yes |
| What the service sends | HTML | HTML | nothing yet | JSON, in shapes written twice |

The glue is the JavaScript `wasm-bindgen` writes for each module; nobody edits it, and no module runs without it. The modules are as `wasm-opt -Os` leaves them.

**Read from it:**

- **No script of ours is reachable without WebAssembly.** Datastar's attributes with the card drawn in the service is all Rust on our side, in the one toolchain, and it is the one whose cards came back by themselves.
- **Rust in place of our script costs more than the script did.** 323 lines for 97, a module of 84 kB and 23 kB of written glue for 4 kB, and a compiler target, `wasm-bindgen`'s tool matched to the lock file's version and `wasm-opt` in the build of the Nix package, the deb, the rpm, the Arch package and the Flatpak. It still calls Idiomorph, which is JavaScript, and it reads as the script did: the browser's own calls, each fallible, with a closure handed over for every event.
- **Slint in the browser is the window's look for nothing, and only its look.** The files carry over untouched, which no other way here can say. But the page is one canvas: nothing in it is an element the browser, a screen reader or the overlay's own steering can find; no icon is drawn, the window's code finding them in the desktop's themes; no translation, without gettext; and the canvas takes the window's size, not the page's, so a short view cuts it off without a scroll. Slint's own pages say the web is for demonstration. What drives the window is the 82 lines of stand-ins here: the real code links zenoh, D-Bus and the clipboard, so it would need the service's JSON as the Leptos application does, and a second driver kept beside the window's.
- **The Leptos application is pleasant to write and is the shape this plan set aside, for the reasons seen.** Its components read well, and a field keeps its text with no morph and no care. But the screen's shapes are written out a second time in it, since the service's crate links the daemon's client and can't be built for a browser; the page is empty until 300 kB loads and runs; which page is shown isn't in the address without a router more; and each thing the service's page got from the interface model's own functions would be a field of JSON to add in two places.
- **A card that goes on by itself after a restart is worth more than it looked.** It is three more closures in a script of ours, and nothing with Datastar.

**For the maintainer to decide,** after trying them in the overlay: what keeps the page. Recommended now: maud with Datastar, the card drawn by the service. It is the only one of the eight with nothing of ours in the page and nothing more in a package's build, and its one rule, that no value of ours goes into an expression, is one a test can hold. Our own script with Idiomorph stays the least carried, for 100 lines of JavaScript. WebAssembly is worth its toolchain only if the page is to be an application, which would be a different plan from this one.

## The two taken further

The maintainer tried the third spike's Slint page in Steam's overlay on 2026-12-27: it loaded and could be steered, so the overlay's browser runs WebAssembly. They found it the best looking of all, and asked for both it and the page of HTML to be taken further before choosing: the Slint page given the daemon's own data, the page's size and its icons; the HTML given the window's look.

**The window's Slint, driven.** [`wasm/pane`](../../spikes/web-interface/wasm/pane/src/lib.rs) is now a second driver for the window's `.slint` files, fed the JSON the Leptos application reads. Seen in Chrome: the daemon's own pads and profiles in the window's lists; a running profile in the rail and in its pane, with its line and its pad; the window's own live card moving for the stand-in, and drawn at rest for a real pad in a running setup, which is the first real pad's state seen in any of these; every icon, sent by the service from the desktop's theme; the canvas as wide as the page. Start, Stop and a rename are wired and were not pressed, a setup of the maintainer's running at the time.

**The HTML, in the window's look.** [`styled`](../../spikes/web-interface/styled/src/main.rs) is maud and Datastar with each card drawn by the service, in the window's three columns, its theme's colors, dark and light, and the same icons as `<img>`. What is picked is in the address, so each row is a link. Seen in Chrome: both panes, the card moving, a rename refused and said with the field's text, caret and focus kept. No script of ours.

| | The window's Slint, driven | HTML in the window's look |
|---|---|---|
| Ours to write | 474 lines of a second driver, for what this small screen has | 430 lines of page, 100 of style |
| Carried | 6.6 MB, and 99 kB of glue; 2.2 MB compressed | Datastar, 36 kB |
| Crates more | 242, for the browser | 5 |
| A second toolchain in each package | yes | no |
| The look | the window's own, and it stays the window's as that changes | close, and kept close by hand |
| What a browser finds in the page | one canvas | 9 links, buttons and fields on a profile's page |
| The window's steering by keys and by a pad | not carried: see below | the browser's own, by Tab and by the overlay |
| Smaller than the window's least size | scrolls | the columns as they are; a narrow layout is CSS to write |
| Translations | none: Slint's gettext doesn't build for a browser | the service's, as the tray's and the model's |

**Read from it:**

- **The `.slint` files are the look and not the behavior.** Which pane is shown, the history behind Back, what is selected when a pane is returned to, and all of the steering by keys and by a pad are in the window's driver: 644 lines in `nav.rs` and `keys.rs` of its 7,482. None of it came along, and a click on the rail did nothing until this driver answered it. A web interface on Slint is that driver written again, against JSON, and both kept.
- **That second driver is the cost, and the spike's is the easy tenth of it.** It fills the lists, a status, a line and a card. A profile's form, with its fields by kind, its defaults and what is amiss with each, the dialogs, the settings and the About pane are the bulk of the window's driver, and each needs its values as JSON first: the interface model's functions run in the service and return Rust.
- **The overlay steered it,** by the maintainer's account, which was the open risk of a canvas. How well, against a page of links and fields that the overlay's own steering finds, is theirs to say after trying both.
- **A page of HTML can be made to look like the window for 100 lines of CSS,** since the window's theme is a table of colors and its layout three columns. It will drift as the window changes unless the colors are made one table that both read, which they could be: `theme.slint`'s values are literals.
- **The service finding icons in the desktop's themes works for both,** and is a route the web service would have either way.

**For the maintainer to decide,** after both in the overlay with a pad: which the web interface is. Recommended: the HTML in the window's look. It is one driver fewer, one toolchain, elements a pad and a screen reader find, and translations; and what it lacks beside Slint is a look that the stylesheet has now shown it can have. Slint in the browser is the choice if the window's exact look and one set of `.slint` files are worth a second driver and 6.6 MB, and its steering in the overlay proves good enough.

## Deviations

None yet.
