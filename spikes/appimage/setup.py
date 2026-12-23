import re
import shlex
import time

APP = "/home/alice/Apps/ctrlassist.AppImage"
ID = "io.github.ctrlassist.CtrlAssist"
ENV = (
    "XDG_RUNTIME_DIR=/run/user/1000 DBUS_SESSION_BUS_ADDRESS=unix:path=/run/user/1000/bus "
    "WAYLAND_DISPLAY=wayland-0"
)
BUS = "busctl --user call org.freedesktop.DBus /org/freedesktop/DBus org.freedesktop.DBus"


def alice(command):
    """Runs as alice, and gives the status and what was printed."""
    status, out = machine.execute("su -l alice -c " + shlex.quote("export " + ENV + "; " + command) + " 2>&1")
    return status, out.strip()


def say(what, result):
    print(f"SPIKE {what}: {result}")


def mounts():
    return machine.execute("grep -c 'mount_ctrlas' /proc/mounts")[1].strip()


def dirs():
    return machine.execute("ls -d /tmp/.mount_ctrlas* 2>/dev/null | wc -l")[1].strip()


def show(unit, *properties):
    return alice(f"systemctl --user show {unit} " + " ".join("-p " + p for p in properties))[1].replace("\n", " ")


def journal(unit="ctrlassist-daemon", lines=400):
    machine.execute("journalctl --sync")
    return machine.execute(f"journalctl _SYSTEMD_USER_UNIT={unit}.service + USER_UNIT={unit}.service -o cat -n {lines}")[1]


def units(mode, program=None):
    """The packages' daemon unit, in the runtime directory, naming the AppImage, or `program`."""
    program = program or APP
    kill = f"KillMode={mode}\n" if mode else ""
    unit = (
        "[Unit]\nDescription=CtrlAssist daemon\n[Service]\nType=simple\n"
        f"ExecStart={program} service daemon\nEnvironment=CTRLASSIST_TEST_PADS=1\n"
        f"SyslogIdentifier=ctrlassist-daemon\nRestart=on-failure\nRestartSec=1\n{kill}"
    )
    bus = f"[D-BUS Service]\nName={ID}.Daemon\nExec={APP} service daemon\nSystemdService=ctrlassist-daemon.service\n"
    alice("mkdir -p $XDG_RUNTIME_DIR/systemd/user $XDG_RUNTIME_DIR/dbus-1/services")
    alice(f"printf %s {shlex.quote(unit)} > $XDG_RUNTIME_DIR/systemd/user/ctrlassist-daemon.service")
    alice(f"printf %s {shlex.quote(bus)} > $XDG_RUNTIME_DIR/dbus-1/services/{ID}.Daemon.service")


def ask():
    return alice(f"{BUS} StartServiceByName su {ID}.Daemon 0")


def running(client=None):
    for _ in range(50):
        if '"phase":"running"' in alice(f"{client or APP} setups --json")[1]:
            return True
        time.sleep(0.2)
    return False


machine.wait_for_file("/run/user/1000/wayland-0.lock")
machine.wait_for_file("/run/user/1000/bus")
machine.succeed(f"mkdir -p /home/alice/Apps && cp {APPIMAGE_SRC} {APP} && chmod 755 {APP} && chown -R alice:users /home/alice/Apps")

COPY = "/run/user/1000/ctrlassist-appimage/ctrlassist"
alice(f"mkdir -p {COPY.rsplit('/', 1)[0]} && cd /tmp && {APP} --appimage-extract usr/bin/ctrlassist >/dev/null && cp squashfs-root/usr/bin/ctrlassist {COPY}")
