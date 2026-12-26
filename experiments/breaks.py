"""breaks.py V2 LIST PART PARTS: each break of LIST alone (a Python file with TESTS and B = [(name, file, old, new)]), and the tests that notice it (PARTS 0 only checks the places)."""
import pathlib, re, subprocess, sys
root, part, parts = pathlib.Path(sys.argv[1]), int(sys.argv[3]), int(sys.argv[4])
spec = {}; exec(pathlib.Path(sys.argv[2]).read_text(), spec)
made, bad = [], []
for name, path, old, new in spec["B"]:
    text = (root / path).read_text()
    if text.count(old) != 1 or old == new: bad.append(f"{name}: {text.count(old)} places")
    made.append((name, path, text, text.replace(old, new)))
if len({m[0] for m in made}) != len(made): bad.append("a name stands twice")
if bad: sys.exit("\n".join(bad))
if parts == 0: sys.exit(f"{len(made)} breaks, each at one place")
def tests():
    args = [a for t in spec["TESTS"] for a in ("--test", t)]
    try: r = subprocess.run(["cargo", "test", "--locked", "--no-fail-fast", *args], cwd=root, capture_output=True, text=True, timeout=1200)
    except subprocess.TimeoutExpired: return "1 tests fail (no end within 20 minutes)"
    failed = re.findall(r"^test (\S+) \.\.\. FAILED", r.stdout, re.M)
    wrongly = r.stdout.count("accepted though it must not be")
    if failed: return f"{len(failed)} tests fail {failed}" + (f" ACCEPTED WRONGLY {wrongly}" if wrongly else "")
    return "NOTHING NOTICES IT" if r.returncode == 0 else "NO ANSWER " + r.stderr[-600:].replace("\n", " ")
if part == 0: print(f"unbroken: {tests()}", flush=True)
for name, path, text, broken in made[part::parts]:
    (root / path).write_text(broken); print(f"{name}: {tests()}", flush=True); (root / path).write_text(text)
