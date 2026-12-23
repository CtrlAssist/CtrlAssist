# AppImage

CtrlAssist as one file: download it, make it executable and open it, with nothing to install. It suits a system that takes none of the packages, such as openSUSE Tumbleweed, or a try before installing one. It is experimental and does less than a package: read [what is missing](#what-the-appimage-lacks) first. The rest of this guide is written for the packages; what differs here is on this page. On Bazzite and Silverblue, the [rpm](../getting-started/installation.md#bazzite--silverblue) is the whole of CtrlAssist and the better choice.

It is on the [releases page](https://github.com/CtrlAssist/CtrlAssist/releases), for x86_64 and arm64. It holds the packages' own programs, so it needs what they need: see [Requirements](../reference/requirements.md), the C library above all.

```sh
{{#include ../generated/release-version.txt}}
export BASE=https://github.com/CtrlAssist/CtrlAssist/releases/download/v${VERSION}
wget ${BASE}/ctrlassist-${VERSION}-$(uname -m).AppImage
chmod +x ctrlassist-${VERSION}-$(uname -m).AppImage
```

It is signed, and [checked](../reference/security-supply-chain.md#checking-a-download) as a package is. Keep it where it can stay, such as a folder of your own for applications: [starting at login](#starting-it) goes by where it is.

## Starting it

Open the file from your file manager, or run it. The window starts the daemon and the tray if they aren't running, and both stay when you close it.

If nothing opens, run it from a terminal to see why. An AppImage needs `fusermount3`, or the older `fusermount`, which most desktops have; without either it says so, and still runs unpacked:

```sh
./ctrlassist-*.AppImage --appimage-extract-and-run
```

**At login.** The window's **Settings** has a **Start at login** switch, which is on: having opened the window once, you have the tray and the daemon at every login until you turn it off. If you move or rename the file, open it once from its new place. If you delete it, nothing is started.

To stop everything it is running:

```sh
systemctl --user stop ctrlassist-tray ctrlassist-daemon
```

**With CtrlAssist installed.** Beside a package, the AppImage's window uses the package's daemon and tray and starts none of its own.

## Letting it make virtual controllers

Most systems let nobody make a virtual controller until a rule allows it. A package brings that rule; the AppImage has a command that puts it in place:

```sh
sudo ./ctrlassist-*.AppImage system install
```

You need it if a profile fails to start and the message says to run this command, or if the GUI's virtual DualSense or [Steam Controller](../guide/steam-controller.md) can't be made. It takes effect at once, and at every start of the system after that: start your profile again.

It gives the person at the machine [what a package gives](../reference/security-supply-chain.md#what-runs-with-privilege), and nothing of CtrlAssist's runs as root afterwards. A Flatpak of CtrlAssist on the same system benefits from it too.

<details>
<summary id="what-system-install-writes">What it writes</summary>

- `/etc/udev/rules.d/70-ctrlassist-local.rules`, the packages' rule for `/dev/uinput`, `/dev/uhid` and a Steam Controller's raw interface.
- `/etc/modules-load.d/ctrlassist-local.conf`, the kernel modules those need, loaded at each start of the system.
- `/etc/atomic-update.conf.d/ctrlassist.conf`, on SteamOS, which asks its updates to keep the other two.

It leaves a file of the same name that it didn't write alone, and says so.

</details>

To take it away again:

```sh
sudo ./ctrlassist-*.AppImage system remove
```

**If you install a package later,** run `system remove` as well, with the package's own `ctrlassist` if the AppImage is gone. The package's rule works beside the old one, but the old one goes on allowing what it did, even if a later release allows less.

## A newer release

Nothing updates an AppImage by itself. Download the newer file and open it: it takes over at login from the older. A daemon and a tray that are running stay as they were until you [stop](#starting-it) them and open the window again, or log out and in. Then the old file can be deleted.

## Using the command

The file is the [command](../guide/cli.md) too, with the same words after it:

```sh
./ctrlassist-*.AppImage status
```

## What the AppImage lacks

- **A hiding service.** Without one, a running profile's controllers are grabbed, not hidden, as [How It Works](../reference/how-it-works.md#hiding) describes: Steam can still read a PlayStation controller beside the virtual one, and a virtual DualSense has no motion or touchpad from the real controller behind it. A game that speaks to a DualSense itself may [stutter](../operations/troubleshooting.md#a-game-stutters-when-i-press-a-button).
- **Real-time scheduling** for the daemon, unless your system already allows it, so input may be late when the system is very busy.
- **An entry in your application menu.** A tool such as Gear Lever makes one from the file.
- **Shell completion** for the command.

## When something is wrong

[Troubleshooting](../operations/troubleshooting.md) holds here too, its `systemctl --user` and `journalctl` lines included. What differs:

- **"no virtual pad can be made", or a profile fails saying to run a command:** see [Letting it make virtual controllers](#letting-it-make-virtual-controllers).
- **Hiding** is `grab`: the AppImage brings no hiding service.
- **It doesn't start at login:** open the window once from where the file is now, and look at the **Start at login** switch. The switch isn't there beside an installed CtrlAssist, or where the file has a folder beside it that ends in `.home` or `.config`, an AppImage's portable mode. A `$` in the file's name can keep it from starting too: rename it and open it once.
- **Portable mode** moves the window's own settings alone. Your profiles stay in your home folder.

## What has been tried

- **In NixOS virtual machines** with nothing of CtrlAssist installed: the window, the daemon and the tray, a profile on made-up controllers, `system install` and `system remove`, and a logout and a login.
- **In containers** of Debian, Ubuntu, Fedora, Arch and openSUSE Tumbleweed: that it runs as far as saying its release and that no daemon is up.

No real controller, no real desktop, SteamOS, or a system with SELinux has been tried, nor whether what `system install` wrote is kept by a SteamOS update. Reports are welcome.

## Removing the AppImage

In this order, since the file itself does the first two:

1. Turn off **Start at login** in the window's **Settings**.
2. If you ran `system install`, run `system remove`.
3. [Stop](#starting-it) the daemon and the tray, and delete the file.

Your profiles and what CtrlAssist remembers of your controllers stay, where a [package's](../getting-started/installation.md#removing-it) do.
