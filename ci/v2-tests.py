"""Run one part of the tests of the v2 crate, so that several machines can share them.

usage: python3 -B ci/v2-tests.py PART PARTS        (from the repository root)
       python3 -B ci/v2-tests.py --plan PARTS      print the parts without running a test

Every test target of the crate belongs to one part, the unit tests of the library and of the binary and
the tests in its documentation among them. A target in SLICES is cut into that many slices, each a target of its own: slice i takes the
tests i, i + n, i + 2n and so on of its sorted list. Each test is therefore in exactly one part,
whatever the table of times says. The times only balance the parts; a target that the table does not
name counts as SHORT. The last line of a part gives its counts.
"""
import json
import os
import re
import subprocess
import sys

# Seconds on a hosted Linux runner without optimisation, 22 December 2026.
TIMES = {
    "beanstalkd_jobs": 2135, "beanstalkd_transport": 1166, "generated_firsts": 322, "generated_promises": 178,
    "beanstalkd_socket": 169, "beanstalkd_log": 143, "harness": 112, "beanstalkd_server": 109, "backend_slice4": 100,
    "audit": 66, "checker": 63, "library_heap": 55, "library_float_order": 52, "lib": 49, "beanstalkd_wire": 44,
    "library_stable_sort": 43, "surface": 36, "generated_cells": 34, "backend_slice2": 31, "as_text": 28,
    "promises_native": 28, "generated_rails_walks": 26, "corpus": 19, "library_certificates": 18,
    "library_traversal": 16, "generics": 14, "library_consuming_merge": 10, "generated_policies": 40,
}
SLICES = {"beanstalkd_jobs": 8, "beanstalkd_transport": 5, "generated_firsts": 2}
SHORT = 4


def targets():
    text = subprocess.run(["cargo", "metadata", "--locked", "--no-deps", "--format-version=1"], cwd="v2", capture_output=True, text=True, check=True).stdout
    package, = [p for p in json.loads(text)["packages"] if p["name"] == "villanelle-v2"]
    found = []
    for t in package["targets"]:
        if t["kind"] == ["test"]:
            found.append((t["name"], ["--test", t["name"]]))
        elif t["kind"] == ["bin"]:
            found.append(("bin " + t["name"], ["--bin", t["name"]]))
        elif t["kind"] == ["lib"]:
            found += [("lib", ["--lib"]), ("doc", ["--doc"])]
        else:
            sys.exit(f"a target of a kind that this script does not know: {t['name']} {t['kind']}")
    return dict(found)


def plan(names, parts):
    """The slices, longest first, each on the part with the least to do."""
    pieces = [(TIMES.get(n, SHORT) / SLICES.get(n, 1), n, i) for n in names for i in range(SLICES.get(n, 1))]
    load, share = [0.0] * parts, [[] for _ in range(parts)]
    for cost, name, i in sorted(pieces, key=lambda p: (-p[0], p[1], p[2])):
        at = load.index(min(load))
        load[at] += cost
        share[at].append((name, i))
    return share, load


def main():
    options = targets()
    if sys.argv[1] == "--plan":
        for mine, cost in zip(*plan(options, int(sys.argv[2]))):
            print(round(cost), " ".join(f"{n}/{i}" if n in SLICES else n for n, i in mine))
        return
    part, parts = int(sys.argv[1]), int(sys.argv[2])
    mine = plan(options, parts)[0][part]
    chosen = sorted({n for n, _ in mine} - {"doc"})
    build = subprocess.run(["cargo", "test", "--locked", "--no-run", "--message-format=json-render-diagnostics", *(o for n in chosen for o in options[n])], cwd="v2", stdout=subprocess.PIPE, text=True)
    if build.returncode:
        sys.exit(build.returncode)
    programs = {}
    for line in build.stdout.splitlines():
        m = json.loads(line)
        if m.get("executable") and m["profile"]["test"]:
            kind, name = m["target"]["kind"][0], m["target"]["name"]
            programs["lib" if kind == "lib" else f"bin {name}" if kind == "bin" else name] = m["executable"]
    # Cargo gives a test program the manifest directory and the paths of the binaries at build time.
    passed, failed, held = 0, [], 0
    for name, i in sorted(mine):
        command = ["cargo", "test", "--locked", "--doc"] if name == "doc" else [programs[name]]
        if name in SLICES:
            listed = subprocess.run([programs[name], "--list", "--format", "terse"], cwd="v2", capture_output=True, text=True, check=True).stdout
            tests = sorted(l[: -len(": test")] for l in listed.splitlines() if l.endswith(": test"))
            taken = tests[i :: SLICES[name]]
            held += len(taken)
            if not taken:
                continue
            command += ["--exact", *taken]
            print(f"== {name}, slice {i} of {SLICES[name]}: {len(taken)} of {len(tests)} tests", flush=True)
        else:
            print(f"== {name}", flush=True)
        run = subprocess.run(command, cwd="v2", stdout=subprocess.PIPE, text=True, env=dict(os.environ, CARGO_MANIFEST_DIR=os.path.abspath("v2")))
        print(run.stdout, flush=True)
        result = re.findall(r"^test result: \w+\. (\d+) passed; (\d+) failed; (\d+) ignored", run.stdout, re.M)
        if run.returncode or len(result) != 1 or result[0][1:] != ("0", "0") or name in SLICES and int(result[0][0]) != len(taken):
            failed.append(f"{name}/{i}")
        passed += sum(int(r[0]) for r in result)
    print(f"part {part} of {parts}: {passed} tests passed in {len(mine)} targets or slices; failed: {' '.join(failed) or 'none'}")
    sys.exit(bool(failed))


if __name__ == "__main__":
    main()
