# The web interface's rendering spike

The same screen drawn several ways, to compare what each costs. Throwaway: a workspace of its own outside the project's, removed once the web service is built. [The plan](../../docs/plans/web-interface.md) has what was found.

Run one from this directory, inside the project's dev shell, with a daemon running; then open <http://127.0.0.1:7878/>. They listen on the same port, so one at a time. The newest are under [The four that came after](#the-ones-that-came-after). Each is a client of the daemon on the user's own socket, as the tray is: **Start, Stop, Rename and a pad picked for a part act on the real profiles.** A daemon older than this branch answers a kept profile in a form these can't read.

## The four to compare

Two pages each, Profiles and Pads. A profile has its name in a field to rename it, its status and line, a list for each part's pad, and Start or Stop. A pad in a running setup has a card drawn from its state as it changes. Each page comes back by itself after the service restarts, and says so while it is gone.

| | Makes the HTML with | Kept in the browser by | Channel | Run |
|---|---|---|---|---|
| [`own-maud`](own-maud/src/main.rs) | maud, a macro in Rust | [our own script](assets/own.js) and Idiomorph | one WebSocket | `cargo run -p web-spike-own-maud` |
| [`own-askama`](own-askama/src/main.rs) | askama, [two template files](own-askama/templates/) | the same script | the same | `cargo run -p web-spike-own-askama` |
| [`htmx`](htmx/src/main.rs) | maud | htmx 4 and its WebSocket extension, by attributes | one WebSocket | `cargo run -p web-spike-htmx` |
| [`datastar`](datastar/src/main.rs) | maud | Datastar, by attributes | server-sent events, and a request for each pick | `cargo run -p web-spike-datastar` |

`own-maud` and `own-askama` differ only in how the page is written; `own-maud`, `htmx` and `datastar` only in what keeps it. Read those against each other.

What all four share is in [`common`](common/src/lib.rs), which makes no HTML:

- **Loopback only, port 7878,** and a request whose `Host` isn't that address, or whose `Origin` is another page's, is refused with 403. No token: another user of the machine could reach it.
- **Everything shown and asked is the interface model's** (`ctrlassist::interface`): the lists' order, a profile's status with its word and tone, its line, what is amiss, a pad's label, a part's value, the requests, the one asking in turn, and what is said of each outcome.
- **The style, and [the pad card's drawing](assets/pad.js),** which no library draws: with our own script and with htmx it is a WebSocket for each card, and with Datastar a stream that patches a signal the card's attribute reads.

The libraries are carried in [`vendor/`](vendor/), each with its license: Idiomorph 0.7.4, htmx 4.0.2 with its `hx-ws` extension, Datastar 1.0.5.

**To watch a card with no setup running,** set `WEB_SPIKE_STAND_IN` to anything (in fish, `env WEB_SPIKE_STAND_IN=1 cargo run -p …`): the Pads page gains a pad that isn't one, whose sticks, triggers and buttons the program moves sixty times a second.

## The ones that came after

Each a way to have what runs in the page written in Rust, or not written at all. Three are built for the browser as WebAssembly, in [a workspace of their own](wasm/Cargo.toml): **run `just wasm` in this directory first,** which builds them into `wasm/pkg/` with the toolchain [`shell.nix`](shell.nix) pins (the project's compiler with the browser's target, `wasm-bindgen`'s tool and `wasm-opt`). The first build takes a few minutes, most of it Slint.

| | What it is | Run, then open |
|---|---|---|
| The card drawn in Rust | [`datastar`](datastar/src/main.rs)'s third page: the service draws each card as SVG and patches it in, so the page has no script of ours at all | `cargo run -p web-spike-datastar`, <http://127.0.0.1:7878/drawn> |
| Our script in Rust | [`wasm/page`](wasm/page/src/lib.rs): `own.js` and the card's drawing again, in Rust, under `own-maud`'s same pages | `cargo run -p web-spike-own-maud -- wasm`, <http://127.0.0.1:7878/> |
| The window's Slint | [`wasm/pane`](wasm/pane/src/lib.rs): the settings window's own `.slint` files compiled for the browser, painted on a canvas, and driven by the JSON the service sends: the daemon's pads and profiles, Start, Stop, a rename, a pad's live card, and its icons from the desktop's theme | `cargo run -p web-spike-browser`, <http://127.0.0.1:7878/slint> |
| HTML in the window's look | [`styled`](styled/src/main.rs): maud and Datastar with each card drawn by the service, in the window's three columns, [its theme's colors](assets/window.css) and its icons; no script of ours and nothing built for the browser | `cargo run -p web-spike-styled`, <http://127.0.0.1:7878/> |
| A Leptos application | [`wasm/app`](wasm/app/src/lib.rs): both pages made in the browser from JSON that [`browser`](browser/src/main.rs) sends, which sends no HTML | `cargo run -p web-spike-browser`, <http://127.0.0.1:7878/> |

**Whether the interface model's one asking runs in a browser** is [`wasm/asking`](wasm/asking/src/lib.rs): the SDK's own `asking.rs` and `lanes.rs` compiled for the browser as they are, asked for one thing. `cargo run -p web-spike-browser`, then <http://127.0.0.1:7878/asking>, which writes what came of it. It builds, and doesn't run: with no runtime of tokio's, the first thing asked panics, "there is no reactor running"; inside a runtime made and entered, it is asked and never answered, nothing in a browser driving the runtime.

[`wasm/card`](wasm/card/src/lib.rs) is the card's drawing in Rust, which the page's script and the Leptos application share. The script none of the three can be without is [six lines that start a module](assets/load.js), and the glue `wasm-bindgen` writes beside each.

## The first two

One page, the profiles with Start and Stop, sent whole and swapped in whole. Kept for what they found.

| | Makes the page with | Run |
|---|---|---|
| [`plain`](plain/src/main.rs) | strings of HTML, escaped by hand | `cargo run -p web-spike-plain` |
| [`leptos`](leptos/src/main.rs) | Leptos components rendered in the service, nothing hydrated | `cargo run -p web-spike-leptos` |
