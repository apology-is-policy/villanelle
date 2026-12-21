import collections, os, re, shutil, socket, subprocess, time
from concurrent.futures import ThreadPoolExecutor
N = 40
OLD = "        if (j->r.deadline_at >= nanoseconds())\n            break;"
NEW = """        int64 seen = nanoseconds();
        if (j->r.deadline_at %s seen) {
            if (!c->in_conns)
                fprintf(stderr, "LOST %%lld\\n", (long long)(j->r.deadline_at - seen));
            break;
        }"""
for v, op in (("asis", ">="), ("strict", ">")):
    shutil.copytree("original", v)
    s = open(v + "/prot.c").read(); assert s.count(OLD) == 1
    open(v + "/prot.c", "w").write(s.replace(OLD, NEW % op))
    subprocess.run(["make", "-s", "-C", v, "USE_SYSTEMD=no", "CC=clang", "CFLAGS=-std=gnu11 -O2", "beanstalkd"], check=True)
subprocess.run(["rustc", "--edition", "2024", "v2/applications/beanstalkd/tests/stall.rs", "-o", "stall"], check=True)
def one(v):
    s = socket.socket(); s.bind(("127.0.0.1", 0)); port = s.getsockname()[1]; s.close()
    p = subprocess.Popen([v + "/beanstalkd", "-l", "127.0.0.1", "-p", str(port)], stdout=subprocess.DEVNULL, stderr=subprocess.PIPE, text=True)
    try:
        time.sleep(0.2)
        r = subprocess.run(["./stall", f"127.0.0.1:{port}"], capture_output=True, text=True, timeout=60)
    finally: p.kill()
    return r.returncode == 0, re.findall(r"LOST (-?\d+)", p.stderr.read())
with ThreadPoolExecutor(4) as p:
    for v in ("asis", "strict"):
        got = list(p.map(one, [v] * N))
        table = collections.Counter((("client ok" if ok else "client failed"), len(lost)) for ok, lost in got)
        print(v, "runs by (client, timers lost):", dict(table), "deadline - clock at each loss, ns:", sorted(collections.Counter(x for _, l in got for x in l).items()), flush=True)
