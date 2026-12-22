# leaver.py NAME EXE : a client that sends a job and leaves while the server is stopped, so before its accept.
import socket, os, sys, subprocess, signal, time, struct, tempfile
name, exe = sys.argv[1:]
def stopped(pid):
    for _ in range(400):
        if subprocess.run(["ps", "-o", "stat=", "-p", str(pid)], capture_output=True, text=True).stdout.startswith("T"): return
        time.sleep(0.005)
    raise SystemExit("not stopped")
def attach(family, where):
    for _ in range(400):
        s = socket.socket(family); s.settimeout(5)
        try: s.connect(where); return s
        except OSError: s.close(); time.sleep(0.01)
    raise SystemExit("no connection")
def ask(s, text):
    s.sendall(text); time.sleep(0.2); return s.recv(65536)
with tempfile.TemporaryDirectory(dir="/tmp") as d:
    for kind in ("unix", "tcp"):
        for end in ("closed", "reset"):
            family = socket.AF_UNIX if kind == "unix" else socket.AF_INET
            if kind == "unix": where = os.path.join(d, "s"); args = ["-l", "unix:" + where]
            else:
                free = socket.socket(); free.bind(("127.0.0.1", 0)); where = free.getsockname(); free.close(); args = ["-l", "127.0.0.1", "-p", str(where[1])]
            s = subprocess.Popen([exe] + args, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
            first = attach(family, where); ask(first, b"list-tube-used\r\n")
            s.send_signal(signal.SIGSTOP); stopped(s.pid)
            c = attach(family, where); c.sendall(b"put 0 0 60 1\r\nx\r\n")
            if end == "reset": c.setsockopt(socket.SOL_SOCKET, socket.SO_LINGER, struct.pack("ii", 1, 0))
            c.close(); time.sleep(0.05); s.send_signal(signal.SIGCONT)
            r = ask(first, b"reserve-with-timeout 1\r\n")
            time.sleep(1.2) if not r else None
            total = [l for l in ask(first, b"stats\r\n").decode().splitlines() if l.startswith("total-connections")]
            print(name, kind, end, r, total, flush=True); first.close(); s.kill(); s.wait()
