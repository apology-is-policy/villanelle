#!/usr/bin/env python3
"""Put the mutants that survived the fixtures through test binaries of the suites.

usage: survivors.py COPY_V2 RESULTS.jsonl OUT.jsonl INDEXES BINARY...

INDEXES is a comma-separated list of mutant numbers from RESULTS.jsonl, or
`all` for every survivor. With `+` between numbers (`13+44+55`) the mutants are
applied together and the binaries run once. Each binary runs with COPY_V2 as
its working directory; the first that fails kills the mutant.
"""
import json, os, re, subprocess, sys, time

copy, results, out, which = sys.argv[1:5]
bins = sys.argv[5:]
root = os.path.join(copy, "applications/beanstalkd")
rows = {r["i"]: r for r in map(json.loads, open(results))}
if which == "all":
    groups = [[i] for i, r in rows.items() if r["verdict"] == "survived"]
else:
    groups = [[int(n) for n in part.split("+")] for part in which.split(",")]
with open(out, "a") as log:
    for group in groups:
        saved = {}
        for i in group:
            r = rows[i]
            path = os.path.join(root, r["file"])
            text = open(path, encoding="utf-8").read()
            saved.setdefault(path, text)
            lines = text.split("\n")
            assert lines[r["line"] - 1] == r["old"], (i, lines[r["line"] - 1])
            if r["new"] is None:
                del lines[r["line"] - 1]
            else:
                lines[r["line"] - 1] = r["new"]
            open(path, "w", encoding="utf-8").write("\n".join(lines))
        record = {"mutants": group, "verdict": "survived", "ran": []}
        t = time.time()
        try:
            for b in bins:
                name = os.path.basename(b).split("-")[0]
                run = subprocess.run([b], cwd=copy, capture_output=True, text=True)
                record["ran"].append(name)
                if run.returncode != 0:
                    failed = re.findall(r"^test (\S+) \.\.\. FAILED", run.stdout, re.M)
                    record.update(verdict="killed", by=name, failed=len(failed), first=failed[:3])
                    break
        finally:
            for path, text in saved.items():
                open(path, "w", encoding="utf-8").write(text)
        record["seconds"] = round(time.time() - t, 1)
        log.write(json.dumps(record) + "\n")
        log.flush()
        print(record, flush=True)
