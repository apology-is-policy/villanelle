"""Times named cases of the kernels at four places of the code, in both languages.
usage: places.py VN2 OUT CLANG_NAME=CLANG... -- KERNEL:CASE[,CASE...]...
A place is a shift of all code of the module or the crate by 0, 16, 32 or 48 bytes modulo 64."""
import importlib.util, json, math, os, random, statistics as st, subprocess, sys
from pathlib import Path
sys.path.insert(0, "experiments"); import v2_measure
vn2, out, *rest = sys.argv[1:]; cut = rest.index("--"); out = Path(out).resolve(); vn2 = Path(vn2).resolve()
# NAME=CLANG[+VARIANT]: `branchy` writes each take with a branch (branchy.py); `owned` puts the partition's vector in the form of a rest before the loop.
clangs = dict(c.split("=", 1) for c in rest[:cut]); SHIFTS = (0, 16, 32, 48); ROUNDS = int(os.environ.get("ROUNDS", "9"))
def sh(*c, **k):
    d = subprocess.run([str(x) for x in c], text=True, capture_output=True, **k)
    if d.returncode: raise SystemExit(f"{c} failed:\n{d.stdout[-2000:]}{d.stderr[-3000:]}")
    return d.stdout
def owned(ir):
    a = "  %r0 = load %vn2.vec, ptr %slot_0\n  store %vn2.vec %r0, ptr %slot_4\n  br label %b1_entry\n"; assert ir.count(a) == 1
    b = """  %r0 = load %vn2.vec, ptr %slot_0
  %x1 = extractvalue %vn2.vec %r0, 2
  %x2 = icmp sgt i64 %x1, 0
  %x3 = select i1 %x2, i64 -9223372036854775808, i64 %x1
  %y1 = extractvalue %vn2.vec %r0, 0
  %x5 = icmp eq i64 %x1, 0
  br i1 %x5, label %xown, label %xgo
xown:
  %x7 = extractvalue %vn2.vec %r0, 1
  %x8 = call preserve_mostcc ptr @vn2_vec_own(ptr %y1, i64 %x7, i64 4)
  br label %xgo
xgo:
  %x9 = phi ptr [ %x8, %xown ], [ %y1, %b0_s2 ]
  %x10 = or i64 %x3, -9223372036854775808
  %x11 = insertvalue %vn2.vec %r0, ptr %x9, 0
  %x4 = insertvalue %vn2.vec %x11, i64 %x10, 2
  store %vn2.vec %x4, ptr %slot_4
  br label %b1_entry
"""
    return ir.replace(a, b).replace("  %r17 = add i64 %r6, 1\n", "  %r17 = add nuw i64 %r6, 1\n", 1)
def branchy(ir):
    (out / "a.ll").write_text(ir); sh(sys.executable, "v2/diag/branchy.py", out / "a.ll", out / "b.ll"); return (out / "b.ll").read_text()
OLD = os.environ["OLD_VN2"]
import re
LIKELY, RARE = ', !prof !{!"branch_weights", i32 1023, i32 1}', ', !prof !{!"branch_weights", i32 1, i32 1023}'
def marked(ir, *parts):
    """The branches of a take (`tail`) and of a push (`grow`) with weights: the rest of a tail is likely, a copy and a growth are not."""
    if "tail" in parts:
        ir, n = re.subn(r"(?m)^(  br i1 %\w+, label %take_rest_\d+, label %take_whole_\d+)$", r"\1" + LIKELY, ir); assert n, "no take"
        ir = re.sub(r"(?m)^(  br i1 %\w+, label %take_own_\d+, label %take_first_\d+)$", r"\1" + RARE, ir)
    if "grow" in parts:
        ir = re.sub(r"(?m)^(  br i1 %\w+, label %push_grow_\d+, label %push_put_\d+)$", r"\1" + RARE, ir)
    return ir
FORMS = {"tail": lambda ir: marked(ir, "tail"), "tailgrow": lambda ir: marked(ir, "tail", "grow"), "oldgrow": lambda ir: marked(FORMS["old"](ir), "grow"), "": lambda ir: ir, "old": lambda ir: v2_measure.declared(sh(OLD, "emit-llvm", here / program))[0], "branchy": branchy, "owned": owned}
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
    names = [n for n, c in clangs.items() if kernel == "partition" or not c.endswith("+owned")]
    for shift in SHIFTS:
        for name in names:
            clang, _, form = clangs[name].partition("+"); ll = into / f"{name}-{shift}.ll"
            ll.write_text(f'module asm ".text"\nmodule asm ".balign 64"\nmodule asm ".skip {shift}"\n' + FORMS[form](ir))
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
        t = {n: [st.median(times[c, n, s]) for s in SHIFTS] for n in (*names, "rust")}; table[f"{kernel} {c}"] = t
        for n in names:
            print(f"{kernel:16}{c:28}{n:8} ours {' '.join(f'{x:10.1f}' for x in t[n])}  rust {' '.join(f'{x:10.1f}' for x in t['rust'])}  mean {mean(t[n]) / mean(t['rust']):.3f} slowest {max(t[n]) / max(t['rust']):.3f} fastest {min(t[n]) / min(t['rust']):.3f} worst pair {max(t[n]) / min(t['rust']):.3f}", flush=True)
(out / "places.json").write_text(json.dumps(table, indent=1))
