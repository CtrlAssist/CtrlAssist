# What the interfaces still do each their own way

[The interface model](../architecture.md#the-interface-model) has what the settings window, the terminal interface and the tray show alike and ask alike. These are the things one of them still does by a rule of its own, where the model has one or could.

The idea is each of them moved onto the model, so that the three can't drift.

- **The terminal interface's cursor follows a rename by its own rule.** It goes ahead to the name it expects and comes back by `App::unrenamed` when the rename is refused. The model's `UnderWay` has the same for the window's selection; the two do the same for a person and are written twice.
- **The tray never passes a pick over for the one after it,** where the model does for a change still waiting. The tray counts each pick it asked, to tell a restart that came of one from news of the setup, and counts it answered when the daemon answers it; one passed over would be answered by nobody. Moving it wants that count taught about a pick that was carried.
- **The tray says a setup's phase in sentences of its own,** and no status of a profile at rest, so it says neither Saving nor Applying. A sentence is one message, and the tray goes by the model's status and not by its word.
- **The tray's and the window's own types for what is asked** each give the model's request in one place. Folded into the model's type they would be one, at the cost of the model knowing what only one interface has: the tray's aim, the window's hand-over as its own shape.
- **The terminal interface takes no locale,** so it shows the model's messages and its own in English whatever the language. Taking one is a switch, with the rule the tray has: before any thread.
- **The window's Settings and About pages, the tray's notifications and what counts as news, and the diagnostic bundle** were never in the model.

**Why deferred.** Each works, and each is small. The model was made so that the web interface could be the window's driver and not a fourth copy, which it is.

**Would bring it in.** A fourth interface that needs one of them; or a bug that is one interface disagreeing with another about any of these.
