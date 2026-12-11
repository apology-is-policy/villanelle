#!/usr/bin/env python3
"""Check both layouts of each frozen merge-direction control and emit JSON."""

import argparse
import csv
import json
from pathlib import Path
import re
import sys

sys.dont_write_bytecode = True
import verify


DRIVER = "5f3cff10933c908118c27a09c5170b1f0a9672ff24bdfa213c59cb1eff6b0e19"
PATTERNS = ("sorted", "reverse", "equal", "duplicates", "random", "runs")
# Independent replay of natural-run detection, minrun-32 insertion and the
# shorter-run merge over the six deterministic rank streams, each in both orders.
COMPARISONS = ((256, 256), (256, 256), (256, 256), (2814, 2813), (62900, 64769), (1332, 1632))
GROUPS = {kind: tuple(kind + "_" + name for name in
                      ("rails", "directed", "ordinary_rule", "directed_rule", "rust_adjacent", "rust_block"))
          for kind in ("full", "merge")}
SLOTS = (0, 1, 5, 2, 4, 3)


def trace(path):
    expected = [f"merge,{i},{a},{b},{c}" for i, (a, b, c) in enumerate(verify.merges(0, 4096))]
    expected += ["counters," + ",".join(f"{key}={value}" for key, value in verify.COUNTERS.items()), verify.TERMINAL]
    for pat, counts in enumerate(COMPARISONS):
        n = 4096 if pat == 4 else 257
        expected.extend(f"ordered_pairs,{n},{pat},{down},{count}" for down, count in enumerate(counts))
    actual = path.read_text().splitlines()
    verify.require(len(actual) == len(expected), f"{path}: expected {len(expected)} lines, found {len(actual)}")
    for i, (seen, want) in enumerate(zip(actual, expected), 1):
        verify.require(seen == want, f"{path}:{i}: expected {want!r}, found {seen!r}")


def schedule():
    for name in ("trace", *verify.GROUPS["prep"], *verify.GROUPS["merge"], *verify.GROUPS["schedule"]):
        batch = 1 if name == "trace" or name in verify.GROUPS["schedule"] else 4
        yield 4096, "random", 1, 0, name, batch
    for pat in PATTERNS:
        for down in (0, 1):
            for name in ("audit_original", "audit_both"):
                yield 4096 if pat == "random" else 257, pat, down, 0, name, 1
    for names in GROUPS.values():
        for turn in range(verify.ROUNDS):
            for offset in SLOTS:
                yield 4096, "random", 1, turn + 1, names[(turn + offset) % len(names)], 4


def timings(path):
    fields = ("n", "pattern", "descending", "round", "implementation", "batch")
    series = {method: [] for group in GROUPS.values() for method in group}
    with path.open(newline="") as handle:
        reader = csv.DictReader(handle)
        verify.require(tuple(reader.fieldnames or ()) == verify.COLUMNS, f"{path}: unknown header")
        for i, expected in enumerate(schedule(), 2):
            row = next(reader, None)
            verify.require(row is not None, f"{path}:{i}: missing {expected}")
            verify.require(None not in row and None not in row.values(), f"{path}:{i}: wrong field count")
            verify.require(tuple(row[key] for key in fields) == tuple(map(str, expected)), f"{path}:{i}: expected {expected}")
            verify.require(int(row["ns"]) > 0 and all(row[k] == "0" for k in verify.COUNTER_COLUMNS),
                           f"{path}:{i}: invalid time or unexpected timed observations")
            if expected[3] > 0:
                series[row["implementation"]].append(int(row["ns"]) / expected[5])
        verify.require(next(reader, None) is None, f"{path}: surplus measurements")
    return series


def addresses(path):
    names = {prefix + verify.SORT for prefix in ("", "directed_", "ordinaryrule_", "directedrule_",
                                                  "auditordinary_", "auditdirected_")}
    names.update(("rust_powersort", "block_powersort", "rust_merge", "block_merge", "merge_rule_ordinary",
                  "merge_rule_directed", "audit_pair"))
    found = {}
    for name, addr, size in ((m[3], m[1], m[2]) for m in re.finditer(
            r"^([0-9a-f]+) ([0-9a-f]+) [tT] (\S+)$", path.read_text(), re.MULTILINE)):
        if name in names:
            verify.require(name not in found and int(addr, 16) and int(size, 16), f"{path}: invalid {name}")
            found[name] = int(addr, 16)
    verify.require(names == found.keys(), f"{path}: missing {names - found.keys()}")
    return found


def host(directory):
    manifest = verify.hashes(directory / "sha256.txt")
    verify.require(verify.hashes(directory / "frozen-inputs.sha256") == verify.FROZEN and
                   all(manifest.get(name) == sha for name, sha in verify.FROZEN.items()),
                   f"{directory}: frozen inputs changed")
    verify.require(manifest.get("driver.c") == DRIVER, f"{directory}: owner-pair and timing driver changed")
    environment = (directory / "environment.txt").read_text()
    metadata = {}
    for name, pattern in (("cpu", r"^Model name:\s+(.+)$"), ("clang", r"^(.*clang version .+)$"),
                          ("rustc", r"^(rustc .+)$"), ("logical_cpu", r"^Pinned logical CPU:\s+(\d+)$")):
        match = re.search(pattern, environment, flags=re.MULTILINE)
        verify.require(match, f"{directory}: missing environment {name}")
        metadata[name] = match[1]
    layouts = {}
    for label in ("a", "b"):
        prefix = f"layout-{label}"
        obs = timings(directory / (prefix + ".csv"))
        trace(directory / (prefix + ".trace"))
        for ext in ("csv", "trace"):
            path = directory / (prefix + "." + ext)
            verify.require(verify.digest(path) == manifest.get(path.name), f"{path}: hash mismatch")
        addr = addresses(directory / (prefix + ".symbols"))
        verify.require((addr[verify.SORT] < addr["directed_" + verify.SORT]) == (label == "a"),
                       f"{directory}: claimed source placement differs in {label}")
        changes = [(g + "_" + candidate, g + "_" + baseline) for g in GROUPS for candidate, baseline in
                   (("ordinary_rule", "rails"), ("directed_rule", "directed"))]
        matched = [(g + "_" + candidate, g + "_" + rust) for g in GROUPS for candidate, rust in
                   (("rails", "rust_adjacent"), ("ordinary_rule", "rust_adjacent"),
                    ("directed", "rust_block"), ("directed_rule", "rust_block"))]
        layouts[label] = {"ns_per_sort": {key: verify.summary(values) for key, values in obs.items()},
                          "rule_over_own_baseline": verify.ratios(obs, changes),
                          "matched_rust": verify.ratios(obs, matched),
                          "addresses_hex": {name: hex(a) for name, a in addr.items()}}
    return {"directory": str(directory), "environment": metadata, "layouts": layouts}


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("directories", type=Path, nargs="+")
    args = parser.parse_args()
    try:
        hosts = [host(directory) for directory in args.directories]
    except (OSError, KeyError, ValueError, csv.Error) as error:
        parser.exit(1, f"merge-direction verification failed: {error}\n")
    print(json.dumps({"ordered_pair_counts_by_direction": dict(zip(PATTERNS, COMPARISONS)),
                      "driver_sha256": DRIVER, "quartiles": ["p25", "median", "p75"],
                      "rounds": verify.ROUNDS, "batch": 4, "hosts": hosts}, separators=(",", ":")))


if __name__ == "__main__":
    main()
