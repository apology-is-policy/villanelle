"""Times named cases of the kernels at four places of the code, in both languages.
usage: places.py VN2 OUT CLANG_NAME=CLANG... -- KERNEL:CASE[,CASE...]...
A place is a shift of all code of the module or the crate by 0, 16, 32 or 48 bytes modulo 64."""
import importlib.util, json, math, os, random, statistics as st, subprocess, sys
from pathlib import Path
sys.path.insert(0, "experiments"); import v2_measure
vn2, out, *rest = sys.argv[1:]; cut = rest.index("--"); out = Path(out).resolve(); vn2 = Path(vn2).resolve()
clangs = dict(c.split("=", 1) for c in rest[:cut]); SHIFTS = (0, 16, 32, 48); ROUNDS = int(os.environ.get("ROUNDS", "9"))
def sh(*c, **k):
    d = subprocess.run([str(x) for x in c], text=True, capture_output=True, **k)
    if d.returncode: raise SystemExit(f"{c} failed:\n{d.stdout[-2000:]}{d.stderr[-3000:]}")
    return d.stdout
mean = lambda v: math.exp(sum(map(math.log, v)) / len(v)); table = {}
for spec in rest[cut + 1:]:
    kernel, cases = spec.split(":", 1); cases = cases.split(","); got = []
    v2_measure.main = lambda *a, **k: got.append((a, k))
    file = Path(f"experiments/{kernel}/v2/measure.py").resolve(); s = importlib.util.spec_from_file_location(kernel, file)
    m = importlib.util.module_from_spec(s); s.loader.exec_module(m)
    (_, here, program, driver, rust, known, arguments, check, repetitions, *_), _ = got[0]
    ours, theirs = (arguments["villanelle"], arguments["rust"]) if isinstance(arguments, dict) else (arguments, arguments)
    assert set(cases) <= set(known), (cases, known)
    into = out / kernel; into.mkdir(parents=True); binaries = {}
    (into / "module.h").write_text(sh(vn2, "emit-c", here / program)); ir = v2_measure.declared(sh(vn2, "emit-llvm", here / program))[0]
    for shift in SHIFTS:
        ll = into / f"m{shift}.ll"; ll.write_text(f'module asm ".text"\nmodule asm ".balign 64"\nmodule asm ".skip {shift}"\n' + ir)
        for name, clang in clangs.items():
            b = into / f"{name}-{shift}"; binaries[name, shift] = b
            sh(clang, "-O3", "-flto=thin", "-fuse-ld=lld", "-Wno-override-module", "-I", "experiments", "-I", into, ll, here / driver, "-o", b)
        pad = into / f"pad{shift}.s"; pad.write_text(f'.text\n.balign 64\n.skip {shift}\n.section .note.GNU-stack,"",%progbits\n'); sh("cc", "-c", pad, "-o", pad.with_suffix(".o"))
        w = into / f"link{shift}"; w.write_text(f'#!/bin/sh\nexec cc {pad.with_suffix(".o")} "$@"\n'); w.chmod(0o755); b = into / f"rust-{shift}"; binaries["rust", shift] = b
        sh("rustc", "--edition", "2021", "-C", "opt-level=3", "-C", f"linker={w}", here / rust, "-o", b)
    for (name, shift), b in binaries.items():
        if shift in (0, 16): print(kernel, name, shift, [l[:60] for l in sh("nm", "-C", b).splitlines() if any(x in l for x in (" partition", "::kept", "collected", "sort_same", "merge_pass", "lower_bound", "descending_end"))][:6])
    times = {}
    for r in range(ROUNDS + 1):
        jobs = [(k, c) for k in binaries for c in cases]; random.Random(r).shuffle(jobs)
        for k, c in jobs:
            a = (theirs if k[0] == "rust" else ours)(c, repetitions); fields = sh(binaries[k], *a).split(",")
            if r: times.setdefault((c, *k), []).append(float(fields[0]))
    for c in cases:
        t = {n: [st.median(times[c, n, s]) for s in SHIFTS] for n in (*clangs, "rust")}; table[f"{kernel} {c}"] = t
        for n in clangs:
            print(f"{kernel:16}{c:28}{n:8} ours {' '.join(f'{x:10.1f}' for x in t[n])}  rust {' '.join(f'{x:10.1f}' for x in t['rust'])}  mean {mean(t[n]) / mean(t['rust']):.3f} slowest {max(t[n]) / max(t['rust']):.3f} fastest {min(t[n]) / min(t['rust']):.3f} worst pair {max(t[n]) / min(t['rust']):.3f}", flush=True)
(out / "places.json").write_text(json.dumps(table, indent=1))
