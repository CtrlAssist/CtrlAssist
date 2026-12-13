# The Stream Protocol

A game-streaming host makes a client's controllers on your computer and gives them to the game it streams. For CtrlAssist to stand between them, the host has to ask it which of those controllers a running profile is using, keep those away from the game, and give the game CtrlAssist's virtual controller in their place. This page is what the two say to each other. It is for whoever writes or changes a streaming host, not for playing.

Nothing released speaks it yet. It is written against [Moonshine](https://github.com/hgaiser/moonshine) with changes that have been tried and not yet offered to it, where the daemon is called a *remapper*: any program on the host that reads a stream's controllers and makes one of its own could answer in CtrlAssist's place.

## The socket

The daemon listens on a Unix stream socket, `moonshine.sock`, beside its own in your runtime directory (`$XDG_RUNTIME_DIR/ctrlassist/`), which only you can reach. The host connects once for each stream, as it sets the stream up, and keeps the connection for as long as the stream lasts. With no socket there, or once the connection ends, the stream has its controllers as it would with no CtrlAssist installed: a stream is never left without one for want of an answer.

The socket appears at its place only once it is listening, so a host that watches the directory can connect as soon as it sees it.

## Messages

Each message is one JSON object on a line of its own, ending in a newline, with a `type` that says which message it is. A reader skips a message whose `type` it doesn't know and a field it doesn't know, so either side can say more later. What a message means doesn't change within a version.

From the host:

| Message | Says |
|---|---|
| `{"type":"hello","version":1,"tag":"moonshine/1000/moonshine/"}` | First on a connection: the version the host speaks, and the tag the stream's devices carry at the start of their `phys`. |
| `{"type":"pad","index":0,"address":"00:11:03:e8:00:00"}` | A client's controller has come, the stream's `index`th, with the address its input device reports. The host keeps it from the game until it is answered. |
| `{"type":"node","index":0,"path":"/dev/input/event7"}` | A device node of that controller, open: one descriptor on it is passed beside this line, as ancillary data (`SCM_RIGHTS`). Sent for each of the controller's nodes, its raw node among them. |
| `{"type":"gone","index":0}` | That controller has gone. |

From the daemon:

| Message | Says |
|---|---|
| `{"type":"claim","index":0}` | A profile has the controller: keep it from the game. |
| `{"type":"keep","index":0}` | None does: the game has it. Said too of a controller that was claimed, once its profile lets it go. |
| `{"type":"output","path":"/dev/input/event9"}` | A virtual controller made for the stream, by one of its nodes: the game is to have every node of that device. |
| `{"type":"unsupported","version":1}` | The host's `hello` said a version the daemon doesn't speak; this is the one it does. The daemon says nothing more on the connection. |

## What each side may count on

- The daemon answers each `pad` with a `claim` or a `keep`, once it knows the controller, and again each time the answer changes. A controller it knows and sets aside, as one of its own making, it answers `keep` for, telling what the controller is by the nodes handed over: so a host hands over a controller's nodes as it asks about it. One it can tell nothing of it doesn't answer for. So a host must not wait for ever on an answer: it gives the game a controller nobody has answered for in a short while. It answered within ten milliseconds where that was measured; a host that waits for the answer before giving a controller to the game never shows the game a controller a profile is about to take.
- A controller the daemon can open for itself it opens; one it can't, it reads through the descriptors it was handed. So a host may keep a stream's controllers closed to everyone, the user's own programs among them, and CtrlAssist still reads them.
- The daemon keeps what it was handed only for as long as the connection lasts and the controller hasn't `gone`.
- The path in an `output` is taken on trust: the socket is reached by the stream's own user and nobody else.
