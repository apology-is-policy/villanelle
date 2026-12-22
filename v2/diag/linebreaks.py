"""Break every line that a change adds to the queue's Rails sources and run the fixtures that import the file.
usage: linebreaks.py list REPO BASE HEAD OUT.json [FILE...]
       linebreaks.py run V2-DIR SCRATCH LIST.json SHARD SHARDS [NEW-FIXTURES.txt]      (env VN, JOBS)
A break that no longer elaborates is counted as invalid: it shows nothing. A break that no fixture shows is put to `vn2 check` on its file."""
import json, os, re, shutil, subprocess, sys, threading, time
from concurrent.futures import ThreadPoolExecutor
APP = "applications/beanstalkd/"
def git(repo, *a): return subprocess.run(["git", "-C", repo, *a], capture_output=True, text=True, check=True).stdout
def controls(lines):
    at = [None] * len(lines); cur = None
    for i, l in enumerate(lines):
        m = re.match(r"(?:pub )?(?:async )?control (\w+)", l)
        if m:
            j = i; head = l
            while j + 1 < len(lines) and not lines[j + 1].startswith("│ ") and lines[j + 1] != "╵": j += 1; head += "\n" + lines[j]
            cur = (m[1], [o for o, b in re.findall(r"[■│]\s+(\w+)(\s*\{)?", head) if not b])
        at[i] = cur
        if l == "╵": cur = None
    return at
def breaks_of(line, plain):
    """Each result is (kind, new line or None to drop the line)."""
    out = []; code = line
    body = re.sub(r"^[│┆║├└╞═ ]+", "", code)
    if not body or body.startswith(("┄", "pub ", "import", "struct", "variant", "control", "■ ")) and "→" not in body and not body.startswith("■ "): return out
    for m in re.finditer(r"→ ■ (\w+)(?=$| │)", code):
        for o in plain:
            if o != m[1]: out.append((f"{m[1]}->{o}", code[:m.start(1)] + o + code[m.end(1):])); break
    m = re.search(r"■ (\w+)$", body)
    if m and "→" not in body:
        for o in plain:
            if o != m[1]: out.append((f"end {m[1]}->{o}", code[:len(code) - len(m[1])] + o)); break
    if re.match(r"\? .* → (■|forward|↑|□)", body): out.append(("no guard", None))
    if re.match(r"Δ [\w.]+\(.*\): \w+ │ .*→ ■ [^│]*$", body): out.append(("no call", None))
    m = re.search(r"Δ [\w.]+\([^│]*\): \w+ → (■ [^│]*?) │ inconsistent → ■ [^│]*$", code)
    if m and "refresh(" in m[0]: out.append(("no refresh", code[:m.start()] + m[1]))
    for m in re.finditer(r"(refresh\(~q, |heads\.\w+\((?:~t, d|~q\.scheduler, q\.tubes), )(slot|i|d\.order\[at\])", code): out.append(("wrong slot", code[:m.start(2)] + "0" + code[m.end(2):]))
    if re.search(r" ← ", body) and body.count("→") == 0: out.append(("no assignment", None))
    if re.match(r"[\w.\[\]]+\.push\(", body): out.append(("no push", None))
    for a, b in ((" ≠ ", " = "), (" = ", " ≠ "), (" < ", " ≤ "), (" ≤ ", " < "), (" > ", " ≥ "), (" ≥ ", " > "), (" ∧ ", " ∨ "), (" ∨ ", " ∧ "), (" + 1", ""), (" - 1", ""), ("true", "false"), ("false", "true")):
        for m in re.finditer(re.escape(a), code):
            if a in ("true", "false") and re.match(r"\w", code[m.end():m.end() + 1] or " "): continue
            out.append((f"{a.strip()} -> {b.strip() or 'none'}", code[:m.start()] + b + code[m.end():]))
    for m in re.finditer(r"\[(slot|tube|i|w\.tube|p\.slot|target|current)\]", code): out.append(("first slot", code[:m.start()] + "[0]" + code[m.end():]))
    # Batch 590: an outcome with fields replaced by one without, another reply, another number, a dropped statement.
    for m in re.finditer(r"→ ■ (\w+) \{[^{}]*(?:\{[^{}]*\}[^{}]*)*\}(?=$| │)", code):
        if plain: out.append((f"{m[1]}->{plain[0]}", code[:m.start()] + "→ ■ " + plain[0] + code[m.end():]))
    for m in re.finditer(r"\breply\.status\.(\w+)(?! ?\{|\w)", code):
        o = "buried" if m[1] != "buried" else "touched"; out.append((f"reply {m[1]}->{o}", code[:m.start(1)] + o + code[m.end(1):]))
    for m in re.finditer(r"(?<![\w.\"])(\d+)(?![\w.\"])", code):
        if '"' not in code[:m.start()]: out.append((f"{m[1]}->{int(m[1]) + 1}", code[:m.start()] + str(int(m[1]) + 1) + code[m.end():]))
    if re.match(r"[\w.]+\([^│]*\)$", body): out.append(("no statement", None))
    if re.match(r"Δ [\w.]+\(.*\): \w+ │ .*→ (?!■)", body): out.append(("no call", None))
    for x, y in ((" and ", " or "), (" or ", " and "), ("not ", "")):
        for m in re.finditer(re.escape(x), code): out.append((f"{x.strip()} -> {y.strip() or 'none'}", code[:m.start()] + y + code[m.end():]))
    for m in re.finditer(r"\b(finish|stop|state)\.(\w+)(?! ?\{|\w|\()", code):
        o = {"finish": ("quit", "broken"), "stop": ("failed", "cancelled"), "state": ("ready", "buried")}[m[1]]; out.append((f"{m[2]}->other", code[:m.start(2)] + (o[0] if m[2] != o[0] else o[1]) + code[m.end(2):]))
    for m in re.finditer(r'"([^"]+)"', code): out.append(("text", code[:m.start(1)] + "x" + code[m.start(1):]))
    for m in re.finditer(r"\b(errors|lost|n) (\+\|) ", code): out.append(("no sum", code[:m.end(1)] + " +| 0 * " + code[m.end():]))
    seen, uniq = {code}, []
    for k, n in out:
        if n not in seen: seen.add(n); uniq.append((k, n))
    return uniq
def make(repo, base, head, out, only):
    diff = git(repo, "diff", "-U0", "-M", base, head, "--", "v2/" + APP + "*.rails"); f = None; res = []; cache = {}
    for l in diff.split("\n"):
        if l.startswith("+++ "): f = l[6:] if l != "+++ /dev/null" else None
        elif l.startswith("@@") and f:
            m = re.search(r"\+(\d+)(?:,(\d+))?", l); a, n = int(m[1]), int(m[2] or 1)
            name = os.path.basename(f)
            if only and name not in only: continue
            if f not in cache: t = git(repo, "show", f"{head}:{f}").split("\n"); cache[f] = (t, controls(t))
            t, at = cache[f]
            for i in range(a - 1, a - 1 + n):
                if at[i] is None: continue
                for k, new in breaks_of(t[i], at[i][1]): res.append(dict(file=name, line=i + 1, control=at[i][0], kind=k, old=t[i], new=new))
    json.dump(res, open(out, "w"), ensure_ascii=False, indent=0); print(len(res), "breaks in", len({r["file"] for r in res}), "files")
def imports(path, memo):
    path = os.path.normpath(path)
    if path in memo: return memo[path]
    memo[path] = s = {path}
    for m in re.finditer(r'^import "([^"]+)"', open(path).read(), re.M): s = s | imports(os.path.join(os.path.dirname(path), m[1]), memo)
    memo[path] = s; return s
def run(v2, work, listing, shard, shards, new):
    VN = os.environ["VN"]; v2 = os.path.abspath(v2); work = os.path.abspath(work); jobs = int(os.environ.get("JOBS", "4"))
    todo = [b for i, b in enumerate(json.load(open(listing))) if i % shards == shard]
    fix = sorted(f for f in os.listdir(f"{v2}/tests/beanstalkd") if f.endswith(".rails")); memo = {}
    if os.environ.get("ONLY"): fix = [f for f in fix if f[:-6] in os.environ["ONLY"].split()]
    uses = {f: {os.path.basename(p) for p in imports(f"{v2}/tests/beanstalkd/{f}", memo) if "/" + APP in p} for f in fix}
    fresh = set(open(new).read().split()) if new else set()
    need = [f for f in fix if any(b["file"] in uses[f] for b in todo)]
    def test(d, f):
        t = time.time()
        try: r = subprocess.run([VN, "test", f"tests/beanstalkd/{f}"], cwd=d, capture_output=True, text=True, timeout=240)
        except subprocess.TimeoutExpired: return "timeout", 240
        text = (r.stdout + r.stderr).strip().splitlines() or [""]; m = re.search(r"(\d+) runs, .* (\d+) failures", text[-1])
        if r.returncode == 0: return "", time.time() - t
        if m and int(m[1]): return f"{m[2]} of {m[1]} cases", time.time() - t
        return "INVALID " + text[0][:140], time.time() - t
    shutil.rmtree(work, ignore_errors=True); trees = []
    for k in range(jobs):
        d = f"{work}/{k}/v2"
        for p in ("applications/beanstalkd", "tests/beanstalkd", "library"): shutil.copytree(f"{v2}/{p}", f"{d}/{p}", ignore=shutil.ignore_patterns("*.c", "*.rs", "*.md"))
        for r, _, names in os.walk(f"{v2}/../experiments/collections_review"):
            for n in names:
                if n.endswith(".rails"): t = os.path.join(f"{work}/{k}", os.path.relpath(os.path.join(r, n), f"{v2}/..")); os.makedirs(os.path.dirname(t), exist_ok=True); shutil.copy(os.path.join(r, n), t)
        trees.append(d)
    free = list(trees); base = {}; lock = threading.Lock(); clean = f"{work}/clean/v2"; shutil.copytree(f"{work}/0", f"{work}/clean")
    def sound(f):
        """The fixture passes on the unchanged sources; asked once, when it first catches a break."""
        with lock:
            if f not in base: base[f] = test(clean, f)[0]
        assert not base[f], (f, base[f]); return True
    size = {f: os.path.getsize(f"{v2}/tests/beanstalkd/{f}") for f in fix}
    direct = {f: {os.path.basename(m) for m in re.findall(r'^import "([^"]+)"', open(f"{v2}/tests/beanstalkd/{f}").read(), re.M)} for f in fix}
    def one(b):
        d = free.pop(); p = f"{d}/{APP}{b['file']}"; s = open(p).read(); t = s.split("\n"); assert t[b["line"] - 1] == b["old"]
        t[b["line"] - 1:b["line"]] = [] if b["new"] is None else [b["new"]]; open(p, "w").write("\n".join(t)); got = ""
        try:
            for f in sorted((f for f in need if b["file"] in uses[f]), key=lambda f: (b["file"] not in direct[f], f[:-6] not in fresh, size[f])):
                got, _ = test(d, f)
                if got and sound(f): got = got if got.startswith("INVALID") else f"{f[:-6]}: {got}"; break
            if not got and subprocess.run([VN, "check", APP + b["file"]], cwd=d, capture_output=True, text=True, timeout=240).returncode: got = "REFUSED"
        finally: open(p, "w").write(s); free.append(d)
        return b, got
    alive = invalid = refused = 0
    with ThreadPoolExecutor(jobs) as p:
        for b, got in p.map(one, todo):
            if os.environ.get("SHOW"): print(f"{b['file']}:{b['line']} [{b['kind']}] {got or 'survives'}", flush=True)
            if not got: alive += 1; print(f"SURVIVES {b['file']}:{b['line']} {b['control']} [{b['kind']}] {b['old'].strip()}", flush=True)
            elif got.startswith("INVALID"): invalid += 1
            elif got == "REFUSED": refused += 1; print(f"REFUSED {b['file']}:{b['line']} {b['control']} [{b['kind']}] {b['old'].strip()}", flush=True)
    print(f"{len(todo)} breaks: {len(todo) - alive - invalid - refused} fail a case, {refused} are refused by the checker, {invalid} do not elaborate, {alive} survive")
if sys.argv[1] == "list": make(*sys.argv[2:6], sys.argv[6:])
else: run(sys.argv[2], sys.argv[3], sys.argv[4], int(sys.argv[5]), int(sys.argv[6]), sys.argv[7] if len(sys.argv) > 7 else None)
