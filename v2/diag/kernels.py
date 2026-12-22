"""Time kernels of experiments/ with two compilers, in turns.
usage: kernels.py BEFORE AFTER OUT KERNEL...   (from the root of the repository)"""
import csv, math, os, statistics as st, subprocess, sys
from collections import defaultdict
from pathlib import Path
before, after, out, *kernels = sys.argv[1:]; ROUNDS = int(os.environ.get("ROUNDS", "3")); bad = []; mean = lambda v: math.exp(sum(map(math.log, v)) / len(v))
for k in kernels:
    scripts = [f"experiments/{k}/v2/measure.py"] + (["experiments/ordered_maps/v2/measure_u32.py"] if k == "ordered_maps" else [])
    for script in scripts:
        T = defaultdict(lambda: defaultdict(list)); name = f"{k}-{Path(script).stem}"
        for r in range(ROUNDS):
            for who, vn2 in (("before", before), ("after", after))[:: 1 if r % 2 == 0 else -1]:
                to = Path(out) / f"{name}-{who}-{r}"; done = subprocess.run([sys.executable, "-B", script, vn2, str(to), "--trials", os.environ.get("TRIALS", "7")], capture_output=True, text=True)
                if done.returncode: print(name, who, "FAILED", done.stdout[-1500:], done.stderr[-1500:], flush=True); bad.append(name); break
                for s in sorted(to.rglob("summary.csv")):
                    for row in csv.DictReader(open(s)):
                        c = (s.parent.name if s.parent != to else "", row["case"]); T[c][who].append(float(row["villanelle_ns"])); T[c][who + "_ratio"].append(float(row["ratio"]))
        if name in bad: continue
        m = {c: {w: st.median(v) for w, v in t.items()} for c, t in T.items()}
        print(f"== {name}: {len(m)} cases; after/before {mean([x['after'] / x['before'] for x in m.values()]):.3f}; ratio to Rust before {mean([x['before_ratio'] for x in m.values()]):.3f} worst {max(x['before_ratio'] for x in m.values()):.3f}, after {mean([x['after_ratio'] for x in m.values()]):.3f} worst {max(x['after_ratio'] for x in m.values()):.3f}", flush=True)
        for c, x in sorted(m.items(), key=lambda i: i[1]["after"] / i[1]["before"], reverse=True):
            print(f"  {x['after'] / x['before']:.3f}  to Rust {x['before_ratio']:.3f} -> {x['after_ratio']:.3f}  {' '.join(c).strip()}")
raise SystemExit(f"failed: {sorted(set(bad))}" if bad else 0)
