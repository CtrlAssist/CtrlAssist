# Under live preview the window rebuilds every row at each change

The window keeps a pane's scroll position and the focused control through a change by replacing its rows' data in the model Slint already has (`models.rs`'s `sync`), so that the components a `for` built from it stay. With Slint's live preview on, which `just gui-start` turns on unless `GUI_LIVE=false`, that doesn't hold: after any change to a profile, made in the window or reported by the daemon, the profile's detail is back at its top.

**What is known.** Seen on the dev window, driven through its MCP server, on 2026-12-20: a profile scrolled to its Audio card and changed from a terminal was at its top again, twice. A test of the same steps (scroll, a pick from a dropdown, the save, the daemon's answer) keeps the pane where it was as the window is built for a package, and loses it built with `slint/live-preview` and run with `SLINT_LIVE_PREVIEW=1`. So an installed window doesn't do this.

**What is not.** Why. Under live preview the window's UI runs in Slint's interpreter, and the likely cause is that the model the window reads back from a property is no longer the `VecModel` it set, so `sync` takes every change for new rows; Slint's source wasn't read for it. Whether focus is lost the same way wasn't looked at, and neither were the other panes.

**Risk.** Low, and only for whoever works on the window: scroll and focus across a change can't be judged with live preview on, and a real fault of that kind could be taken for this one.

**Mitigation.** `GUI_LIVE=false just gui-start` builds the window as a package does, with the MCP server still on.

**Closes when** the cause is found in Slint and either reported upstream, should a model set from Rust be meant to keep its identity under the interpreter, or worked around here, as by the window keeping the models it made and not reading them back.
