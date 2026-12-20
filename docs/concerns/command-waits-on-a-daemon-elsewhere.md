# A command waits without end where the daemon's unit runs on another socket

A command that acts, finding no daemon on the user's own socket, asks the session bus for one and waits for its answer. Where the daemon's unit is running already, told to listen elsewhere (`ctrlassist service daemon --socket …`, as by the NixOS module's `extraArgs`), the bus asks systemd for a unit that is up, gets nothing new, and waits for a name that daemon never takes: the command hangs where it used to say there is no daemon. Seen in both virtual machine checks on 2026-12-20, on dbus-broker and on dbus-daemon: no answer in 150 seconds. A unit that fails as it starts is no such case: the command had its refusal at once, on both.

The window, the tray and the terminal interface ask from a task of their own, so there it is a request left out and nothing waited on.

**Risk.** Low: the daemon is on another socket only where its user put it there, and every command then needs `--socket` to reach it, with which nothing is asked of the bus. What changed is how forgetting it looks.

**Mitigation.** None in the code. A wait bounded by a duration would be a new timeout; a daemon on another socket taking the name would point clients at a socket they aren't on.

**Closes when.** The command can tell a unit that is up without the name from one still starting, as by asking systemd for the unit's state where there is a systemd, or the bus is asked without the answer being waited for.
