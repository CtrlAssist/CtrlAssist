# The AppImage spike (docs/plans/appimage.md): the packaged binaries put
# together by hand, and tried in a virtual machine for each session bus.
# It prints what it sees and asserts little. Thrown away with the plan.
#
#   FIXTURE=$(nix build .#fixture --no-link --print-out-paths) \
#     nix build --impure -L -f spikes/appimage broker   (or: reference, latency)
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

  check =
    implementation: script:
    pkgs.testers.runNixOSTest {
      name = "appimage-spike";
      nodes.machine = {
        services.dbus.implementation = implementation;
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
        environment.systemPackages = [ (builtins.storePath (builtins.getEnv "FIXTURE")) ];
      };
      testScript = ''
        APPIMAGE_SRC = "${appimage}"
        TREE = "${tree}"
      ''
      + builtins.readFile ./setup.py
      + builtins.readFile script;
      skipTypeCheck = true;
      skipLint = true;
    };
in
{
  inherit appimage tree;
  broker = check "broker" ./services.py;
  reference = check "dbus" ./services.py;
  latency = check "broker" ./latency.py;
}
