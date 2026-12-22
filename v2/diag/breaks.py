"""usage: breaks.py build BASE HEAD OUT.tar     (from the repository root; writes the breaks into the sources, leaves out those that do not compile)
       breaks.py run BREAKS.json PART PARTS    One suite after another until one fails."""
import json, os, re, subprocess, sys, time
from concurrent.futures import ThreadPoolExecutor
FILES = "reads.rs origins.rs check.rs facts.rs facts/search.rs facts/completion.rs resolve.rs surface.rs surface/modules.rs script.rs lib.rs codegen.rs codegen/loops.rs codegen/guarded_merge.rs bin/vn2.rs".split()
SUITES = "messages warnings cells promises cell_rules checker_slice2 checker_slice3 closures iterators modules reads lib checker generics surface loop_alignment_native".split()
CAP = {"modules": 180, "surface": 300}
def build(base, head, out):
    keep = set(json.load(open("v2/diag/keep.json"))); skip = {n for n in range(1, 6000) if n not in keep}; mine = set(skip)
    for turn in range(40):
        subprocess.run(["git", "checkout", "-q", head, "--", *("v2/src/" + f for f in FILES)], check=True)
        json.dump(sorted(skip), open("v2/diag/skip.json", "w"))
        subprocess.run([sys.executable, "v2/diag/schema.py", ".", base, head, "v2/diag/breaks.json", "v2/diag/skip.json", *("v2/src/" + f for f in FILES)], check=True)
        b = open("v2/src/bin/vn2.rs").read(); open("v2/src/bin/vn2.rs", "w").write(b.replace("crate::mutant", "villanelle_v2::mutant"))
        r = subprocess.run(["cargo", "check", "--locked", "--lib", "--bins", "--message-format=json"], cwd="v2", capture_output=True, text=True)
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
    r = subprocess.run(["cargo", "test", "--locked", "--no-run", "--message-format=json", "--lib", *(a for s in SUITES if s != "lib" for a in ("--test", s))], cwd="v2", stdout=subprocess.PIPE, text=True, env=env)
    for l in r.stdout.splitlines():
        m = json.loads(l)
        if m.get("executable"): exe["lib" if "lib" in m["target"]["kind"] else m["target"]["name"]] = m["executable"]
    assert r.returncode == 0; every = json.load(open("v2/diag/breaks.json")); reach = {}
    assert every and len(skip - mine) * 4 < len(keep), ("many breaks are left out", len(every), len(skip - mine))
    for s in SUITES:
        log = f"/tmp/seen-{s}"; t = time.time()
        r = subprocess.run([exe[s]], cwd="v2", capture_output=True, text=True, env=dict(os.environ, VN2_MUT_SEEN=log))
        reach[s] = sorted({int(x) for x in open(log)}) if os.path.exists(log) else []
        print(s, "exit", r.returncode, f"{time.time() - t:.1f}s reaches", len(reach[s]), flush=True)
        if r.returncode: print(r.stdout[-3000:]); sys.exit(1)
    assert any(reach.values()), "no suite reaches a break"
    json.dump(dict(breaks=every, reach=reach, exe=exe, left_out=sorted(skip - mine)), open("v2/diag/run.json", "w"), ensure_ascii=False)
    subprocess.run(["tar", "cf", out, "-P", *(os.path.abspath(p) for p in exe.values()), os.path.abspath("v2/diag/run.json")], check=True)
def watched(exe, cap, n):
    """The exit code, the output and why it was stopped. A broken search can take all the memory of the machine."""
    out = f"/tmp/break-{n}"; t = time.time()
    with open(out, "w") as f:
        p = subprocess.Popen([exe], cwd="v2", stdout=f, stderr=subprocess.STDOUT, env=dict(os.environ, VN2_MUT=str(n)))
        why = ""
        while p.poll() is None:
            time.sleep(0.2)
            try: size = int(re.search(r"VmRSS:\s+(\d+)", open(f"/proc/{p.pid}/status").read())[1])
            except (OSError, TypeError): size = 0
            why = "time" if time.time() - t > cap else "memory" if size > 4_000_000 else ""
            if why: p.kill(); p.wait(); break
    text = open(out, errors="replace").read(); os.remove(out); return p.returncode, text, why
def run(listing, part, parts):
    d = json.load(open(listing)); skip = {int(x) for x in os.environ.get("SKIP", "").split()}; todo = [b for b in d["breaks"] if b["n"] not in skip][part::parts]; reach = {s: set(v) for s, v in d["reach"].items()}; assert todo, "nothing to do"
    def one(b):
        n, tried = b["n"], []
        for s in SUITES:
            if n not in reach[s]: continue
            tried.append(s)
            code, text, why = watched(d["exe"][s], CAP.get(s, 240), n)
            if why: return b, f"killed {s} ({why})"
            if code:
                f = re.findall(r"^test (\S+) \.\.\. FAILED", text, re.M); return b, f"killed {s} {len(f)} {f[0] if f else text.strip()[-80:]!r}"
        return b, "SURVIVES " + ",".join(tried) if tried else "UNREACHED"
    with ThreadPoolExecutor(int(os.environ.get("JOBS", "3"))) as pool:
        for b, v in pool.map(one, todo): print(f"{b['n']} {b['file'][7:]}:{b['line']} {b['kind']} | {v} | {b['code']}", flush=True)
if __name__ == "__main__":
    a = sys.argv[1:]
    build(*a[1:]) if a[0] == "build" else run(a[1], int(a[2]), int(a[3]))
