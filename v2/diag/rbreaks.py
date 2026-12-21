"""Break the queue's Rails sources one place at a time and run fixtures in the two interpreters.
usage: rbreaks.py V2-DIR SCRATCH BREAKS.txt FIXTURE...
BREAKS.txt: blocks separated by a line '%%'; first line NAME FILE [fixtures], then OLD, a line '=>', NEW."""
import os, re, shutil, subprocess, sys
from concurrent.futures import ThreadPoolExecutor
VN = os.environ.get("VN") or os.path.join(os.path.dirname(os.path.abspath(__file__)), "../../v2-build-claude/target/release/vn2")
root, work, listing, fixtures = os.path.abspath(sys.argv[1]), os.path.abspath(sys.argv[2]), sys.argv[3], sys.argv[4:]
breaks = []
for block in open(listing).read().split("\n%%\n"):
    head, body = block.strip("\n").split("\n", 1)
    name, path = head.split()[:2]
    old, new = body.split("\n=>\n") if "\n=>\n" in body else (body.removesuffix("\n=>"), "")
    count = open(f"{root}/applications/beanstalkd/{path}").read().count(old)
    assert count == 1, (name, count)
    breaks.append((name, path, old, new))
shutil.rmtree(work, ignore_errors=True)
def tree(name):
    for d in ("applications/beanstalkd", "tests/beanstalkd", "library"):
        shutil.copytree(f"{root}/{d}", f"{work}/{name}/{d}", ignore=shutil.ignore_patterns("*.c", "*.rs", "*.md"))
    return f"{work}/{name}"
def run(item):
    name, path, old, new = item
    d = tree(name)
    if path:
        p = f"{d}/applications/beanstalkd/{path}"; s = open(p).read(); open(p, "w").write(s.replace(old, new))
    bad = []
    for f in fixtures:
        r = subprocess.run([VN, "test", f"tests/beanstalkd/{f}.rails"], cwd=d, capture_output=True, text=True, timeout=300)
        if r.returncode:
            last = ((r.stdout + r.stderr).strip().splitlines() or [""])[-1]
            m = re.search(r"(\d+) runs, .* (\d+) failures", last)
            # A source that is refused runs nothing and shows nothing of the cases.
            bad.append(f"{f}: {m[2]} of {m[1]} cases" if m and int(m[1]) else "INVALID " + (r.stdout + r.stderr).strip().splitlines()[0][:150])
            break
    shutil.rmtree(d)
    return name, bad
name, base = run(("unchanged", None, "", "")); print("unchanged:", base or "passes"); assert not base
alive, invalid = [], []
with ThreadPoolExecutor(int(os.environ.get("JOBS", "2"))) as p:
    for name, bad in p.map(run, breaks):
        print(f"{name}: {'; '.join(bad) if bad else 'SURVIVES'}", flush=True)
        if not bad: alive.append(name)
        elif "INVALID" in bad[0]: invalid.append(name)
print(len(breaks), "breaks, survive:", alive, "invalid:", invalid)
