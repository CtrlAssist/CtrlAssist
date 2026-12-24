# --- What the second round's checks share: the copy as the plan has it,
# with a catalog for the tray, and units for both services.
HOME = "/run/user/1000/ctrlassist-appimage"
COPY = HOME + "/bin/ctrlassist"
MENU = "/MenuBar com.canonical.dbusmenu GetLayout iias -- 0 -1 0"


def write_copy():
    """From a user unit, as the window would, so its memory is the user's."""
    return alice(
        "systemd-run --user --wait --collect --quiet sh -c "
        + shlex.quote(
            f"mkdir -p {HOME}/bin {HOME}/share/locale/de/LC_MESSAGES && cp {TREE}/usr/bin/ctrlassist {COPY}.new && chmod 755 {COPY}.new "
            f"&& mv {COPY}.new {COPY} && cp -f {CATALOG} {HOME}/share/locale/de/LC_MESSAGES/ctrlassist-tray.mo"
        )
    )


def both(program, mode=None):
    """The daemon's and the tray's units and bus files, running `program`."""
    units(mode, program)
    kill = f"KillMode={mode}\n" if mode else ""
    unit = (
        "[Unit]\nDescription=CtrlAssist system tray\nAfter=graphical-session.target ctrlassist-daemon.service\n"
        f"[Service]\nType=simple\nExecStart={program} service tray\nEnvironment=LANG=de_DE.UTF-8\n"
        f"SyslogIdentifier=ctrlassist-tray\nRestart=on-failure\nRestartSec=1\n{kill}"
    )
    bus = f"[D-BUS Service]\nName={ID}.Tray\nExec={program} service tray\nSystemdService=ctrlassist-tray.service\n"
    alice(f"printf %s {shlex.quote(unit)} > $XDG_RUNTIME_DIR/systemd/user/ctrlassist-tray.service")
    alice(f"printf %s {shlex.quote(bus)} > $XDG_RUNTIME_DIR/dbus-1/services/{ID}.Tray.service")
    alice(f"systemctl --user daemon-reload; {BUS} ReloadConfig")


def ask_tray():
    return alice(f"{BUS} StartServiceByName su {ID}.Tray 0")


def menu():
    """The tray's menu, from whichever of its connections serves it."""
    pid = show("ctrlassist-tray", "MainPID").split("=")[1]
    for _ in range(25):
        for name in alice(f"busctl --user list --no-legend | awk '$2 == {pid} {{print $1}}'")[1].split():
            status, out = alice(f"busctl --user --timeout=1 call {name} {MENU}")
            if status == 0:
                return re.findall(r'"label" s "([^"]*)"', out)
        time.sleep(0.2)
    return []


def state(unit):
    return show(unit, "ActiveState", "SubState", "Result", "NRestarts", "ExecMainStatus")


def settled(unit):
    """Once the unit is up again, or has given up."""
    for _ in range(40):
        now = state(unit)
        if "SubState=running" in now or "ActiveState=failed" in now:
            return now
        time.sleep(0.2)
    return now


def pads_and_profile():
    machine.succeed("systemd-run --unit pad-one ctrlassist-fixture fake-pad --name 'Fixture One' --pulse 20")
    machine.succeed("systemd-run --unit pad-two ctrlassist-fixture fake-hid --pulse 20")
    machine.wait_until_succeeds("ctrlassist-fixture pads | grep -c '^pad ' | grep -x 2")
    machine.succeed("udevadm settle")
    machine.succeed("printf '%s\\n' 'mode = \"priority\"' 'primary = \"02:00:00:00:00:01\"' 'assist = \"model:1209:5eed\"' > /tmp/couch.toml")
    ask()
    machine.wait_until_succeeds(f"su -l alice -c '{ENV} {APP} pads' | grep -c Fixture")
    say("profile put", alice(f"{APP} profile put /tmp/couch.toml"))


def stop_both(what):
    """A profile running, then both stopped, three times over."""
    for _ in range(3):
        ask()
        ask_tray()
        begun = (alice(f"{APP} start couch")[0], running(), len(menu()))
        alice("systemctl --user stop ctrlassist-tray ctrlassist-daemon")
        time.sleep(0.5)
        say(f"{what}: started, running, menu rows; daemon, tray, mounts", (begun, state("ctrlassist-daemon"), state("ctrlassist-tray"), mounts()))
        alice("systemctl --user reset-failed")
