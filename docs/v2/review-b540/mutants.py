#!/usr/bin/env python3
"""Mutation sample of the port's Rails sources against the fixtures that the suites run.

usage: mutants.py COPY_V2 VN2 OUT.jsonl SEED COUNT

COPY_V2  a scratch copy of the crate directory (applications, library, tests),
         with `experiments/collections_review/tube_names` beside it
VN2      a release vn2 built from the same revision
Every mutant changes one token or deletes one assignment in a module that
server.rails links. Per mutant: `vn2 check server.rails`; where the checker
accepts, `vn2 test` on every fixture of `tests/beanstalkd` that imports the
changed module, directly or not. Those are the runs that the suites
`v2/tests/beanstalkd_*.rs` hold in the oracle; a mutant that survives them
still has to pass the suites themselves, which also drive the executable.
The file is restored after each mutant.
"""
import json, os, random, re, subprocess, sys, time

copy, vn2, out, seed, count = sys.argv[1:6]
seed, count = int(seed), int(count)
root = os.path.join(copy, "applications/beanstalkd")

def closure(start):
    seen = set()
    def walk(p):
        p = os.path.normpath(p)
        if p in seen:
            return
        seen.add(p)
        for line in open(p, encoding="utf-8"):
            m = re.match(r'\s*(?:pub\s+)?import "([^"]+)"', line)
            if m:
                walk(os.path.join(os.path.dirname(p), m.group(1)))
    walk(start)
    return seen

def linked():
    return sorted(s for s in closure(os.path.join(root, "server.rails")) if s.startswith(root))

fixtures = os.path.join(copy, "tests/beanstalkd")
users = {}
for name in sorted(os.listdir(fixtures)):
    if name.endswith(".rails"):
        for module in closure(os.path.join(fixtures, name)):
            users.setdefault(module, []).append(os.path.join("tests/beanstalkd", name))

SWAPS = {" < ": " ≤ ", " ≤ ": " < ", " > ": " ≥ ", " ≥ ": " > ", " = ": " ≠ ", " ≠ ": " = ",
         " ∧ ": " ∨ ", " ∨ ": " ∧ ", " + ": " - ", " - ": " + ", " +% ": " -% ", " -% ": " +% "}
LIT = re.compile(r"(?<![\w.])\d+(?![\w.])")
ASSIGN = re.compile(r"^[│┆ ]*~?[\w.\[\] +\-]+ ← .*$")

def sites(path):
    found = []
    lines = open(path, encoding="utf-8").read().split("\n")
    for n, line in enumerate(lines):
        body = line.lstrip("│┆ ")
        if not body or body.startswith("┄") or body.startswith("import") or body.startswith("pub import"):
            continue
        for old, new in SWAPS.items():
            start = 0
            while True:
                at = line.find(old, start)
                if at < 0:
                    break
                found.append((n, "swap", line[:at] + new + line[at + len(old):]))
                start = at + 1
        for m in LIT.finditer(line):
            value = int(m.group())
            found.append((n, "literal", line[:m.start()] + str(value + 1) + line[m.end():]))
            if value > 0:
                found.append((n, "literal", line[:m.start()] + str(value - 1) + line[m.end():]))
        if ASSIGN.match(line) and "?" not in line and "→" not in line:
            found.append((n, "delete", None))
    return lines, found

every = []
texts = {}
for path in linked():
    lines, found = sites(path)
    texts[path] = lines
    every += [(path, n, kind, new) for n, kind, new in found]
rng = random.Random(seed)
rng.shuffle(every)
chosen, used = [], set()
for site in every:
    if (site[0], site[1]) in used:
        continue
    used.add((site[0], site[1]))
    chosen.append(site)
    if len(chosen) == count:
        break
print(f"{len(every)} sites in {len(texts)} modules; {len(chosen)} drawn with seed {seed}", flush=True)

with open(out, "a") as log:
    for i, (path, n, kind, new) in enumerate(chosen):
        original = "\n".join(texts[path])
        lines = list(texts[path])
        old = lines[n]
        if new is None:
            del lines[n]
        else:
            lines[n] = new
        open(path, "w", encoding="utf-8").write("\n".join(lines))
        record = {"i": i, "file": os.path.relpath(path, root), "line": n + 1, "kind": kind,
                  "old": old, "new": new}
        t = time.time()
        try:
            check = subprocess.run([vn2, "check", "applications/beanstalkd/server.rails"], cwd=copy,
                                   capture_output=True, text=True, timeout=600)
            if check.returncode != 0:
                record["verdict"] = "rejected"
                record["why"] = (check.stdout + check.stderr).strip().split("\n")[0][:300]
            else:
                record["verdict"] = "survived"
                files = users.get(os.path.normpath(path), [])
                record["fixtures"] = len(files)
                chunks = [files[k::6] for k in range(6) if files[k::6]]
                jobs = [subprocess.Popen([vn2, "test", *chunk], cwd=copy, stdout=subprocess.PIPE,
                                         stderr=subprocess.STDOUT, text=True) for chunk in chunks]
                failing = []
                for job in jobs:
                    text = job.communicate()[0]
                    if job.returncode != 0:
                        failing += [l for l in text.split("\n") if l.startswith("tests/")]
                if failing:
                    record["verdict"] = "killed"
                    record["failed"] = len(failing)
                    record["first"] = failing[0][:300]
        finally:
            open(path, "w", encoding="utf-8").write(original)
        record["seconds"] = round(time.time() - t, 1)
        log.write(json.dumps(record, ensure_ascii=False) + "\n")
        log.flush()
        print(i, record["file"], record["line"], kind, record["verdict"], record.get("fixtures", ""), record["seconds"], flush=True)
