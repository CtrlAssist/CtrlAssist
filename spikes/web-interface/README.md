# The web interface's rendering spike

The same one screen drawn two ways, to compare what each costs: the profiles in the order every interface lists them, each with its status, its line and what is amiss, a Start or Stop for each, and the page kept up as the daemon's state changes. Throwaway: a workspace of its own outside the project's, removed once the web service is built. [The plan](../../docs/plans/web-interface.md) has what was found.

| | Makes the page with | Run |
|---|---|---|
| [`plain`](plain/src/main.rs) | strings of HTML, escaped by hand | `cargo run -p web-spike-plain` |
| [`leptos`](leptos/src/main.rs) | Leptos components rendered in the service, nothing hydrated | `cargo run -p web-spike-leptos` |

Run either from this directory, inside the project's dev shell, with a daemon running; then open <http://127.0.0.1:7878/>. Both listen on the same port, so one at a time. Each is a client of the daemon on the user's own socket, as the tray is: Start and Stop on the page start and stop real profiles.

What both share, each in its own file so that either reads whole:

- **Loopback only, port 7878,** and a request whose `Host` isn't that address, or whose `Origin` is another page's, is refused with 403. No token: another user of the machine could reach it.
- **Everything shown and asked is the interface model's** (`ctrlassist::interface`): the list's order, a profile's status with its word and tone, its line, what is amiss, the requests, the one asking in turn, and what is said of each outcome.
- **The page's body is sent whole over a WebSocket** at each change and swapped in by a few lines of script, which put the focus back on the button it was on and send each click.
