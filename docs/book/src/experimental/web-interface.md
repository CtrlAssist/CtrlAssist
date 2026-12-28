# Web interface

The settings window can be opened as a page in a web browser on the same computer. It is meant for Steam's Big Picture mode and the Steam overlay, whose built-in browser can show it without leaving a game, steered with a controller. It is experimental: read [what to know first](#what-to-know-first).

The page is the same window, with the same panes. The [GUI & Tray](../guide/gui-tray.md) page describes them.

## Turning it on

The web interface is off until you turn it on, and so far only the NixOS package carries it.

On NixOS, set the module's option and rebuild:

```nix
services.ctrlassist.web = true;
```

It then starts each time you log in. To have it only when you want it, leave the option off and run this in a terminal, which keeps running until you stop it with Ctrl+C:

```sh
ctrlassist service web
```

## Opening it

Open this address in a browser on the same computer:

```text
http://127.0.0.1:7878/
```

In Steam, open the overlay's web browser, or the browser in Big Picture mode, and enter the same address. Add it as a bookmark there so you don't have to type it again.

If another program already uses that port, start the web interface with another one, and use that number in the address:

```sh
ctrlassist service web --port 7900
```

## What to know first

- **Other people logged in to the same computer can open it too,** and change your profiles through it. It can't be reached from another computer. If you share the computer with someone you wouldn't hand your controller settings to, leave it off.
- **Only the NixOS package has it.** With another package, `ctrlassist service web` says that no page is installed.
- **It leaves a few things out** that the window has: showing a profile's file in your file manager, your desktop's accent color, and other languages.
- **It keeps its own preferences,** such as couch mode, in the browser, apart from the window's.
