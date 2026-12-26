"""planted.py ROOT LIST PART PARTS SEEDS SLICE... : each fault of LIST alone (B = [(name, [(file, old, new), ...])]), and what a campaign of
policies finds of it. PARTS 0 only checks the places. A fault counts as noticed where a run breaks an accepted policy (`unsound`); what else is
found is said by its kind. Without a finding the reports are compared with those of the code as it is."""
import collections, os, pathlib, re, subprocess, sys, time
root, part, parts, seeds, slices = pathlib.Path(sys.argv[1]).resolve(), int(sys.argv[3]), int(sys.argv[4]), sys.argv[5], sys.argv[6:]
spec = {}; exec(pathlib.Path(sys.argv[2]).read_text(), spec)
made, bad = [], []
for name, edits in spec["B"]:
    texts = {}
    for path, old, new in edits:
        text = texts.get(path) or (root / path).read_text()
        if text.count(old) != 1 or old == new: bad.append(f"{name}: {path}: {text.count(old)} places of {old[:60]!r}")
        texts[path] = text.replace(old, new)
    made.append((name, texts))
if len({m[0] for m in made}) != len(made): bad.append("a name stands twice")
if bad: sys.exit("\n".join(bad))
if parts == 0: sys.exit(f"{len(made)} faults, each at its places")
target = pathlib.Path(os.environ.get("CARGO_TARGET_DIR", root / "target"))
def tests():
    args = [a for t in slices for a in ("--test", t)]
    try: r = subprocess.run(["cargo", "test", "--locked", "--no-fail-fast", *args], cwd=root, capture_output=True, text=True, timeout=1200)
    except subprocess.TimeoutExpired: return "OTHERWISE no end within 20 minutes"
    failed = re.findall(r"^test (\S+) \.\.\. FAILED", r.stdout, re.M)
    if failed: return f"NOTICED by {len(failed)} tests, {r.stdout.count('accepted though')} accepted wrongly: {failed[:4]}"
    return "NOTHING" if r.returncode == 0 else "NO BUILD " + r.stderr[-900:].replace("\n", " ")
if seeds == "tests":
    print(f"unbroken: {tests()}", flush=True)
    for name, texts in made[part::parts]:
        before = {path: (root / path).read_text() for path in texts}
        for path, text in texts.items(): (root / path).write_text(text)
        print(f"{name}: {tests()}", flush=True)
        for path, text in before.items(): (root / path).write_text(text)
    sys.exit()
def campaign():
    b = subprocess.run(["cargo", "build", "--release", "--locked", "--bin", "vn2"], cwd=root, capture_output=True, text=True)
    if b.returncode: return "NO BUILD " + b.stderr[-900:].replace("\n", " "), None
    runs = [subprocess.Popen([str(target / "release/vn2"), "fuzz", "--policies", "--slice", s, "--seed", "1", "--count", seeds, "--seconds", "10"],
            cwd=root, stdout=subprocess.PIPE, stderr=subprocess.DEVNULL, text=True) for s in slices]
    outs = []
    for r in runs:
        try: outs.append(r.communicate(timeout=900)[0])
        except subprocess.TimeoutExpired: r.kill(); outs.append(r.communicate()[0] + "\nseed 0 no-end: \n")
    kinds, first = collections.Counter(), {}
    for s, out in zip(slices, outs):
        for seed, kind, detail in re.findall(r"^seed (\d+) ([a-z-]+): (.*)", out, re.M):
            kinds[kind] += 1; first.setdefault(kind, f"slice {s} seed {seed}: {detail[:260]}")
    lines = ["\n".join(l for l in out.split("\n") if not l.startswith("the search:")) for out in outs]
    return (kinds, first), lines
t = time.time(); whole, usual = campaign()
print(f"unbroken: {whole} in {time.time() - t:.0f} s", flush=True)
if usual is None or whole[0]: sys.exit("the code as it is has findings")
for name, texts in made[part::parts]:
    before = {path: (root / path).read_text() for path in texts}
    for path, text in texts.items(): (root / path).write_text(text)
    t = time.time(); found, lines = campaign()
    for path, text in before.items(): (root / path).write_text(text)
    took = f"({time.time() - t:.0f} s)"
    if lines is None: print(f"{name}: {found} {took}", flush=True); continue
    kinds, first = found
    if kinds["unsound"]: print(f"{name}: NOTICED {dict(kinds)} {took} | {first['unsound']}", flush=True)
    elif kinds: print(f"{name}: OTHERWISE {dict(kinds)} {took} | " + " | ".join(f"{k} {v}" for k, v in first.items()), flush=True)
    else: print(f"{name}: NOTHING, the reports are {'the same' if lines == usual else 'DIFFERENT'} {took}", flush=True)
