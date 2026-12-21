#!/usr/bin/env python3
"""Compare the original beanstalkd and the port on random command sequences.

usage: diff.py UPSTREAM PORT MODE FIRST_SEED COUNT [STEPS]

MODE is `good` (well-formed commands, one framed reply each) or `bad`
(malformed input mixed in, replies collected until the line is quiet).
Each trial starts both servers fresh, sends the same commands to both over
up to three connections and compares the replies after masking the fields
that depend on the clock or the process.
"""
import random
import re
import socket
import subprocess
import sys
import time

MASKED = re.compile(
    rb"^(age|time-left|file|pause-time-left|pid|version|rusage-utime|rusage-stime|uptime|"
    rb"binlog-[a-z-]+|id|hostname|os|platform): .*$",
    re.M,
)


def free_port():
    s = socket.socket()
    s.bind(("127.0.0.1", 0))
    port = s.getsockname()[1]
    s.close()
    return port


class Server:
    def __init__(self, kind, exe):
        self.kind = kind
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
            line = self.proc.stdout.readline().decode().strip()
            self.port = int(line.rsplit(":", 1)[1])
        deadline = time.time() + 5
        while True:
            try:
                socket.create_connection(("127.0.0.1", self.port), timeout=1).close()
                break
            except OSError:
                if time.time() > deadline:
                    raise
                time.sleep(0.01)
        self.conns = {}

    def conn(self, n):
        if n not in self.conns:
            s = socket.create_connection(("127.0.0.1", self.port), timeout=3)
            s.setsockopt(socket.IPPROTO_TCP, socket.TCP_NODELAY, 1)
            self.conns[n] = [s, b""]
        return self.conns[n]

    def close(self, n):
        if n in self.conns:
            self.conns.pop(n)[0].close()

    def stop(self):
        for n in list(self.conns):
            self.close(n)
        self.proc.kill()
        self.proc.wait()

    def _fill(self, c, timeout):
        s = c[0]
        s.settimeout(timeout)
        try:
            data = s.recv(65536)
        except socket.timeout:
            return None
        except OSError:
            return b""
        if data:
            c[1] += data
        return data

    def framed(self, n, data):
        """Send and read exactly one reply."""
        c = self.conn(n)
        try:
            c[0].sendall(data)
        except OSError:
            return b"<send failed>"

        def need(count):
            while len(c[1]) < count:
                got = self._fill(c, 3)
                if got is None:
                    return b"<timeout>"
                if got == b"":
                    return b"<closed>"
            return None

        while b"\r\n" not in c[1]:
            got = self._fill(c, 3)
            if got is None:
                return b"<timeout>" + c[1]
            if got == b"":
                return b"<closed>" + c[1]
        end = c[1].index(b"\r\n") + 2
        line = c[1][:end]
        words = line.split()
        extra = 0
        if words and words[0] in (b"OK", b"FOUND", b"RESERVED"):
            extra = int(words[-1]) + 2
        problem = need(end + extra)
        if problem:
            return problem + c[1]
        reply, c[1] = c[1][: end + extra], c[1][end + extra :]
        return reply

    def quiet(self, n, data):
        """Send and collect whatever arrives until the line is quiet."""
        c = self.conn(n)
        try:
            c[0].sendall(data)
        except OSError:
            return b"<send failed>"
        wait = 1.0
        while True:
            got = self._fill(c, wait)
            if got is None:
                break
            if got == b"":
                c[1] += b"<closed>"
                break
            wait = 0.06
        reply, c[1] = c[1], b""
        return reply


def mask(reply):
    if reply.startswith(b"OK "):
        head, _, rest = reply.partition(b"\r\n")
        return b"OK N\r\n" + MASKED.sub(lambda m: m.group(1) + b": *", rest)
    return MASKED.sub(lambda m: m.group(1) + b": *", reply) if b"\nOK " in reply else reply


def body(rng):
    n = rng.choice([0, 1, 2, 5, 17, 40])
    return bytes(rng.choice(b"ab\r\n\x00 z") for _ in range(n))


def good(rng, ids):
    pick = lambda: rng.choice(ids) if ids and rng.random() < 0.85 else rng.choice([0, 1, 7, 99])
    pri = lambda: rng.choice([0, 1, 5, 1024, 4294967295])
    delay = lambda: rng.choice([0, 0, 0, 3600])
    kind = rng.choice(
        ["put"] * 6
        + ["reserve"] * 5
        + ["reserve-job"] * 2
        + ["delete"] * 3
        + ["release"] * 3
        + ["bury"] * 3
        + ["touch", "kick", "kick", "kick-job", "kick-job", "peek", "peek-ready"]
        + ["peek-delayed", "peek-buried", "stats-job", "stats-job", "stats-tube", "stats"]
        + ["list-tubes", "list-tube-used", "list-tubes-watched", "use", "watch", "ignore", "pause"]
    )
    if kind == "put":
        data = body(rng)
        ttr = rng.choice([0, 60, 120, 2147483648, 4294967295])
        return b"put %d %d %d %d\r\n%s\r\n" % (pri(), delay(), ttr, len(data), data)
    if kind == "reserve":
        return b"reserve-with-timeout 0\r\n"
    if kind == "reserve-job":
        return b"reserve-job %d\r\n" % pick()
    if kind == "delete":
        return b"delete %d\r\n" % pick()
    if kind == "release":
        return b"release %d %d %d\r\n" % (pick(), pri(), delay())
    if kind == "bury":
        return b"bury %d %d\r\n" % (pick(), pri())
    if kind == "touch":
        return b"touch %d\r\n" % pick()
    if kind == "kick":
        return b"kick %d\r\n" % rng.choice([0, 1, 2, 100])
    if kind == "kick-job":
        return b"kick-job %d\r\n" % pick()
    if kind == "peek":
        return b"peek %d\r\n" % pick()
    if kind == "stats-job":
        return b"stats-job %d\r\n" % pick()
    if kind == "stats-tube":
        return b"stats-tube default\r\n"
    if kind in ("use", "watch", "ignore"):
        return b"%s default\r\n" % kind.encode()
    if kind == "pause":
        return b"pause-tube default %d\r\n" % rng.choice([0, 3600])
    return kind.encode() + b"\r\n"


def bad(rng, ids):
    base = good(rng, ids)
    line, sep, rest = base.partition(b"\r\n")
    how = rng.randrange(14)
    words = line.split(b" ")
    if how == 0:
        line = line.replace(b" ", b"  ", 1)
    elif how == 1:
        line += b" "
    elif how == 2:
        line += b" 1"
    elif how == 3 and len(words) > 1:
        line = b" ".join(words[:-1])
    elif how == 4 and len(words) > 1:
        words[-1] = rng.choice([b"-1", b"x", b"1x", b"18446744073709551616", b"4294967296", b"+1", b"01", b""])
        line = b" ".join(words)
    elif how == 5:
        line = line[: rng.randrange(1, len(line) + 1)]
    elif how == 6:
        line = line.upper()
    elif how == 7:
        line = b" " + line
    elif how == 8:
        return line + b"\n" + rest
    elif how == 9:
        line = line + b"x" * rng.choice([180, 215, 230, 400])
    elif how == 10:
        line = line.replace(b" ", b"\t", 1)
    elif how == 11:
        line = line + b"\x00"
    elif how == 12 and len(words) > 1:
        words[1] = rng.choice([b"18446744073709551615", b"00000000000000000001", b"9999999999"])
        line = b" ".join(words)
    elif how == 13:
        line = rng.choice([b"quit x", b"foo", b"", b"puts 1 0 1 1", b"reserve-with-timeout", b"peek-ready 1", b"stats-jobs 1"])
        rest = b""
    return line + b"\r\n" + rest


def trial(upstream, port, mode, seed, steps):
    rng = random.Random(seed)
    servers = [Server("upstream", upstream), Server("port", port)]
    ids = []
    log = []
    try:
        for step in range(steps):
            n = rng.randrange(3)
            if rng.random() < 0.04:
                for s in servers:
                    s.close(n)
                time.sleep(0.05)
                log.append((n, b"<close>", b""))
                continue
            malformed = mode == "bad" and rng.random() < 0.35
            data = bad(rng, ids) if malformed else good(rng, ids)
            if mode == "good":
                replies = [s.framed(n, data) for s in servers]
            else:
                replies = [s.quiet(n, data) for s in servers]
            log.append((n, data, replies[0]))
            m = re.match(rb"INSERTED (\d+)", replies[0])
            if m:
                ids.append(int(m.group(1)))
            if mask(replies[0]) != mask(replies[1]):
                return (seed, step, log, replies)
            if b"<closed>" in replies[0]:
                for s in servers:
                    s.close(n)
    finally:
        for s in servers:
            s.stop()
    return None


def main():
    upstream, port, mode = sys.argv[1:4]
    first, count = int(sys.argv[4]), int(sys.argv[5])
    steps = int(sys.argv[6]) if len(sys.argv) > 6 else 80
    differ = 0
    for seed in range(first, first + count):
        found = trial(upstream, port, mode, seed, steps)
        if found:
            differ += 1
            seed, step, log, replies = found
            print(f"== seed {seed} step {step}: replies differ")
            for n, data, reply in log[-6:]:
                print(f"   conn {n} > {data!r}  < {reply[:120]!r}")
            print(f"   upstream: {replies[0][:400]!r}")
            print(f"   port:     {replies[1][:400]!r}")
            sys.stdout.flush()
    print(f"{count} trials of {steps} steps, mode {mode}: {differ} differ")


main()
