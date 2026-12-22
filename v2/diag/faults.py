"""Minor page faults and times of the partition kernel's two binaries, plain and with transparent huge pages.
usage: faults.py DIR   (DIR has `villanelle` and `rust`)"""
import os, statistics as st, subprocess, sys
d = sys.argv[1]; REPS = 2000
CASES = {"full": (4096, 4096), "stop-first": (4096, 0), "stop-middle": (4096, 2048), "stop-last": (4096, 4095)}
def run(b, n, stop, reps, env):
    p = subprocess.Popen([f"{d}/{b}"] + (["partition"] if b == "villanelle" else []) + [str(n), str(stop), "ascending", str(reps)], stdout=subprocess.PIPE, env={**os.environ, **env})
    out = p.stdout.read().decode(); _, status, use = os.wait4(p.pid, 0); assert status == 0, out
    return float(out.split(",")[0]), use.ru_minflt
for name, env in {"plain": {}, "huge pages": {"GLIBC_TUNABLES": "glibc.malloc.hugetlb=1"}}.items():
    for case, (n, stop) in CASES.items():
        line = f"{name:11} {case:12}"; ns = {}
        for b in ("villanelle", "rust"):
            got = [run(b, n, stop, REPS, env) for _ in range(9)]; base = [run(b, n, stop, 1, env)[1] for _ in range(3)]
            ns[b] = st.median(g[0] for g in got); line += f"  {b} {ns[b]:9.0f} ns {(st.median(g[1] for g in got) - st.median(base)) / REPS:6.2f} faults"
        print(line, f" ratio {ns['villanelle'] / ns['rust']:.2f}", flush=True)
