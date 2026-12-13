# One machine, two users who each stream: alice, who also has a graphical
# session at the seat, and bob, who has none. Each has a CtrlAssist daemon
# of their own, started by lingering as Moonshine's own service is.
#
# No Moonlight client and no GPU: a stream is Moonshine's own
# `moonshine-sandbox-test`, which runs a command in the sandbox an
# application gets, and its pads are that tool's or `moonshine-pad-test`'s.
# What Moonshine's server adds to that (a session's name, an application's
# options) is not run here.
{
  pkgs,
  name,
  moonshine,
  script,
  fixture,
  sdl-probe,
  package,
  module,
  # Whether each user that streams has a group of their own, `moonshine-<user ID>`, which
  # the fork's rule then gives a stream's devices to in place of the user.
  groups ? false,
}:
pkgs.testers.runNixOSTest {
  name = "ctrlassist-moonshine-${name}";

  nodes.machine = {
    imports = [ module ];
    services.ctrlassist = {
      enable = true;
      inherit package;
    };

    # The checks' desk pads are the test crate's fake ones, which a daemon
    # takes for pads only when asked to.
    systemd.user.services.ctrlassist-daemon.environment.CTRLASSIST_TEST_PADS = "1";

    # What Moonshine's NixOS module does for the one user it is given,
    # done here for two, without its server.
    users.groups.moonshine = { };
    users.groups."moonshine-1000" = pkgs.lib.mkIf groups { };
    users.groups."moonshine-1001" = pkgs.lib.mkIf groups { };
    services.udev.packages = [ moonshine ];
    hardware.uinput.enable = true;
    # The first release whose hid-steam knows the 2026 Steam Controller, as
    # in the daemon check: a virtual one is bound by it.
    boot.kernelPackages = pkgs.linuxPackages_7_3;
    boot.kernelModules = [
      "hid-steam"
      "uhid"
      "cuse"
      "joydev"
    ];
    security.polkit.enable = true;

    users.users.alice = {
      isNormalUser = true;
      uid = 1000;
      password = "alice";
      linger = true;
      extraGroups = [
        "input"
        "uinput"
      ];
    };
    users.users.bob = {
      isNormalUser = true;
      uid = 1001;
      password = "bob";
      linger = true;
      extraGroups = [
        "input"
        "uinput"
      ];
    };

    # A graphical session for alice on the seat, as in the daemon check.
    services.cage = {
      enable = true;
      user = "alice";
      program = "${pkgs.coreutils}/bin/sleep infinity";
    };
    virtualisation.qemu.options = [ "-vga none -device virtio-gpu-pci" ];
    systemd.targets.getty.wants = pkgs.lib.mkForce [ ];

    virtualisation.memorySize = 2048;
    virtualisation.cores = 2;

    environment.systemPackages = [
      (pkgs.writeShellScriptBin "stream-probe" (builtins.readFile ./stream-probe.sh))
      (pkgs.writeCBin "stream-make-pad" (builtins.readFile ./make-pad.c))
      fixture
      sdl-probe
      moonshine
      pkgs.bubblewrap
      pkgs.acl
      pkgs.evtest
      pkgs.linuxConsoleTools
    ];
  };

  skipTypeCheck = true;

  testScript =
    builtins.readFile ./common.py
    + "GROUPS = ${if groups then "True" else "False"}\n"
    + builtins.readFile script;
}
