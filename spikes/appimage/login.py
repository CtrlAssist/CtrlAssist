# --- The built AppImage opened once, then a logout and a login
NAMED = "/home/alice/Apps/Ctrl Assist 100% (1).AppImage"
Q = shlex.quote(NAMED)
OFF = "version = 1\nstart_at_login = false"
ENTRY = f"/home/alice/.config/autostart/{ID}.desktop"
GONE = "app-io.github.ctrlassist.CtrlAssist@autostart.service"
alice(f"mv {APP} {Q}")


def window(what):
    alice(f"systemd-run --user --expand-environment=no --unit window -E WAYLAND_DISPLAY=wayland-0 {Q}")
    for _ in range(50):
        if alice("systemctl --user is-active ctrlassist-tray")[0] == 0:
            break
        time.sleep(0.2)
    time.sleep(1)
    say(what, (state("window"), state("ctrlassist-daemon"), state("ctrlassist-tray"), machine.execute(f"cat {ENTRY}")[1]))
    alice("systemctl --user stop window; systemctl --user reset-failed window")


def login():
    machine.execute("systemctl kill -s KILL cage-tty1; systemctl stop cage-tty1; loginctl terminate-user alice")
    for _ in range(60):
        if machine.execute("test -e /run/user/1000")[0]:
            break
        time.sleep(0.25)
    gone = machine.execute("test -e /run/user/1000")[0] != 0
    machine.succeed("systemctl start cage-tty1")
    machine.wait_for_file("/run/user/1000/wayland-0.lock")
    machine.wait_for_file("/run/user/1000/bus")
    return gone


window("opened")
say("the runtime directory went", login())
say("nothing runs after the login", (state("ctrlassist-daemon"), machine.execute("ls /run/user/1000/ctrlassist-appimage 2>&1")[1]))
say("the generator's unit", alice(f"systemctl --user cat '{GONE}'")[1])
began = time.monotonic()
say("started as a desktop would", alice(f"systemctl --user start '{GONE}'"))
for _ in range(50):
    if alice("systemctl --user is-active ctrlassist-tray")[0] == 0 and alice("systemctl --user is-active ctrlassist-daemon")[0] == 0:
        break
    time.sleep(0.2)
say("up", (round(time.monotonic() - began, 2), state("ctrlassist-daemon"), state("ctrlassist-tray"), len(menu())))
say("what each runs", machine.execute("for p in $(pgrep -f 'ctrlassist service'); do readlink /proc/$p/exe; done")[1].split("\n"))
time.sleep(1)
say("the entry's own process ended", state(GONE))
ask()
alice("systemctl --user stop ctrlassist-tray ctrlassist-daemon")
say("GLib starts it", (alice(f"gio launch {ENTRY}"), settled("ctrlassist-tray")))
# A daemon stopped before it has its name leaves the bus waiting on that
# start, and whoever asks next waits with it: so not before it has.
ask()
alice("systemctl --user stop ctrlassist-tray ctrlassist-daemon")
alice(f"mv {Q} /home/alice/away")
alice("systemctl --user daemon-reload")
say("the AppImage gone: the generator's unit", (alice(f"systemctl --user start '{GONE}'"), state(GONE), state("ctrlassist-tray")))
alice(f"mv /home/alice/away {Q}")
alice("mkdir -p ~/.config/ctrlassist; cat ~/.config/ctrlassist/gui.toml")
machine.succeed(f"printf '%s\\n' {shlex.quote(OFF)} > /home/alice/.config/ctrlassist/gui.toml; chown -R alice:users /home/alice/.config/ctrlassist")
window("opened with the switch off")

# --- A window opened where an earlier daemon left its socket
for how, end in (("stopped cleanly", "stop"), ("killed", "kill")):
    ask()
    machine.wait_until_succeeds("test -S /run/user/1000/ctrlassist/zenoh.sock", timeout=10)
    time.sleep(0.5)
    if end == "kill":
        alice("systemctl --user kill -s KILL ctrlassist-daemon")
    alice("systemctl --user stop ctrlassist-tray ctrlassist-daemon; systemctl --user reset-failed")
    say(f"daemon {how}, its directory", machine.execute("ls -l /run/user/1000/ctrlassist")[1])
    window(f"daemon {how}, then opened")
    say("window's log", journal("window", 8))
    alice("systemctl --user stop ctrlassist-tray ctrlassist-daemon")
