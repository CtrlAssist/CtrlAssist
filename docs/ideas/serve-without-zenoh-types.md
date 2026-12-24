# Serving from a client without zenoh's types

A client that serves something itself, which today is the tray with its settings, takes the zenoh session from `DaemonClient::session` and declares its queryables on it, and announces itself with `Announcement::declare` on the same session. `DaemonClient::with_session` takes one the other way. So zenoh's `Session` is part of the SDK's public API, and `session`'s documentation has to warn against subscribing to the keys the client itself follows.

The idea is a method that takes a closure and runs it on each session the client's connection has, as the SDK already does inside for a pad's mirror and for the announcement. The tray would hand it what to serve, and wouldn't hold a session or watch for the next one, which is most of its `serve_while_daemon`.

**Why deferred.** It is more than the change that introduced one session per daemon lifetime needed, and the tray is the only client that serves.

**Would bring it in.** A second client that serves; a change of transport, which the public `Session` would otherwise make a breaking one; or the SDK's API being reshaped, which the renaming of its names to the conventions was not: it kept the shape of these three, and renamed one, `Announcement::declare`.
