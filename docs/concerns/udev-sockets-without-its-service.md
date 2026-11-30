# With udev's sockets there and its service unable to start, a pad is waited for without end

Whatever makes a pad waits, with no time limit, for udev to announce it ([the control side](../architecture.md#the-control-side)), and first asks whether udev runs at all, failing at once where it doesn't. It asks as udev's own library does (`udev_queue_get_udev_is_active`): whether `/run/udev/control` is there. That file is udev's socket, which systemd holds for it, so it is there on a machine whose udev service is stopped, masked or failing while its sockets are left: nothing answers there, and a pad made then is waited for and never announced. The daemon's watch for pads hears nothing there either, and says nothing of it.

Nothing better to ask was found. An ordinary user's connection to the socket is refused whether udev runs or not; and stopping the service alone doesn't make the state, its sockets starting it again at the kernel's next event (seen in a VM on systemd 262, where stopping the sockets takes the file away).

**Risk.** Low. It takes a udev service that can't start on a machine that otherwise runs, where far more than CtrlAssist is broken. A setup started there never comes up, and stopping it or the daemon ends the wait.

**Mitigation.** None. The check in a VM holds the other side: with udev's sockets stopped no pad is made, and the command says why.

**Closes when.** udev gives an ordinary user a way to ask whether its daemon is answering, or the state is found not to come about.
