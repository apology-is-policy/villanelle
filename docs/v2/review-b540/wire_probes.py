#!/usr/bin/env python3
"""Two differences on the wire that the port's README does not list.

usage: wire_probes.py UPSTREAM PORT

Each case starts a fresh server of each kind, sends the same bytes on one
connection and prints the first line of every reply; of a `stats` reply it
prints the `cmd-put` line.
"""
import re
import socket
import subprocess
import sys
import time


def start(kind, exe):
    if kind == "upstream":
        s = socket.socket()
        s.bind(("127.0.0.1", 0))
        port = s.getsockname()[1]
        s.close()
        p = subprocess.Popen([exe, "-l", "127.0.0.1", "-p", str(port)], stdout=subprocess.DEVNULL,
                             stderr=subprocess.DEVNULL)
    else:
        p = subprocess.Popen([exe, "-p", "0"], stdout=subprocess.PIPE, stderr=subprocess.DEVNULL)
        port = int(p.stdout.readline().decode().strip().rsplit(":", 1)[1])
    time.sleep(0.3)
    return p, port


def talk(port, sends):
    c = socket.create_connection(("127.0.0.1", port))
    replies = []
    for data in sends:
        c.sendall(data)
        c.settimeout(0.5)
        got = b""
        try:
            while True:
                more = c.recv(65536)
                if not more:
                    got += b"<closed>"
                    break
                got += more
                c.settimeout(0.1)
        except socket.timeout:
            pass
        count = re.search(rb"cmd-put: \d+", got)
        replies.append(count.group(0) if count else got.split(b"\r\n")[0][:40])
    c.close()
    return replies


BURIED = [b"put 1 0 60 1\r\nx\r\n", b"reserve-with-timeout 0\r\n", b"bury 1 0\r\n"]
CASES = {
    "a put with a bare LF after its size, then stats": [b"put 1 0 60 1\na\r\n", b"stats\r\n"],
    "a put with a NUL after its size, then stats": [b"put 1 0 60 1\x00\r\n", b"stats\r\n"],
    "one buried job, then kick 4294967296": BURIED + [b"kick 4294967296\r\n"],
    "one buried job, then kick 4294967297": BURIED + [b"kick 4294967297\r\n"],
}
for name, sends in CASES.items():
    print(name)
    for kind, exe in (("upstream", sys.argv[1]), ("port", sys.argv[2])):
        p, port = start(kind, exe)
        try:
            print(f"   {kind:8s} {talk(port, sends)}")
        finally:
            p.kill()
            p.wait()
