"""Time kernels of experiments/ under several builds, in turns.
usage: kernels_n.py OUT KERNEL... -- NAME=VN2[,KEY=VALUE...]...   (from the root of the repository)
A build is a compiler and settings of its environment (SHIFT and CLANG_HOME are read by diag/shim/clang). Builds whose
names differ only behind an `@` are the places of one variant."""
import csv, json, math, os, statistics as st, subprocess, sys
from collections import defaultdict
from pathlib import Path
out, *rest = sys.argv[1:]; cut = rest.index("--"); kernels, builds = rest[:cut], []
for spec in rest[cut + 1:]:
    name, what = spec.split("=", 1); vn2, *env = what.split(","); builds.append((name, vn2, dict(e.split("=", 1) for e in env)))
ROUNDS = int(os.environ.get("ROUNDS", "3")); TRIALS = os.environ.get("TRIALS", "7"); bad = []
mean = lambda v: math.exp(sum(map(math.log, v)) / len(v)); variants = list(dict.fromkeys(n.split("@")[0] for n, _, _ in builds))
for k in kernels:
    scripts = [f"experiments/{k}/v2/measure.py"] + (["experiments/ordered_maps/v2/measure_u32.py"] if k == "ordered_maps" else [])
    for script in scripts:
        T = defaultdict(lambda: defaultdict(list)); R = defaultdict(lambda: defaultdict(list)); name = f"{k}-{Path(script).stem}"
        for r in range(ROUNDS):
            for who, vn2, env in (builds if r % 2 == 0 else builds[::-1]):
                to = Path(out) / f"{name}-{who}-{r}"; done = subprocess.run([sys.executable, "-B", script, vn2, str(to), "--trials", TRIALS], capture_output=True, text=True, env=os.environ | env)
                if done.returncode: print(name, who, "FAILED", done.stdout[-1500:], done.stderr[-1500:], flush=True); bad.append(name); break
                for s in sorted(to.rglob("summary.csv")):
                    for row in csv.DictReader(open(s)):
                        c = f"{s.parent.name if s.parent != to else ''} {row['case']}".strip(); T[c][who].append(float(row["villanelle_ns"])); R[c][who].append(float(row["ratio"]))
            if name in bad: break
        if name in bad: continue
        ns = {c: {w: st.median(v) for w, v in t.items()} for c, t in T.items()}; ra = {c: {w: st.median(v) for w, v in t.items()} for c, t in R.items()}
        json.dump({"ns": ns, "ratio": ra}, open(Path(out) / f"{name}.json", "w"))
        places = {v: [n for n, _, _ in builds if n.split("@")[0] == v] for v in variants}
        # For each variant: the mean over its places, and its slowest place, against the first variant's; and the ratio to Rust.
        print(f"== {name}: {len(ns)} cases")
        avg = {c: {v: mean([x[p] for p in places[v]]) for v in variants} for c, x in ns.items()}; top = {c: {v: max(x[p] for p in places[v]) for v in variants} for c, x in ns.items()}
        for v in variants:
            q = [mean([ra[c][p] for p in places[v]]) for c in ns]
            print(f"   {v:10} mean place {mean([a[v] / a[variants[0]] for a in avg.values()]):.3f}  slowest place {mean([a[v] / a[variants[0]] for a in top.values()]):.3f}  spread {mean([top[c][v] / min(ns[c][p] for p in places[v]) for c in ns]):.3f}  to Rust {mean(q):.3f}, over 1.2 {sum(x > 1.2 for x in q)}, worst {max(q):.3f}")
        for c in ns:
            print(f"  {c:52}", " ".join(f"{v} {avg[c][v] / avg[c][variants[0]]:.3f}/{top[c][v] / top[c][variants[0]]:.3f} R{mean([ra[c][p] for p in places[v]]):.2f}" for v in variants), flush=True)
raise SystemExit(f"failed: {sorted(set(bad))}" if bad else 0)
