#!/usr/bin/env python3
"""Boundary values on the wire, both servers. usage: bounds.py UPSTREAM PORT"""
import re, socket, subprocess, sys, time
MASK = re.compile(rb"^(age|time-left|file|pause-time-left|pid|version|rusage-utime|rusage-stime|uptime|binlog-[a-z-]+|id|hostname|os|platform): .*$", re.M)
def start(kind, exe, extra=()):
    if kind == "upstream":
        s = socket.socket(); s.bind(("127.0.0.1", 0)); port = s.getsockname()[1]; s.close()
        p = subprocess.Popen([exe, "-l", "127.0.0.1", "-p", str(port), *extra], stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
    else:
        p = subprocess.Popen([exe, "-p", "0", *extra], stdout=subprocess.PIPE, stderr=subprocess.DEVNULL)
        line = p.stdout.readline().decode().strip()
        if not line: return p, None
        port = int(line.rsplit(":", 1)[1])
    time.sleep(0.3); return p, port
def talk(port, sends):
    c = socket.create_connection(("127.0.0.1", port)); out = []
    for data in sends:
        c.sendall(data); c.settimeout(1.2); got = b""
        try:
            while True:
                more = c.recv(1 << 20)
                if not more: got += b"<closed>"; break
                got += more; c.settimeout(0.25)
        except socket.timeout: pass
        got = MASK.sub(b"", got)
        out.append(got if len(got) < 400 else got[:60] + b"...%d bytes" % len(got))
    c.close(); return out
M = 4294967295
cases = {}
for name, v in (("max", M), ("over", M + 1), ("huge", 10**30)):
    cases[f"put priority {name}"] = [b"put %d 0 60 1\r\nx\r\n" % v, b"stats-job 1\r\n"]
    cases[f"put delay {name}"] = [b"put 0 %d 60 1\r\nx\r\n" % v, b"stats-job 1\r\n"]
    cases[f"put ttr {name}"] = [b"put 0 0 %d 1\r\nx\r\n" % v, b"stats-job 1\r\n"]
    cases[f"reserve-with-timeout {name}"] = [b"put 0 0 60 1\r\nx\r\n", b"reserve-with-timeout %d\r\n" % v]
    cases[f"release pri/delay {name}"] = [b"put 0 0 60 1\r\nx\r\n", b"reserve\r\n", b"release 1 %d %d\r\n" % (v, v), b"stats-job 1\r\n"]
    cases[f"bury pri {name}"] = [b"put 0 0 60 1\r\nx\r\n", b"reserve\r\n", b"bury 1 %d\r\n" % v, b"stats-job 1\r\n"]
    cases[f"pause-tube {name}"] = [b"pause-tube default %d\r\n" % v, b"stats-tube default\r\n"]
    cases[f"job id {name}"] = [b"peek %d\r\n" % v, b"delete %d\r\n" % v, b"kick-job %d\r\n" % v, b"stats-job %d\r\n" % v, b"touch %d\r\n" % v]
cases["job id 2^64-1 and 2^64"] = [b"peek 18446744073709551615\r\n", b"peek 18446744073709551616\r\n", b"peek 0\r\n"]
cases["body 65535"] = [b"put 0 0 60 65535\r\n" + b"a" * 65535 + b"\r\n", b"peek 1\r\n"]
cases["body 65536"] = [b"put 0 0 60 65536\r\n" + b"a" * 65536 + b"\r\n", b"peek 1\r\n"]
cases["body 0"] = [b"put 0 0 60 0\r\n\r\n", b"peek 1\r\n"]
cases["body size huge"] = [b"put 0 0 60 99999999999999999999\r\n", b"stats\r\n"]
cases["line 224 bytes"] = [b"use " + b"a" * 218 + b"\r\n"]
cases["line 225 bytes"] = [b"use " + b"a" * 219 + b"\r\n", b"list-tube-used\r\n"]
cases["tube name 200 and 201"] = [b"stats-tube " + b"a" * 200 + b"\r\n", b"stats-tube " + b"a" * 201 + b"\r\n"]
cases["leading zeros and plus"] = [b"put 000 00 060 01\r\nx\r\n", b"peek 01\r\n", b"peek +1\r\n", b"put 0 0 60 1 \r\nx\r\n"]
cases["empty line and spaces"] = [b"\r\n", b" \r\n", b"stats \r\n", b" stats\r\n", b"peek-ready \r\n"]
differ = 0
for name, sends in cases.items():
    res = {}
    for kind, exe in (("upstream", sys.argv[1]), ("port", sys.argv[2])):
        p, port = start(kind, exe)
        try: res[kind] = talk(port, sends)
        except OSError as e: res[kind] = [repr(e).encode()]
        finally: p.kill(); p.wait()
    if res["upstream"] != res["port"]:
        differ += 1
        print("DIFFER", name)
        for i, (a, b) in enumerate(zip(res["upstream"], res["port"])):
            if a != b: print("   send", i, sends[i][:50]); print("      upstream", a[:300]); print("      port    ", b[:300])
    else:
        print("same  ", name, [r.split(b"\r\n")[0][:24] for r in res["port"]])
print(differ, "of", len(cases), "cases differ")
