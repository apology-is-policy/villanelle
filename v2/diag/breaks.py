"""usage: breaks.py build BASE HEAD OUT.tar     (from the repository root; writes the breaks into the sources, leaves out those that do not compile)
       breaks.py run BREAKS.json PART PARTS    One suite after another until one fails."""
import json, os, re, subprocess, sys, time
from concurrent.futures import ThreadPoolExecutor
FILES = "surface.rs surface/closed.rs surface/generics.rs surface/modules.rs resolve.rs text.rs syntax.rs typed.rs codegen.rs".split()
SUITES = "modules backend byte_views map_keys promises promises_rails generics closures iterators slices corpus conformance library_ordering library_reduction library_partition settings_domain generated_rails_walks surface".split()
CAP = {"modules": 180, "surface": 300}
ARGS = {"backend": ["symbol"]}   # the tests on names; the others compile programs
def open_ones(every):
    """The breaks that an earlier run did not catch, by file, kind and code."""
    key = lambda b: (b["file"][7:], b["kind"], b["code"]); have = {}
    for b in every: have[key(b)] = have.get(key(b), 0) + 1
    done = {(f, k, c) for f, k, c, n in json.load(open("v2/diag/settled.json")) if have.get((f, k, c)) == n}
    return [b for b in every if key(b) not in done]
def build(base, head, out):
    skip = set()
    for turn in range(40):
        subprocess.run(["git", "checkout", "-q", head, "--", *("v2/src/" + f for f in FILES)], check=True)
        json.dump(sorted(skip), open("v2/diag/skip.json", "w"))
        subprocess.run([sys.executable, "v2/diag/schema.py", ".", base, head, "v2/diag/breaks.json", "v2/diag/skip.json", *("v2/src/" + f for f in FILES)], check=True)
        r = subprocess.run(["cargo", "check", "--locked", "--lib", "--message-format=json"], cwd="v2", capture_output=True, text=True)
        bad = set(); left = []
        for l in r.stdout.splitlines():
            m = json.loads(l).get("message")
            if not m or m["level"] != "error" or not m["spans"]: continue
            here = set()
            for s in m["spans"]:
                if not s["file_name"].startswith("src/"): continue
                text = open("v2/" + s["file_name"]).read().split("\n")
                part = "\n".join(text[s["line_start"] - 1:s["line_end"]]); here |= {int(n) for n in re.findall(r"mutant::\w+\((\d+)", part)}
                if (m["code"] or {}).get("code") == "E0004":
                    here |= {int(n) for n in re.findall(r"if crate::mutant::keep\((\d+)\) =>", "\n".join(text[s["line_start"] - 1:s["line_start"] + 120]))}
            if here - skip: bad |= here
            else: left.append(m["rendered"])
        print("turn", turn, "exit", r.returncode, "left out", sorted(bad), flush=True)
        if r.returncode == 0: break
        if not bad: print("\n".join(left[:5])); print(r.stderr[-3000:]); sys.exit(1)
        skip |= bad
    env = dict(os.environ, CARGO_PROFILE_TEST_DEBUG="0", CARGO_PROFILE_DEV_DEBUG="0"); exe = {}
    r = subprocess.run(["cargo", "test", "--locked", "--no-run", "--message-format=json", *(a for s in SUITES for a in ("--test", s))], cwd="v2", stdout=subprocess.PIPE, text=True, env=env)
    for l in r.stdout.splitlines():
        m = json.loads(l)
        if m.get("executable"): exe[m["target"]["name"]] = m["executable"]
    assert r.returncode == 0; every = json.load(open("v2/diag/breaks.json")); reach = {}
    for s in SUITES:
        log = f"/tmp/seen-{s}"; t = time.time()
        r = subprocess.run([exe[s], *ARGS.get(s, [])], cwd="v2", capture_output=True, text=True, env=dict(os.environ, VN2_MUT_SEEN=log))
        reach[s] = sorted({int(x) for x in open(log)}) if os.path.exists(log) else []
        print(s, "exit", r.returncode, f"{time.time() - t:.1f}s reaches", len(reach[s]), flush=True)
        if r.returncode: print(r.stdout[-3000:]); sys.exit(1)
    json.dump(dict(breaks=every, reach=reach, exe=exe, left_out=sorted(skip)), open("v2/diag/run.json", "w"), ensure_ascii=False)
    subprocess.run(["tar", "cf", out, "-P", *(os.path.abspath(p) for p in exe.values()), os.path.abspath("v2/diag/run.json")], check=True)
def run(listing, part, parts):
    d = json.load(open(listing)); todo = [b for i, b in enumerate(open_ones(d["breaks"])) if i % parts == part]; print(len(d["breaks"]), "breaks,", len(open_ones(d["breaks"])), "to run"); reach = {s: set(v) for s, v in d["reach"].items()}
    def one(b):
        n, tried = b["n"], []
        for s in SUITES:
            if n not in reach[s]: continue
            tried.append(s)
            try: r = subprocess.run([d["exe"][s], *ARGS.get(s, [])], cwd="v2", capture_output=True, text=True, timeout=CAP.get(s, 240), env=dict(os.environ, VN2_MUT=str(n)))
            except subprocess.TimeoutExpired: return b, f"killed {s} (time)"
            if r.returncode:
                f = re.findall(r"^test (\S+) \.\.\. FAILED", r.stdout, re.M); return b, f"killed {s} {len(f)} {f[0] if f else r.stderr.strip()[-80:]!r}"
        return b, "SURVIVES " + ",".join(tried) if tried else "UNREACHED"
    with ThreadPoolExecutor(int(os.environ.get("JOBS", "3"))) as pool:
        for b, v in pool.map(one, todo): print(f"{b['n']} {b['file'][7:]}:{b['line']} {b['kind']} | {v} | {b['code']}", flush=True)
if __name__ == "__main__":
    a = sys.argv[1:]
    build(*a[1:]) if a[0] == "build" else run(a[1], int(a[2]), int(a[3]))
