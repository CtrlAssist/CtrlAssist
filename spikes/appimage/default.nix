# The AppImage spike (docs/plans/appimage.md): the packaged binaries put
# together by hand, and tried in a virtual machine for each session bus.
# It prints what it sees and asserts little. Thrown away with the plan.
#
#   FIXTURE=$(nix build .#fixture --no-link --print-out-paths) \
#     nix build --impure -L -f spikes/appimage broker   (or: reference, latency,
#     copy, noexec, zram, diskswap; and of the built AppImage, opened,
#     openedReference, openedNoexec, login, loginReference)
let
  root = ../..;
  lock = builtins.fromJSON (builtins.readFile (root + "/flake.lock"));
  pin = lock.nodes.nixpkgs.locked;
  pkgs = import (fetchTarball {
    url = "https://github.com/${pin.owner}/${pin.repo}/archive/${pin.rev}.tar.gz";
    sha256 = pin.narHash;
  }) { };
  dist = root + "/target/x86_64-unknown-linux-gnu/dist";

  runtime = pkgs.fetchurl {
    url = "https://github.com/AppImage/type2-runtime/releases/download/20251108/runtime-x86_64";
    sha256 = "2fca8b443c92510f1483a883f60061ad09b46b978b2631c807cd873a47ec260d";
  };

  # Copied and not run through a derivation's fixup, so the binaries are
  # the packages' to the byte.
  tree = pkgs.runCommandLocal "ctrlassist-appdir" { dontFixup = true; } ''
    mkdir -p $out/usr/bin
    install -m755 ${./AppRun} $out/AppRun
    install -m755 ${dist + "/ctrlassist"} $out/usr/bin/ctrlassist
    install -m755 ${dist + "/ctrlassist-gui"} $out/usr/bin/ctrlassist-gui
  '';
  appimage = pkgs.runCommandLocal "ctrlassist.AppImage" { nativeBuildInputs = [ pkgs.squashfsTools ]; } ''
    mksquashfs ${tree} image.sqfs -comp zstd -all-root -no-progress -quiet
    cat ${runtime} image.sqfs > $out
    chmod +x $out
  '';

  # One message in German, to see the tray find its catalogs.
  catalog = pkgs.runCommandLocal "ctrlassist-tray.mo" { nativeBuildInputs = [ pkgs.gettext ]; } ''
    printf '%s\n' 'msgid ""' 'msgstr "Content-Type: text/plain; charset=UTF-8\n"' "" \
      'msgid "Settings"' 'msgstr "Einstellungen"' > tray.po
    msgfmt -o $out tray.po
  '';

  # What `just package-appimage` made.
  built = dist + "/ctrlassist-0.5.1-x86_64.AppImage";

  check = checkOf appimage;
  checkOf =
    file: implementation: script:
    pkgs.testers.runNixOSTest {
      name = "appimage-spike";
      nodes.machine = {
        services.dbus.implementation = implementation;
        i18n.extraLocales = [ "de_DE.UTF-8/UTF-8" ];
        # What a distribution has at the usual paths: the ELF interpreter
        # and the libraries the packages declare.
        programs.nix-ld = {
          enable = true;
          libraries = with pkgs; [
            systemd
            udev
            fontconfig
            libGL
            wayland
            libxkbcommon
          ];
        };
        boot.kernelModules = [
          "uinput"
          "uhid"
          "hid-playstation"
          "joydev"
        ];
        services.udev.packages = [
          (pkgs.writeTextDir "lib/udev/rules.d/70-ctrlassist.rules" (
            builtins.readFile (root + "/packaging/udev/70-ctrlassist.rules")
          ))
        ];
        # The packages' real-time drop-in, for the bench to be the
        # daemon's own case.
        systemd.services."user@".serviceConfig.LimitRTPRIO = 10;
        users.users.alice = {
          isNormalUser = true;
          uid = 1000;
          password = "alice";
        };
        services.cage = {
          enable = true;
          user = "alice";
          program = "${pkgs.coreutils}/bin/sleep infinity";
        };
        # The setuid fusermount3 a desktop distribution has.
        programs.fuse.enable = true;
        hardware.graphics.enable = true;
        virtualisation.qemu.options = [ "-vga none -device virtio-gpu-pci" ];
        virtualisation.memorySize = 3072;
        virtualisation.cores = 4;
        virtualisation.diskSize = 4096;
        # An icon theme, as any desktop has: with none, the tray took five
        # seconds to look for its icons before it came up.
        environment.systemPackages = [
          pkgs.kdePackages.breeze-icons
          # gio, a second reader of an autostart entry.
          pkgs.glib.bin
          (builtins.storePath (builtins.getEnv "FIXTURE"))
        ];
      };
      testScript = ''
        APPIMAGE_SRC = "${file}"
        TREE = "${tree}"
        CATALOG = "${catalog}"
      ''
      + builtins.readFile ./setup.py
      + pkgs.lib.concatMapStrings (part: if builtins.isPath part then builtins.readFile part else part) (
        pkgs.lib.toList script
      );
      skipTypeCheck = true;
      skipLint = true;
    };
in
{
  inherit appimage tree;
  broker = check "broker" ./services.py;
  reference = check "dbus" ./services.py;
  latency = check "broker" ./latency.py;
  copy = check "broker" [
    ./second.py
    ./copy.py
  ];
  noexec = check "broker" [
    ./second.py
    ./noexec.py
  ];
  zram = check "broker" [
    "SWAP, PERIOD = \"zram\", 1\n"
    ./second.py
    ./swap.py
  ];
  diskswap = check "broker" [
    "SWAP, PERIOD = \"disk\", 1\n"
    ./second.py
    ./swap.py
  ];
  opened = checkOf built "broker" [
    "NOEXEC = False\n"
    ./second.py
    ./opened.py
  ];
  openedReference = checkOf built "dbus" [
    "NOEXEC = False\n"
    ./second.py
    ./opened.py
  ];
  openedNoexec = checkOf built "broker" [
    "NOEXEC = True\n"
    ./second.py
    ./opened.py
  ];
  login = checkOf built "broker" [
    ./second.py
    ./login.py
  ];
  loginReference = checkOf built "dbus" [
    ./second.py
    ./login.py
  ];
}
