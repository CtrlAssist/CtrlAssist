# The connected clients shown in the window and the terminal interface

Each client that stays connected is listed, with its kind and its version, and `ctrlassist status` prints the list. The settings window's About page and the terminal interface show only whether a tray is there.

The idea is a row for each connected client on the About page, and the same in the terminal interface. A web interface, when there is one, would be a kind of its own in the list.

**The WebUI's own row.** The page is the settings window, so on its About pane the row that says GUI describes the page. Left so by the maintainer on 2026-12-28, for this idea: with a row for each client, the page's would say WebUI, with the web service's address where the window's row has its name on the session bus.

**Why deferred.** The maintainer chose to do it with the terminal interface's work toward parity with the window.

**Would bring it in.** That work; or a bug report that turns on which clients were running, which the diagnostics bundle would then want too.
