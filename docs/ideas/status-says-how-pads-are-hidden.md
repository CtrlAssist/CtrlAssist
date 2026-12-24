# `status` saying how pads are hidden

The tray's menu has a line, just above Settings, that says how a setup's pads are kept from games and whether the input thread has real-time scheduling: "Hiding: service · Real-time: yes". The daemon publishes both in its state, and the window's About pane shows them, the terminal interface the first. `ctrlassist status` prints the daemon's liveliness, its version and its audio, and neither of these, as text or as JSON; `ctrlassist setups` says nothing of hiding either.

**Why deferred.** Nobody has asked. The guide once said the two commands show it, and was corrected to say the tray does.

**Would bring it in.** A machine with no tray, where the terminal interface isn't wanted: a script that checks the hiding service is in use before a game starts, or a bug report from one.
