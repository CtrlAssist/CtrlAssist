# --- The tray and the daemon from the copy, the AppImage moved and deleted
say("copy written", (write_copy(), machine.execute(f"ls -lR {HOME}")[1]))
both(COPY)
pads_and_profile()
say("the bus starts the tray", (ask_tray(), state("ctrlassist-tray")))
say("the tray's menu, German asked for", menu())
assert "Einstellungen" in menu(), "the catalog beside the copy was not read"
say("the tray's log", journal("ctrlassist-tray", 8))
stop_both("from the copy")
both(APP)
stop_both("from the mount, default KillMode")
machine.execute("grep mount_ctrlas /proc/mounts | cut -d' ' -f2 | while read m; do ls $m >/dev/null 2>&1 || umount -l $m; done")
both(COPY)

for what, command in (("moved", f"mv {APP} {APP}.old"), ("deleted", f"rm {APP}.old")):
    ask()
    ask_tray()
    alice(command)
    client = COPY
    for unit in ("ctrlassist-daemon", "ctrlassist-tray"):
        pid = show(unit, "MainPID").split("=")[1]
        machine.execute(f"kill -9 {pid}")
        time.sleep(1.2)
        say(f"AppImage {what}, {unit} killed", settled(unit))
        alice(f"systemctl --user restart {unit}")
        say(f"AppImage {what}, {unit} restarted", settled(unit))
    alice("systemctl --user stop ctrlassist-tray ctrlassist-daemon")
    say(f"AppImage {what}, both asked for again", (ask(), ask_tray(), settled("ctrlassist-daemon"), settled("ctrlassist-tray")))
    say(f"AppImage {what}, a profile", (alice(f"{client} start couch"), running(client), menu()))

# --- The copy replaced under both, as by a newer AppImage
before = machine.execute(f"stat -c %i {COPY}")[1].strip()
say("copy replaced", (write_copy(), before, machine.execute(f"stat -c %i {COPY}")[1].strip()))
machine.execute("echo 1G > /sys/fs/cgroup/user.slice/memory.reclaim")
say("still answering", (alice(f"{COPY} setups --json"), len(menu())))
say("what each runs", machine.execute("for p in $(pgrep -f 'ctrlassist service'); do readlink /proc/$p/exe; done")[1].split("\n"))
alice("systemctl --user restart ctrlassist-daemon ctrlassist-tray")
time.sleep(1)
say("restarted on the new one", (settled("ctrlassist-daemon"), settled("ctrlassist-tray"), machine.execute("for p in $(pgrep -f 'ctrlassist service'); do readlink /proc/$p/exe; done")[1].split("\n")))

machine.execute("systemctl stop cage-tty1; loginctl terminate-user alice")
for _ in range(40):
    if machine.execute("test -e /run/user/1000")[0]:
        break
    time.sleep(0.5)
say("after logout: runtime directory, mounts, directories", (machine.execute("ls -d /run/user/1000 2>&1")[1], mounts(), dirs()))
