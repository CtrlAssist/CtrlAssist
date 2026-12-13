# Streaming with Moonshine

[Moonshine](https://github.com/hgaiser/moonshine) streams a game from your computer to a [Moonlight](https://moonlight-stream.org/) client, and makes the client's controllers on your computer for the game to read. CtrlAssist can stand between the two: a profile takes the controllers of the people on the couch at the other end, and the game gets CtrlAssist's one virtual controller in their place.

**This needs a Moonshine that has not been released.** Since 0.20, Moonshine runs each game in a sandbox of its own and keeps a stream's controllers to it, which shuts out every program outside it, CtrlAssist among them. The changes that let the two work together are written and have been offered to Moonshine as a branch, [`remapper`](https://github.com/CtrlAssist/moonshine/tree/remapper), of a copy of it. Until Moonshine has them, streaming through CtrlAssist means building Moonshine from that branch.

**None of this has been played.** It was built and tested in virtual machines with no graphics card and no Moonlight client, against Moonshine's own tools. A real stream, with Steam, is still to be tried.

## Setting it up

With that Moonshine installed, tell it where CtrlAssist listens, in `~/.config/moonshine/config.toml`:

```toml
[sandbox]
remapper = "/run/user/1000/ctrlassist/moonshine.sock"
```

The number is your user's, which `id -u` prints. Nothing is set up on CtrlAssist's side: the daemon listens there whenever it runs.

Your daemon has to be running when you stream, which it is if you are logged in at the computer. If you stream to a computer nobody is logged in at, turn on lingering for your user, as Moonshine itself needs, so that your daemon starts with the computer: `loginctl enable-linger`.

## Using it

Make a profile that names the stream's controllers, as you would for controllers plugged in at the desk. They are listed like any other once a client has connected with them, in the window, in `ctrlassist pads` and in the terminal, under the name Moonshine gives them, which ends in "(sandbox)". Make the profile [**Managed**](./profiles.md), and it starts when the client's controllers arrive. A managed profile of one controller has it before the game ever does; of two, the game has the first until the second arrives and the profile starts.

- **While the profile runs,** the game in the stream has CtrlAssist's virtual controller and none of the client's.
- **With no profile on them,** the game has the client's controllers, as with no CtrlAssist installed. So it does if CtrlAssist stops, or was never started.
- **A controller at the desk and one in the stream can share a profile.** Its virtual controller goes to the stream.
- **You change a running profile from the desk,** in the window or the tray, as you would any other: the stream has no window of CtrlAssist's. This is how it is built, and has not been tried on a stream.
- **A DualSense's motion, touchpad, lightbar and rumble** carry through a virtual DualSense, both ways.

## Several people streaming from one computer

Each person streams as their own user, with their own Moonshine and their own CtrlAssist daemon. Everyone's daemon lists everyone's stream controllers, and can use only its own: another person's say **No access**, and no profile of yours starts for one.

## What keeps a stream's controllers to the stream

Moonshine, with those changes, closes a stream's controllers to everything on the computer but itself and the game: the desktop's programs, another user's, and yours. CtrlAssist reads them because Moonshine hands them over, open, when it asks which of them a profile is using. Where Moonshine isn't set up to close them to your own programs, CtrlAssist opens them itself, and all the above holds the same. [The Stream Protocol](../reference/stream-protocol.md) is what the two say to each other.
