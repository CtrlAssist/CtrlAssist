# The AppImage as it is released, on two clean machines with no CtrlAssist
# installed, one for each session bus: device access put on the system by
# the command a failed start names, the daemon and the tray started by the
# bus from the copy in the runtime directory, a profile run, the daemon
# killed and stopped, and the access taken away again.
#
# The file is the one `just package-appimage` made, and not one built
# here, so that what is tried is what is released.
{
  pkgs,
  fixture,
  appimage,
}:
let
  machine = implementation: {
    services.dbus.implementation = implementation;
    # What a distribution has at the usual paths: the ELF interpreter, and
    # the libraries the packages declare.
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
    # The setuid fusermount3 any desktop distribution has.
    programs.fuse.enable = true;
    hardware.graphics.enable = true;

    users.users.alice = {
      isNormalUser = true;
      uid = 1000;
      password = "alice";
      extraGroups = [ "wheel" ];
    };
    security.sudo.wheelNeedsPassword = false;
    # A graphical session for alice on the seat, as in the hider check.
    services.cage = {
      enable = true;
      user = "alice";
      program = "${pkgs.coreutils}/bin/sleep infinity";
    };
    virtualisation.qemu.options = [ "-vga none -device virtio-gpu-pci" ];
    virtualisation.memorySize = 2048;
    virtualisation.cores = 2;

    environment.systemPackages = [
      fixture
      # An icon theme, as any desktop has: with none the tray looks for
      # its icons for seconds before it is up.
      pkgs.kdePackages.breeze-icons
    ];
  };
in
pkgs.testers.runNixOSTest {
  name = "ctrlassist-appimage";

  nodes.broker = machine "broker";
  nodes.reference = machine "dbus";

  testScript = ''
    import json
    import re
    import shlex

    # A name to be quoted wherever it is written.
    APP = "/home/alice/Apps/Ctrl Assist's.AppImage"
    ID = "io.github.ctrlassist.CtrlAssist"
    ENV = "export XDG_RUNTIME_DIR=/run/user/1000 DBUS_SESSION_BUS_ADDRESS=unix:path=/run/user/1000/bus; "
    COPY = "/run/user/1000/ctrlassist-appimage/bin/ctrlassist"
    LOCAL = "/etc/udev/rules.d/70-ctrlassist-local.rules"
    MODULES = "/etc/modules-load.d/ctrlassist-local.conf"


    def check(machine):
        def as_alice(command):
            return "su -l alice -c " + shlex.quote(ENV + command) + " 2>&1"

        def alice(command, fails=False):
            return machine.fail(as_alice(command)) if fails else machine.succeed(as_alice(command))

        def cli(*arguments, fails=False):
            return alice(shlex.join([APP, *arguments]), fails)

        def main_pid(unit):
            return alice(f"systemctl --user show -P MainPID {unit}").strip()

        def running_from_the_copy(unit):
            machine.wait_until_succeeds(as_alice(f"systemctl --user is-active {unit}"))
            program = machine.succeed(f"readlink /proc/{main_pid(unit)}/exe").strip()
            assert program == COPY, program

        def phase_is(wanted):
            machine.wait_until_succeeds(as_alice(shlex.quote(APP) + " setups --json") + f" | grep -q '\"phase\":\"{wanted}\"'")

        def presses(name):
            """What alice reads of a pad in half a second: nothing of one the daemon has grabbed."""
            line = next(line for line in machine.succeed("ctrlassist-fixture pads").splitlines() if name in line)
            node = re.search(r"event=(\S+):", line)
            assert node, line
            heard = alice(f"ctrlassist-fixture listen {node.group(1)} --millis 500")
            reads = re.search(r"reads=(\d+)", heard)
            assert reads, heard
            return int(reads.group(1))

        def tagged():
            """Whether udev, as its rules are now, gives uinput to the seat."""
            return ":uaccess:" in machine.succeed("udevadm info -q property --property=CURRENT_TAGS --value /dev/uinput")

        machine.wait_for_file("/run/user/1000/wayland-0.lock")
        machine.wait_for_file("/run/user/1000/bus")
        app = shlex.quote(APP)
        machine.succeed(
            "mkdir -p /home/alice/Apps",
            f"install -m755 ${appimage} {app}",
            "chown -R alice:users /home/alice/Apps",
            # NixOS has the directory for rules as a link into its store. Any
            # other system has one that root can write in.
            "rules=$(readlink -f /etc/udev/rules.d) && rm /etc/udev/rules.d && cp -r $rules /etc/udev/rules.d && chmod -R u+w /etc/udev/rules.d",
        )
        # The check's pads are the test crate's fake ones, which a daemon
        # takes for pads only when asked to.
        alice("systemctl --user set-environment CTRLASSIST_TEST_PADS=1")
        machine.succeed(
            "systemd-run --unit pad-one ctrlassist-fixture fake-pad --name 'Fixture One' --pulse 20",
            "systemd-run --unit pad-two ctrlassist-fixture fake-hid --name 'Fixture Two' --pulse 20",
        )
        machine.wait_until_succeeds("ctrlassist-fixture pads | grep -c '^pad ' | grep -x 2")
        machine.succeed("udevadm settle")

        with subtest("a verb that acts has the bus start the daemon, from the copy"):
            assert '"alive":false' in cli("status", "--json", fails=True)
            machine.fail(f"test -e {COPY}")
            profile = 'mode = "priority"\nprimary = "02:00:00:00:00:01"\nassist = "model:1209:5eed"\n'
            machine.succeed(f"printf %s {shlex.quote(profile)} > /tmp/couch.toml")
            cli("profile", "put", "/tmp/couch.toml")
            running_from_the_copy("ctrlassist-daemon")
            machine.wait_until_succeeds(as_alice(f"{app} pads") + " | grep -c 'Fixture' | grep -x 2")

        with subtest("with no access a start says which command gives it, and that command does"):
            alice("test -w /dev/uinput", fails=True)
            refused = cli("start", "couch", fails=True)
            advised = re.search(r"run `(sudo .* system install)` in a terminal", refused)
            assert advised, refused
            wrote = alice(advised.group(1))
            assert "can now make virtual pads" in wrote, wrote
            machine.succeed(f"test -s {LOCAL} -a -s {MODULES}")
            alice("test -w /dev/uinput -a -w /dev/uhid")
            machine.succeed("test -d /sys/module/hid_playstation -a -d /sys/module/hid_steam")
            assert tagged()
            assert "in place already" in alice(advised.group(1))

        with subtest("the profile then starts, its pads the daemon's alone"):
            assert presses("Fixture One") > 0
            cli("start", "couch")
            phase_is("running")
            assert presses("Fixture One") == 0
            sink = json.loads(cli("setups", "--json"))[0]["sinks"][0]["node"]
            alice(f"ctrlassist-fixture read {sink} --frames 6")

        with subtest("a killed daemon is started again and runs the profile"):
            killed = main_pid("ctrlassist-daemon")
            machine.succeed(f"kill -KILL {killed}")
            machine.wait_until_succeeds(as_alice(f"systemctl --user show -P MainPID ctrlassist-daemon | grep -vx -e 0 -e {killed}"))
            running_from_the_copy("ctrlassist-daemon")
            machine.wait_until_succeeds(as_alice(f"{app} start couch"))
            phase_is("running")

        with subtest("the window brings up the tray, and closed leaves both up"):
            alice(f"systemd-run --user --unit window -E WAYLAND_DISPLAY=wayland-0 {app}")
            running_from_the_copy("ctrlassist-tray")
            entry = machine.wait_until_succeeds(f"cat /home/alice/.config/autostart/{ID}.desktop")
            assert "service tray --by-bus" in entry, entry
            alice("systemctl --user stop window")
            machine.wait_until_fails("grep -q '/tmp/.mount_' /proc/mounts")
            phase_is("running")
            running_from_the_copy("ctrlassist-tray")

        with subtest("stopped, the daemon gives the pads back"):
            alice("systemctl --user stop ctrlassist-tray ctrlassist-daemon")
            result = alice("systemctl --user show -P Result ctrlassist-daemon").strip()
            assert result == "success", result
            assert presses("Fixture One") > 0
            assert machine.succeed("ctrlassist-fixture pads | grep -c '^pad '").strip() == "2"

        with subtest("a package's newer rule is applied beside an older one of the command's"):
            newer = 'KERNEL=="uinput", SUBSYSTEM=="misc", TAG+="uaccess", ENV{CTRLASSIST_NEWER}="1"\n'
            machine.succeed(
                "mkdir -p /run/udev/rules.d",
                f"printf %s {shlex.quote(newer)} > /run/udev/rules.d/70-ctrlassist.rules",
                "udevadm control --reload",
                "udevadm trigger --settle /dev/uinput",
            )
            assert machine.succeed("udevadm info -q property --property=CTRLASSIST_NEWER --value /dev/uinput").strip() == "1"
            assert tagged()
            alice("test -w /dev/uinput")
            machine.succeed("rm /run/udev/rules.d/70-ctrlassist.rules")

        with subtest("the command takes the access away, and leaves nothing"):
            cli("system", "remove", fails=True)
            machine.succeed(f"test -s {LOCAL}")
            alice(f"sudo {app} system remove")
            machine.fail(f"test -e {LOCAL} -o -e {MODULES}")
            assert not tagged()
            assert "nothing to remove" in alice(f"sudo {app} system remove")


    start_all()
    for machine in machines:
        check(machine)
  '';
}
