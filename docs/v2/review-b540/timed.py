#!/usr/bin/env python3
"""Compare the original beanstalkd and the port where time matters.

usage: timed.py UPSTREAM PORT FIRST_SEED COUNT [STEPS]

Each trial starts both servers fresh and sends the same commands to both at
the same scheduled instants, over three connections each. Delays, times to
run, pauses and reserve timeouts are one to three seconds. A reader thread
per connection stamps every reply. Per connection the replies must be the
same, and each must arrive within TOLERANCE of its twin.

The step is 0.3137 s, so that no command lands within about 19 ms of a
whole number of seconds after an earlier one (the deadlines).
"""
import random
import re
import socket
import subprocess
import sys
import threading
import time

STEP = 0.3137
TOLERANCE = 0.30
MASKED = re.compile(
    rb"^(file|pid|version|rusage-utime|rusage-stime|uptime|binlog-[a-z-]+|id|hostname|os|platform): .*$",
    re.M,
)


def free_port():
    s = socket.socket()
    s.bind(("127.0.0.1", 0))
    port = s.getsockname()[1]
    s.close()
    return port


class Conn:
    def __init__(self, port, t0):
        self.sock = socket.create_connection(("127.0.0.1", port), timeout=3)
        self.sock.setsockopt(socket.IPPROTO_TCP, socket.TCP_NODELAY, 1)
        self.sock.settimeout(None)
        self.t0 = t0
        self.replies = []
        self.sent = 0
        self.closed = False
        self.thread = threading.Thread(target=self.read, daemon=True)
        self.thread.start()

    def read(self):
        buf = b""
        while True:
            while True:
                end = buf.find(b"\r\n")
                if end < 0:
                    break
                words = buf[:end].split()
                extra = 0
                if words and words[0] in (b"OK", b"FOUND", b"RESERVED"):
                    try:
                        extra = int(words[-1]) + 2
                    except ValueError:
                        extra = 0
                if len(buf) < end + 2 + extra:
                    break
                reply, buf = buf[: end + 2 + extra], buf[end + 2 + extra :]
                self.replies.append((time.monotonic() - self.t0, reply))
            try:
                data = self.sock.recv(65536)
            except OSError:
                data = b""
            if not data:
                self.replies.append((time.monotonic() - self.t0, b"<closed>" + buf))
                return
            buf += data

    def send(self, data):
        self.sent += 1
        try:
            self.sock.sendall(data)
        except OSError:
            pass

    def close(self):
        self.closed = True
        try:
            self.sock.shutdown(socket.SHUT_RDWR)
        except OSError:
            pass
        self.sock.close()


class Server:
    def __init__(self, kind, exe):
        if kind == "upstream":
            self.port = free_port()
            self.proc = subprocess.Popen(
                [exe, "-l", "127.0.0.1", "-p", str(self.port)],
                stdout=subprocess.DEVNULL,
                stderr=subprocess.DEVNULL,
            )
        else:
            self.proc = subprocess.Popen(
                [exe, "-p", "0"], stdout=subprocess.PIPE, stderr=subprocess.DEVNULL
            )
            self.port = int(self.proc.stdout.readline().decode().strip().rsplit(":", 1)[1])
        deadline = time.time() + 5
        while True:
            try:
                socket.create_connection(("127.0.0.1", self.port), timeout=1).close()
                break
            except OSError:
                if time.time() > deadline:
                    raise
                time.sleep(0.01)

    def stop(self):
        self.proc.kill()
        self.proc.wait()


def command(rng, ids):
    pick = lambda: rng.choice(ids) if ids and rng.random() < 0.9 else rng.choice([1, 2, 9])
    kind = rng.choice(
        ["put"] * 7
        + ["reserve"] * 7
        + ["reserve-job"]
        + ["delete"] * 2
        + ["release"] * 3
        + ["bury"] * 2
        + ["touch"] * 2
        + ["kick"] * 2
        + ["kick-job", "peek-ready", "peek-delayed", "peek-buried"]
        + ["stats-job"] * 3
        + ["stats-tube"] * 2
        + ["pause"]
    )
    if kind == "put":
        return b"put %d %d %d 1\r\nx\r\n" % (
            rng.choice([0, 1, 5]),
            rng.choice([0, 0, 1, 2]),
            rng.choice([1, 2, 3, 60]),
        )
    if kind == "reserve":
        return b"reserve-with-timeout %d\r\n" % rng.choice([0, 1, 1, 2])
    if kind == "reserve-job":
        return b"reserve-job %d\r\n" % pick()
    if kind == "delete":
        return b"delete %d\r\n" % pick()
    if kind == "release":
        return b"release %d %d %d\r\n" % (pick(), rng.choice([0, 1]), rng.choice([0, 0, 1, 2]))
    if kind == "bury":
        return b"bury %d 0\r\n" % pick()
    if kind == "touch":
        return b"touch %d\r\n" % pick()
    if kind == "kick":
        return b"kick %d\r\n" % rng.choice([1, 2])
    if kind == "kick-job":
        return b"kick-job %d\r\n" % pick()
    if kind == "stats-job":
        return b"stats-job %d\r\n" % pick()
    if kind == "stats-tube":
        return b"stats-tube default\r\n"
    if kind == "pause":
        return b"pause-tube default %d\r\n" % rng.choice([1, 2])
    return kind.encode() + b"\r\n"


def mask(reply):
    return MASKED.sub(lambda m: m.group(1) + b": *", reply)


def trial(upstream, port, seed, steps):
    rng = random.Random(seed)
    servers = [Server("upstream", upstream), Server("port", port)]
    t0 = time.monotonic()
    live = {n: [Conn(s.port, t0) for s in servers] for n in range(3)}
    done = []
    sent = []
    ids = []
    next_id = 1
    try:
        for step in range(steps):
            target = t0 + 0.2 + step * STEP
            pause = target - time.monotonic()
            if pause > 0:
                time.sleep(pause)
            n = rng.randrange(3)
            pair = live[n]
            idle = all(len(c.replies) >= c.sent for c in pair)
            if rng.random() < 0.06:
                for c in pair:
                    c.close()
                done.append((n, pair))
                sent.append((step, n, b"<close>"))
                time.sleep(0.02)
                live[n] = [Conn(s.port, t0) for s in servers]
                continue
            if not idle:
                # A reserve is waiting on this connection. Draw the command
                # anyway so that the sequence does not depend on the timing.
                command(rng, ids)
                continue
            data = command(rng, ids)
            if data.startswith(b"put "):
                ids.append(next_id)
                next_id += 1
            for c in pair:
                c.send(data)
            sent.append((step, n, data))
        time.sleep(3.6)
        for n, pair in live.items():
            for c in pair:
                c.close()
            done.append((n, pair))
        time.sleep(0.05)
    finally:
        for s in servers:
            s.stop()
    problems = []
    for n, (a, b) in done:
        ra = [(t, mask(r)) for t, r in a.replies if not r.startswith(b"<closed>")]
        rb = [(t, mask(r)) for t, r in b.replies if not r.startswith(b"<closed>")]
        for i in range(max(len(ra), len(rb))):
            x = ra[i] if i < len(ra) else None
            y = rb[i] if i < len(rb) else None
            if x is None or y is None or x[1] != y[1]:
                problems.append(f"conn {n} reply {i}: upstream {x!r} port {y!r}")
                break
            if abs(x[0] - y[0]) > TOLERANCE:
                problems.append(
                    f"conn {n} reply {i}: {x[1][:40]!r} at {x[0]:.2f} s upstream, {y[0]:.2f} s port"
                )
                break
    return problems, sent


def main():
    upstream, port = sys.argv[1:3]
    first, count = int(sys.argv[3]), int(sys.argv[4])
    steps = int(sys.argv[5]) if len(sys.argv) > 5 else 30
    differ = 0
    for seed in range(first, first + count):
        problems, sent = trial(upstream, port, seed, steps)
        if problems:
            differ += 1
            print(f"== seed {seed}")
            for p in problems:
                print("   " + p[:700])
            for step, n, data in sent:
                print(f"     {0.2 + step * STEP:6.2f} s conn {n} > {data!r}")
            sys.stdout.flush()
    print(f"seeds {first}..{first + count - 1}, {steps} steps: {differ} differ")


main()
