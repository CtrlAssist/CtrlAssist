# Holds PipeWire's two sockets open as systemd does, and runs the server on
# them each time it is told to: a line on stdin starts it, "k" kills it.
import os, socket, subprocess, sys
run, pw = sys.argv[1], sys.argv[2]
socks = []
for n in ("pipewire-0", "pipewire-0-manager"):
    s = socket.socket(socket.AF_UNIX); s.bind(f"{run}/{n}"); s.listen(16); socks.append(s)
p = None
def start():
    os.dup2(socks[0].fileno(), 30); os.dup2(socks[1].fileno(), 31)
    return subprocess.Popen(["sh", "-c", f'exec 3<&30 4<&31 30<&- 31<&-; LISTEN_FDS=2 LISTEN_PID=$$ exec {pw}/bin/pipewire'], pass_fds=(30, 31))
for line in sys.stdin:
    if line.strip() == "k": p.kill(); p.wait()
    else: p = start()
if p: p.kill()
