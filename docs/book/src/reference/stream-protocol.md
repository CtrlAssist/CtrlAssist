# The Stream Protocol

A game-streaming host makes a client's controllers on your computer and gives them to the game it streams. For CtrlAssist to stand between them, the host has to ask it which of those controllers a running profile is using, keep those away from the game, and give the game CtrlAssist's virtual controller in their place. This page is what the two say to each other. It is for whoever writes or changes a streaming host, not for playing.

Nothing released speaks it yet. It is written against [Moonshine](https://github.com/hgaiser/moonshine) with changes that have been tried and not yet offered to it, where the daemon is called a *remapper*: any program on the host that reads a stream's controllers and makes one of its own could answer in CtrlAssist's place.

## The socket

The daemon is a [Varlink](https://varlink.org) service on a Unix stream socket, `moonshine.sock`, beside its own in your runtime directory (`$XDG_RUNTIME_DIR/ctrlassist/`), which only you can reach. The host connects twice for each stream, as it sets the stream up, and keeps both connections for as long as the stream lasts. With no socket there, or once the connections end, the stream has its controllers as it would with no CtrlAssist installed: a stream is never left without one for want of an answer.

The socket appears at its place only once it is listening, so a host that watches the directory can connect as soon as it sees it.

## The interface

```varlink
interface io.github.ctrlassist.Remapper

# A stream, and the tag its devices carry at the start of their phys. It lasts as long as
# the connection it was begun on, which the three calls below are made on. sound, where
# the host has one, is the socket of the PipeWire its session's applications play to.
method Begin(tag: string, sound: ?string) -> ()
# A controller has come, with the address its input device reports. It is held back until
# Watch says whose it is.
method Pad(index: int, address: string) -> ()
# A device node of that controller, open: the fd'th descriptor passed beside the call is on it.
method Node(index: int, path: string, fd: int) -> ()
# That controller has gone.
method Gone(index: int) -> ()
# What changes for the stream with that tag, a reply for each change: a controller, by its
# index in the stream, that the remapper has or has no more, or a node of a controller it
# made for the stream.
# [Supports 'more' flag]
method Watch(tag: string) -> (pad: ?(index: int, claimed: bool), output: ?string)

# No stream was begun on the connection, or none has the tag.
error NoSession ()
```

Varlink is call and reply, and a connection whose replies stream takes no further call, which is why there are two:

- **On the first,** the host calls `Begin` with the stream's tag, and with `sound`, the socket of its session's PipeWire, where its applications play to one of their own, and waits for its reply. A host that sends no `sound`, or a path that isn't whole, is served as one whose applications play to the user's own PipeWire. The stream lasts as long as this connection. Then `Pad` for each controller the client connects, `Node` for each of that controller's device nodes, its raw node among them, and `Gone` when the controller leaves. Those three are one way (`"oneway": true`): nothing is replied.
- **On the second,** the host calls `Watch` with the same tag and `"more": true`. Each reply says one thing: `pad`, a controller a profile has (`claimed`, keep it from the game) or has no more (the game has it), or `output`, a node of a virtual controller made for the stream, every node of which the game is to have.

A descriptor is passed as systemd's services pass one: as ancillary data (`SCM_RIGHTS`) with the first byte of its call. `fd` is its place among those passed with the call, which is 0 for the one a `Node` has.

A service that isn't this one answers `Begin` with Varlink's own `org.varlink.service.InterfaceNotFound` or `MethodNotFound`, which is how a host learns that nothing here speaks to it. The interface is added to and not changed: a host passes over a field of a reply that it doesn't know, and a method that changed its meaning would be a new one.

`varlinkctl introspect` on the socket prints the interface as the running daemon has it.

## What each side may count on

- The daemon answers each `Pad` with a reply of `Watch` that says whether it is claimed, once it knows the controller, and again each time the answer changes. A controller it knows and sets aside, as one of its own making, it answers as not claimed, telling what the controller is by the nodes handed over: so a host hands over a controller's nodes as it asks about it. One it can tell nothing of it doesn't answer for. So a host must not wait for ever on an answer: it gives the game a controller nobody has answered for in a short while. It answered within ten milliseconds where that was measured; a host that waits for the answer before giving a controller to the game never shows the game a controller a profile is about to take.
- A controller the daemon can open for itself it opens; one it can't, it reads through the descriptors it was handed. So a host may keep a stream's controllers closed to everyone, the user's own programs among them, and CtrlAssist still reads them.
- But for a Steam Controller's raw node, the one its kernel driver, `hid-steam`, makes for programs that read the controller whole: while anything has it open, the driver takes the controller's other nodes away. So the daemon doesn't keep that node when it is handed, and reads such a controller only where the host leaves the node open to the user.
- The daemon keeps what it was handed only for as long as the stream lasts and the controller hasn't gone.
- The path in an `output` is taken on trust: the socket is reached by the stream's own user and nobody else.
