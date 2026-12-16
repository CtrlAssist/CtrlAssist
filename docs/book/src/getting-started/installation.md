# Installation

Most Linux users can install a pre-built package below. Choose the instructions for your distribution.

## Distro packages (.deb / .rpm / .pkg.tar.zst / Nix)

Pre-built packages are published on the [releases page](https://github.com/CtrlAssist/CtrlAssist/releases) for each tagged version, for x86_64 and arm64 (aarch64). The commands below pick the one that matches your machine. Each package is signed; to check one before you install it, see [Security & Supply Chain](../reference/security-supply-chain.md). The packages need glibc 2.39 or newer: Ubuntu 24.04, Debian 13, and any current Fedora or Arch.

```sh
{{#include ../generated/release-version.txt}}
export BASE=https://github.com/CtrlAssist/CtrlAssist/releases/download/v${VERSION}
```

### Debian / Ubuntu

```sh
ARCH=$(dpkg --print-architecture)   # amd64 or arm64
wget ${BASE}/ctrlassist_${VERSION}-1_${ARCH}.deb
sudo apt install ./ctrlassist_${VERSION}-1_${ARCH}.deb
```

### Arch / CachyOS

```sh
wget ${BASE}/ctrlassist-${VERSION}-1-$(uname -m).pkg.tar.zst
sudo pacman -U ./ctrlassist-${VERSION}-1-$(uname -m).pkg.tar.zst
```

### Fedora / RHEL

```sh
wget ${BASE}/ctrlassist-${VERSION}-1.$(uname -m).rpm
sudo dnf install ./ctrlassist-${VERSION}-1.$(uname -m).rpm
```

#### Bazzite / Silverblue

These immutable systems apply package changes after a reboot.

```sh
sudo rpm-ostree install ./ctrlassist-${VERSION}-1.$(uname -m).rpm
```

### NixOS

<details>
<summary id="nixos-module">NixOS module</summary>

The repository provides a NixOS module that wires up the daemon, the tray, the hiding service, the GUI and the CLI together. With flakes, add the repository as an input:

```nix
# flake.nix
{
  inputs.ctrlassist.url = "github:CtrlAssist/CtrlAssist";

  outputs = { nixpkgs, ctrlassist, ... }: {
    nixosConfigurations.your-host = nixpkgs.lib.nixosSystem {
      modules = [
        ctrlassist.nixosModules.default
        { services.ctrlassist.enable = true; }
      ];
    };
  };
}
```

<details><summary id="module-without-flakes">Without flakes</summary>

Without flakes, import a fetched copy of the repository (or one pinned with npins or niv); it evaluates to the same outputs the flake has:

```nix
# configuration.nix
let
  ctrlassist = import (builtins.fetchTarball "https://github.com/CtrlAssist/CtrlAssist/archive/main.tar.gz");
in
{
  imports = [ ctrlassist.nixosModules.default ];
  services.ctrlassist.enable = true;
}
```

</details>

<details><summary id="prebuilt-binaries-optional">Prebuilt binaries (optional)</summary>

By default the module builds CtrlAssist against your system's nixpkgs, so it compiles locally on every install and update. Each [release](https://github.com/CtrlAssist/CtrlAssist/releases) is also built by CI and published to the public `ctrlassist.cachix.org` binary cache, for x86_64 and aarch64 Linux. To use those builds instead, pin the repository to a release tag, trust the cache, and point the module at the repository's own package. With flakes:

```nix
# flake.nix
{
  inputs.ctrlassist.url = "github:CtrlAssist/CtrlAssist/vX.Y.Z"; # a release tag
  # No `inputs.ctrlassist.inputs.nixpkgs.follows`: it would change the build
  # and miss the cache.

  outputs = { nixpkgs, ctrlassist, ... }: {
    nixosConfigurations.your-host = nixpkgs.lib.nixosSystem {
      modules = [
        ctrlassist.nixosModules.default
        ({ pkgs, ... }: {
          nix.settings.substituters = [ "https://ctrlassist.cachix.org" ];
          nix.settings.trusted-public-keys = [
            "ctrlassist.cachix.org-1:bGlpD8WCqOqGDpJH9EEO9YqlCwH1V31N2nNv6IurgNY="
          ];
          services.ctrlassist.enable = true;
          services.ctrlassist.package =
            ctrlassist.packages.${pkgs.stdenv.hostPlatform.system}.default;
        })
      ];
    };
  };
}
```

<details><summary id="prebuilt-without-flakes">Without flakes</summary>

```nix
# configuration.nix
{ pkgs, ... }:
let
  # A release tag.
  ctrlassist = import (builtins.fetchTarball "https://github.com/CtrlAssist/CtrlAssist/archive/vX.Y.Z.tar.gz");
in
{
  imports = [ ctrlassist.nixosModules.default ];
  nix.settings.substituters = [ "https://ctrlassist.cachix.org" ];
  nix.settings.trusted-public-keys = [
    "ctrlassist.cachix.org-1:bGlpD8WCqOqGDpJH9EEO9YqlCwH1V31N2nNv6IurgNY="
  ];
  services.ctrlassist.enable = true;
  services.ctrlassist.package = ctrlassist.packages.${pkgs.stdenv.hostPlatform.system}.default;
}
```

</details>

The `nix.settings` lines take effect once a switch activates them, so pass the cache on the command line for the first switch, or it builds locally (without flakes, drop `--flake`):

```sh
sudo nixos-rebuild switch --flake .#your-host \
  --option extra-substituters https://ctrlassist.cachix.org \
  --option extra-trusted-public-keys ctrlassist.cachix.org-1:bGlpD8WCqOqGDpJH9EEO9YqlCwH1V31N2nNv6IurgNY=
```

Later switches pick the cache up from `nix.settings` alone.

</details>

`services.ctrlassist.enable` installs everything [below](#what-gets-installed) and starts the daemon and the tray with your session. The module's options, all under `services.ctrlassist`:

| Option | What it does |
|--------|--------------|
| `hiding` | The hiding service (on by default). Without it, controllers are grabbed instead; see [How It Works](../reference/how-it-works.md#hiding). |
| `realtime` | Lets users' services ask for real-time scheduling up to priority 10 (on by default), which keeps input latency steady on a busy machine. |
| `tray` | The tray, started with the graphical session (on by default). |
| `package` | The CtrlAssist package to use; set it for the [prebuilt binaries](#prebuilt-binaries-optional). |
| `logLevel`, `extraArgs` | The daemon's and the tray's log level, and extra `ctrlassist service daemon` arguments for anything the module doesn't expose. |

Types and defaults are in each option's description in [`module.nix`](https://github.com/CtrlAssist/CtrlAssist/blob/main/packaging/nix/module.nix).

</details>

## Flatpak (experimental)

For a system where a package can't be installed, such as SteamOS, CtrlAssist can run as a Flatpak. It is experimental and does less than a package: read [what is missing](#what-the-flatpak-lacks) first. On Bazzite, the [rpm above](#bazzite--silverblue) is the whole of CtrlAssist and the better choice. So far it has been tried on NixOS only, and don't install it beside a package: the two would each take your controllers.

It comes as one file, a bundle, on the [releases page](https://github.com/CtrlAssist/CtrlAssist/releases), for x86_64 only, and nowhere else: it is not on Flathub. With `VERSION` and `BASE` set as at the top of this page:

```sh
wget ${BASE}/ctrlassist-${VERSION}-x86_64.flatpak
flatpak install --user ./ctrlassist-${VERSION}-x86_64.flatpak
```

Flatpak fetches the runtime it needs from Flathub as it installs. The bundle is signed as the packages are; to check it first, see [Security & Supply Chain](../reference/security-supply-chain.md#checking-a-download). Nothing updates a Flatpak installed from a file: for a newer release, install that release's bundle the same way, and restart the daemon and the tray.

<details>
<summary id="flatpak-from-source">Building the bundle yourself</summary>

From the source tree, with Nix and Flatpak installed:

```sh
nix develop -c just flatpak-bundle
flatpak install --user ./target/flatpak/ctrlassist-x86_64.flatpak
```

</details>

### What the Flatpak is allowed

A Flatpak runs apart from the rest of your system and is given only what it asks for. Four of the things CtrlAssist asks for are broad, and Flatpak, or a tool such as Flatseal, will show them to you, so this is what each is for:

- **All devices** (`--device=all`). Controllers are read from `/dev/input`, and virtual controllers are made through `/dev/uinput` and `/dev/uhid`. Flatpak has nothing narrower that allows making one.
- **The network** (`--share=network`). CtrlAssist connects to nothing over it. Linux announces a controller being plugged in, and a virtual controller being ready, in a way that reaches only programs sharing the system's network, so without this the daemon never hears of either.
- **`/run/udev`, to read** (`--filesystem=/run/udev:ro`). What your system has already worked out about each device: it is how the daemon tells a controller from a keyboard, and how it finds the controllers plugged in before it started.
- **Your sound** (`--filesystem=xdg-run/pipewire-0`). A profile's [audio](../guide/audio.md) is made in PipeWire, which carries all the sound of your session, and an app that can reach it can play and record any of it. CtrlAssist makes its own devices there and joins them to your controllers. Without it everything else works.

The daemon needs the first three to see a controller at all. If it says the Flatpak has no network share, or isn't shown `/run/udev`, one has been taken away, in Flatseal or with `flatpak override`; give it back and start the daemon again.

The rest are small, for the window, the tray and Steam's controller settings; the [Flatpak's manifest](https://github.com/CtrlAssist/CtrlAssist/blob/main/packaging/flatpak/io.github.ctrlassist.CtrlAssist.yml) lists every one with its reason. With all devices and the network allowed, the Flatpak keeps little from CtrlAssist that a package would have: trust it as you would the package.

### What your system must already allow

A Flatpak can't change the system it runs on, so two things a package sets up are yours to check.

- **Making virtual controllers.** The daemon needs `/dev/uinput`. A system with Steam's own udev rules installed already gives you that, and the GUI's **Pads** page then offers the generic and Xbox virtual controllers.
- **A virtual DualSense** also needs `/dev/uhid` and the system's PlayStation controller driver loaded, which Steam's rules don't cover.

<details>
<summary id="flatpak-udev-rule">Adding the rule and the modules by hand</summary>

Where your system lets you write under `/etc`, these are the two files a package installs. Save the first as `/etc/udev/rules.d/70-ctrlassist.rules`:

```
{{#include ../../../../packaging/udev/70-ctrlassist.rules}}
```

and the second as `/etc/modules-load.d/ctrlassist.conf`:

```
{{#include ../../../../packaging/modules-load/ctrlassist.conf}}
```

Then restart, or load them now:

```sh
sudo modprobe -a uinput uhid hid-playstation
sudo udevadm control --reload
sudo udevadm trigger --subsystem-match=misc --sysname-match=uinput --sysname-match=uhid
```

</details>

### Starting it

Nothing starts the Flatpak's daemon or tray at login yet. Start each yourself, in a terminal of its own or from your desktop's autostart settings:

```sh
flatpak run --command=ctrlassist io.github.ctrlassist.CtrlAssist service daemon
flatpak run --command=ctrlassist io.github.ctrlassist.CtrlAssist service tray
```

Then open **CtrlAssist** from your application menu, or:

```sh
flatpak run io.github.ctrlassist.CtrlAssist
```

The `ctrlassist` command has a longer form too, which [Command Line](../guide/cli.md#from-the-flatpak) gives, and [Troubleshooting](../operations/troubleshooting.md#the-flatpak) says where the logs are.

### What the Flatpak lacks

- **The hiding service.** A running profile's controllers are grabbed, not hidden, as [How It Works](../reference/how-it-works.md#hiding) describes for a system without the service: Steam can still read a PlayStation controller beside the virtual one. A virtual DualSense has no motion or touchpad from a real controller behind it, and a game's lights and trigger effects don't reach one. A game that speaks to a DualSense itself may [stutter](../operations/troubleshooting.md#a-game-stutters-when-i-press-a-button), and a DualSense's [haptics](../guide/audio.md#haptics-follow-rumble) end with the first rumble.
- **A start at login, and a restart if the daemon stops.** You start it, as above.
- **Real-time scheduling** for the daemon, and **shell completion** for the command.
- **arm64.** The bundle is built for x86_64 only.

### Removing the Flatpak

```sh
flatpak uninstall --user --delete-data io.github.ctrlassist.CtrlAssist
```

Without `--delete-data` your profiles stay, under `~/.var/app/io.github.ctrlassist.CtrlAssist`.

## After installation

After a fresh install, the daemon and the tray start at your next graphical login, and the real-time limit takes effect then too. To start them now:

```sh
systemctl --user start ctrlassist-daemon ctrlassist-tray
```

Packages also install shell completion for the `ctrlassist` CLI (bash, zsh, fish); see the [Command Line](../guide/cli.md) page.

### Check that it works

Open **CtrlAssist** from your application menu. At the foot of its sidebar, **Daemon** and **Tray** should each have a green dot, and **Hiding** too where the hiding service is installed, and the **Pads** page should list your controllers. The **About** page says which release each part runs. If something is missing, see [Troubleshooting](../operations/troubleshooting.md).

<details><summary id="check-from-a-terminal">From a terminal</summary>

```sh
ctrlassist status
```

It should say the daemon is alive and which release it runs. Then `ctrlassist pads` lists the controllers it sees.

</details>

<details>
<summary id="what-gets-installed">What gets installed</summary>

- `ctrlassist`, the command, daemon and tray, and `ctrlassist-hider`, the hiding service.
- `ctrlassist-gui`, the GUI, with its entry in your desktop's application launcher (**CtrlAssist**) and a session bus file through which the tray's **Settings**, or a second launch, brings the open window to the front.
- The daemon and the tray as services of your user, enabled for every user and started at login. To opt out: `systemctl --user mask ctrlassist-daemon ctrlassist-tray`.
- The hiding service as a system service, started the first time it is needed, with a system user of its own, `ctrlassist-hider`, which it runs as, and a udev rule giving that user what it hides controllers with.
- A udev rule giving the person at the machine access to `/dev/uinput` and `/dev/uhid`, which virtual controllers are made through, and to the raw interface of a [Steam Controller](../guide/steam-controller.md), which CtrlAssist reads it through, and a setting that loads those and the system's PlayStation controller driver at boot.
- A setting that lets users' services ask for real-time scheduling up to priority 10.
- Shell completions for bash, zsh and fish.

</details>

## Optional Additions

<details>
<summary id="gnome-tray-icon-optional">GNOME tray icon (optional)</summary>

GNOME has no place for tray icons unless an extension adds one. Install and enable the AppIndicator extension (`gnome-shell-extension-appindicator`) to see the tray. Without it everything else works, notifications included, and you use the command.

</details>

## Removing it

On NixOS, set `services.ctrlassist.enable = false` and rebuild. Elsewhere, remove the package with your package manager. A daemon and a tray that are already running may carry on until you log out; to stop yours sooner, which gives back any controllers it hid:

```sh
systemctl --user stop ctrlassist-daemon ctrlassist-tray
```

Your profiles and what CtrlAssist remembers of your controllers stay, in `~/.config/ctrlassist` and `~/.local/state/ctrlassist`; delete those to remove them too.
