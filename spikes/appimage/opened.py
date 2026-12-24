# --- The built AppImage opened, with nothing written for it by hand
if NOEXEC:
    machine.succeed("mount -o remount,noexec /run/user/1000")
alice("systemctl --user set-environment CTRLASSIST_TEST_PADS=1")
RUN = "/run/user/1000"
FILES = f"cd {RUN}; find systemd dbus-1 ctrlassist-appimage -not -type d | sort"


def up():
    return (state("ctrlassist-daemon"), state("ctrlassist-tray"))


say("status alone writes nothing", (alice(f"{APP} status"), machine.execute(FILES + " | grep -c CtrlAssist")[1].strip()))
machine.succeed("systemd-run --unit pad-one ctrlassist-fixture fake-pad --name 'Fixture One' --pulse 20")
machine.succeed("systemd-run --unit pad-two ctrlassist-fixture fake-hid --pulse 20")
machine.wait_until_succeeds("ctrlassist-fixture pads | grep -c '^pad ' | grep -x 2")
machine.succeed("udevadm settle; printf '%s\\n' 'mode = \"priority\"' 'primary = \"02:00:00:00:00:01\"' 'assist = \"model:1209:5eed\"' > /tmp/couch.toml")
began = time.monotonic()
say("a verb that acts", (alice(f"{APP} profile put /tmp/couch.toml"), round(time.monotonic() - began, 2), up()))
say("files", machine.execute(FILES)[1].split())
say("units", machine.execute(f"grep -h 'ExecStart=\\|KillMode' {RUN}/systemd/user/ctrlassist-*; grep -h Exec= {RUN}/dbus-1/services/*")[1].split("\n"))
began = time.monotonic()
alice(f"{APP} reload")
say("the next one, seconds", round(time.monotonic() - began, 2))
alice("systemctl --user stop ctrlassist-daemon")

alice(f"systemd-run --user --unit window -E WAYLAND_DISPLAY=wayland-0 {APP}")
machine.wait_until_succeeds("su -l alice -c 'XDG_RUNTIME_DIR=/run/user/1000 systemctl --user is-active ctrlassist-tray'", timeout=20)
say("the window opened", (up(), state("window"), len(menu())))
say("a profile", (alice(f"{APP} start couch"), running()))
alice("systemctl --user stop window")
time.sleep(1)
say("the window closed", up())
alice(f"systemctl --user import-environment WAYLAND_DISPLAY; {BUS} UpdateActivationEnvironment 'a{{ss}}' 2 WAYLAND_DISPLAY wayland-0 PATH /run/wrappers/bin:/run/current-system/sw/bin")
say("the bus opens the window", (alice(f"{BUS} StartServiceByName su {ID} 0"), alice(f"busctl --user status {ID} | grep -E '^(PID|Comm|Exe)='")))
pid = show("ctrlassist-daemon", "MainPID").split("=")[1]
machine.execute(f"kill -9 {pid}")
time.sleep(6)
say("the daemon killed", settled("ctrlassist-daemon"))
alice(f"{APP} start couch")
running()
alice("systemctl --user stop ctrlassist-tray ctrlassist-daemon")
say("both stopped", (up(), journal(lines=3)))
say("what it logged", machine.execute("journalctl --user-unit window -u window -o cat --no-pager | grep -i 'appimage\\|bus' ; journalctl -o cat --no-pager | grep -i 'invalid\\|unknown key\\|ignoring' | grep -i ctrlassist")[1])
