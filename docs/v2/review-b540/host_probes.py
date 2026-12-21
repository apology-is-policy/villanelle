#!/usr/bin/env python3
"""Four probes of the queue's C host, each run against the original server and the port.

usage: host_probes.py UPSTREAM PORT

UPSTREAM is a `beanstalkd` built from the pinned revision, PORT the executable
that `v2/applications/beanstalkd/host/build.sh` writes. Each probe starts a
fresh server of each kind on a loopback port and prints what it saw.

  resets  forty peers connect and reset (SO_LINGER 1, 0) before the accept
  idle    idle connections up to a descriptor limit of 64
  crowd   140 workers that each hold a reserved job, descriptor limit 256
  flood   one client pipelines without pause while a second asks once
"""
import resource
import socket
import struct
import subprocess
import sys
import threading
import time


def start(kind, exe, nofile=None):
    limit = (lambda: resource.setrlimit(resource.RLIMIT_NOFILE, (nofile, nofile))) if nofile else None
    if kind == "upstream":
        s = socket.socket()
        s.bind(("127.0.0.1", 0))
        port = s.getsockname()[1]
        s.close()
        p = subprocess.Popen([exe, "-l", "127.0.0.1", "-p", str(port)], stdout=subprocess.DEVNULL,
                             stderr=subprocess.PIPE, preexec_fn=limit)
    else:
        p = subprocess.Popen([exe, "-p", "0"], stdout=subprocess.PIPE, stderr=subprocess.PIPE,
                             preexec_fn=limit)
        port = int(p.stdout.readline().decode().strip().rsplit(":", 1)[1])
    time.sleep(0.3)
    return p, port


def ask(c, data, wait=3.0):
    c.settimeout(wait)
    try:
        c.sendall(data)
        got = c.recv(65536)
        return got.split(b"\r\n")[0][:30] if got else b"<closed>"
    except (socket.timeout, OSError) as e:
        return ("<%s>" % type(e).__name__).encode()


def stop(p):
    code = p.poll()
    if code is None:
        p.kill()
    err = p.stderr.read().decode(errors="replace").strip().split(": ")[-2:]
    p.wait()
    return f"exit {code}, stderr ends {': '.join(err)!r}"


def resets(kind, exe):
    p, port = start(kind, exe)
    c = socket.create_connection(("127.0.0.1", port))
    first = ask(c, b"put 0 0 60 1\r\nx\r\n")
    for _ in range(40):
        try:
            r = socket.create_connection(("127.0.0.1", port), timeout=1)
            r.setsockopt(socket.SOL_SOCKET, socket.SO_LINGER, struct.pack("ii", 1, 0))
            r.close()
        except OSError:
            break
    time.sleep(0.3)
    after = ask(c, b"stats-job 1\r\n")
    return f"put {first!r}; after the resets stats-job {after!r}; {stop(p)}"


def idle(kind, exe):
    p, port = start(kind, exe, nofile=64)
    c = socket.create_connection(("127.0.0.1", port))
    first = ask(c, b"put 0 0 60 1\r\nx\r\n")
    held = []
    for _ in range(90):
        try:
            held.append(socket.create_connection(("127.0.0.1", port), timeout=1))
        except OSError:
            break
    time.sleep(1.0)
    after = ask(c, b"stats-job 1\r\n")
    for h in held:
        h.close()
    return f"put {first!r}; {len(held)} idle connections opened; stats-job {after!r}; {stop(p)}"


def crowd(kind, exe):
    p, port = start(kind, exe, nofile=256)
    producer = socket.create_connection(("127.0.0.1", port))
    for _ in range(140):
        ask(producer, b"put 0 0 3600 1\r\nx\r\n")
    held, holding = [], 0
    for _ in range(140):
        try:
            w = socket.create_connection(("127.0.0.1", port), timeout=2)
        except OSError:
            break
        held.append(w)
        if not ask(w, b"reserve-with-timeout 0\r\n", 2).startswith(b"RESERVED"):
            break
        holding += 1
    after = ask(producer, b"stats-tube default\r\n")
    return f"{holding} workers hold a job; the producer's stats-tube {after!r}; {stop(p)}"


def flood(kind, exe):
    p, port = start(kind, exe)
    a = socket.create_connection(("127.0.0.1", port))
    b = socket.create_connection(("127.0.0.1", port))
    done = threading.Event()
    got = [0]

    def write():
        chunk = b"list-tube-used\r\n" * 4096
        while not done.is_set():
            try:
                a.sendall(chunk)
            except OSError:
                return

    def read():
        while not done.is_set():
            try:
                data = a.recv(1 << 20)
            except OSError:
                return
            if not data:
                return
            got[0] += data.count(b"\n")

    for f in (write, read):
        threading.Thread(target=f, daemon=True).start()
    time.sleep(1.0)
    before = got[0]
    t0 = time.time()
    reply = ask(b, b"list-tube-used\r\n", 4)
    took = time.time() - t0
    done.set()
    a.close()
    return f"the second client gets {reply!r} after {took:.2f} s; the first got {got[0] - before} replies meanwhile; {stop(p)}"


for name, probe in (("resets", resets), ("idle", idle), ("crowd", crowd), ("flood", flood)):
    print(name)
    for kind, exe in (("upstream", sys.argv[1]), ("port", sys.argv[2])):
        print(f"   {kind:8s} {probe(kind, exe)}")
