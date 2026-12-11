#!/usr/bin/env python3
"""Validate complete random-descending profile archives and print one JSON report."""

import argparse
import csv
import hashlib
import json
from collections import Counter
from pathlib import Path
import re
from statistics import median, quantiles


GROUPS = {
    "full": ("full_rails", "full_directed", "full_rust_adjacent", "full_rust_block",
             "full_rust_std", "full_rails_duplicate"),
    "prep": ("prep_rails", "prep_directed", "prep_rust_adjacent", "prep_rust_block"),
    "merge": ("merge_rails", "merge_directed", "merge_rust_adjacent", "merge_rust_block"),
    "schedule": ("schedule_rails", "schedule_rust"),
}
COUNTER_COLUMNS = ("comparisons", "rows_written", "scratch_rows", "stack_peak", "pushes",
                   "pops", "allocations", "requested_bytes", "peak_live_bytes", "frees")
COLUMNS = ("n", "pattern", "descending", "round", "implementation", "batch", "ns", *COUNTER_COLUMNS)
COUNTERS = {"scan": 315, "reverse_writes": 138, "entries": 3781, "insert_compares": 36020,
            "predecessors": 32555, "blocks": 3479, "merge_compares": 28434,
            "merge_writes": 42897, "total_compares": 64769}
TERMINAL = ("matched 128 run outputs, 127 active merge inputs, 32768 rank+owner records "
            "in all eight stage replays and both scheduler traces")
FROZEN = {"ordinary.ll": "01bf59b72adc7b51c4205c7bf68135b5191726f2eba510bce07edb67052d3fa6",
          "module.h": "79bf64fd4ff678eff11144198975e4d6e4db10114189f5e229c6fb647309681d"}
# In this generated RANDOM_PROFILE driver the first and sixth entries of sorts[]
# are both vn2_call_arrange. The archived driver.c digest binds that source
# check to the timed run; symbol tables alone do not show table initializers.
DRIVER = "8f32417b6e28ea17fa1de27b95223dffdc0347c846a2675c960b33d357663a31"
SORT = "vn2_call_arrange"
SYMBOLS = (SORT, "directed_" + SORT, "trace_" + SORT, "scheduler_" + SORT, "rust_powersort",
           "block_powersort", "rust_standard", "rust_schedule", "rust_merge", "block_merge",
           "rust_prepare", "block_prepare", "sorts")
ROUNDS = 36


def require(condition, message):
    if not condition:
        raise ValueError(message)


def digest(path):
    return hashlib.sha256(path.read_bytes()).hexdigest()


def hashes(path):
    result = {}
    for line in path.read_text().splitlines():
        match = re.fullmatch(r"([0-9a-f]{64})  (\S+)", line)
        require(match, f"{path}: malformed SHA-256 record")
        value, name = match.groups()
        require(name not in result, f"{path}: duplicate {name}")
        result[name] = value
    return result


def merges(first, end):
    if end - first == 32:
        return
    middle = (first + end) // 2
    yield from merges(first, middle)
    yield from merges(middle, end)
    yield first, middle, end


def check_trace(path):
    spans = list(merges(0, 4096))
    expected = [f"merge,{i},{a},{b},{c}" for i, (a, b, c) in enumerate(spans)]
    expected += ["counters," + ",".join(f"{key}={value}" for key, value in COUNTERS.items()), TERMINAL]
    actual = path.read_text().splitlines()
    require(len(actual) == len(expected), f"{path}: expected {len(expected)} trace lines")
    for line, (got, want) in enumerate(zip(actual, expected), 1):
        require(got == want, f"{path}:{line}: expected {want!r}, got {got!r}")


def read_csv(path):
    with path.open(newline="") as handle:
        reader = csv.DictReader(handle)
        require(tuple(reader.fieldnames or ()) == COLUMNS, f"{path}: unexpected CSV header")
        rows = list(reader)
    warm = ["trace", *GROUPS["prep"], *GROUPS["merge"], *GROUPS["schedule"]]
    expected_count = len(warm) + ROUNDS * sum(map(len, GROUPS.values()))
    require(len(rows) == expected_count, f"{path}: expected {expected_count} rows, found {len(rows)}")
    for i, row in enumerate(rows, 2):
        require(None not in row and None not in row.values(), f"{path}:{i}: incomplete or extra field")
        require((row["n"], row["pattern"], row["descending"]) == ("4096", "random", "1"),
                f"{path}:{i}: wrong workload")
        require(int(row["ns"]) > 0, f"{path}:{i}: nonpositive time")
        require(all(row[key] == "0" for key in COUNTER_COLUMNS), f"{path}:{i}: unexpected timed counter")
    for row, name in zip(rows, warm):
        batch = "1" if name in ("trace", *GROUPS["schedule"]) else "4"
        require((row["round"], row["implementation"], row["batch"]) == ("0", name, batch),
                f"{path}: wrong warm/control row for {name}")
    start = len(warm)
    observations = {}
    for group, methods in GROUPS.items():
        size = len(methods)
        observations.update({name: [] for name in methods})
        slots, predecessors = Counter(), Counter()
        for number in range(1, ROUNDS + 1):
            block = rows[start:start + size]
            start += size
            require(all(row["round"] == str(number) and row["batch"] == "4" for row in block),
                    f"{path}: {group} round {number}: missing rows or incorrect batch")
            order = [row["implementation"] for row in block]
            require(set(order) == set(methods), f"{path}: {group} round {number}: wrong methods {order}")
            for i, (name, row) in enumerate(zip(order, block)):
                slots[name, i] += 1
                observations[name].append(int(row["ns"]) / 4)
            predecessors.update(zip(order, order[1:]))
        frequency = ROUNDS // size
        for name in methods:
            require(all(slots[name, i] == frequency for i in range(size)),
                    f"{path}: {group}: slot imbalance for {name}")
            require(all(predecessors[prior, name] == frequency for prior in methods if prior != name),
                    f"{path}: {group}: predecessor imbalance for {name}")
    return observations


def summary(values):
    quartiles = quantiles(values, n=4, method="inclusive")
    return [round(quartiles[0], 4), round(median(values), 4), round(quartiles[2], 4)]


def ratios(observations, pairs):
    result = {}
    for left, right in pairs:
        a, b = observations[left], observations[right]
        paired = [x / y for x, y in zip(a, b, strict=True)]
        result[f"{left}/{right}"] = {"paired": summary(paired), "ratio_of_medians": round(median(a) / median(b), 4)}
    return result


def symbols(path):
    names = set(SYMBOLS)
    result = {}
    for line in path.read_text().splitlines():
        fields = line.split()
        if len(fields) == 4 and fields[3] in names:
            address, length, kind, name = fields
            require(name not in result and int(address, 16) and int(length, 16), f"{path}: invalid symbol {name}")
            require(kind.lower() == ("d" if name == "sorts" else "t"), f"{path}: wrong symbol kind {name}")
            result[name] = int(address, 16)
    require(set(result) == names, f"{path}: missing {sorted(names - result.keys())}")
    return result


def matched_pairs():
    for group in ("full", "prep", "merge"):
        yield f"{group}_rails", f"{group}_rust_adjacent"
        yield f"{group}_directed", f"{group}_rust_block"
    yield "schedule_rails", "schedule_rust"


def evidence(directory):
    recorded = hashes(directory / "sha256.txt")
    require(hashes(directory / "frozen-inputs.sha256") == FROZEN and
            all(recorded.get(name) == sha for name, sha in FROZEN.items()),
            f"{directory}: frozen input hashes differ")
    objects = ("ordinary", "directed", "trace", "scheduler", "block", "driver")
    size_text = (directory / "sizes.txt").read_text()
    for obj in objects:
        require(f"{obj}.o" in recorded and f"{obj}.o  :" in size_text and
                (directory / f"{obj}.symbols").stat().st_size > 0, f"{directory}: missing object evidence for {obj}")
    env = (directory / "environment.txt").read_text()
    fields = {}
    for key, pattern in {"cpu": r"^Model name:\s+(.+)$", "logical_cpu": r"^Pinned logical CPU:\s+(\d+)$",
                         "clang": r"^(.*clang version .+)$", "rustc": r"^(rustc [^\n]+)$"}.items():
        match = re.search(pattern, env, flags=re.MULTILINE)
        require(match, f"{directory}: missing environment {key}")
        fields[key] = match[1]
    require(recorded.get("driver.c") == DRIVER, f"{directory}: timing driver differs from the checked duplicate control")
    fields["driver_sha256"] = DRIVER
    return recorded, fields


def host(directory):
    recorded, env = evidence(directory)
    layouts = {}
    for label in ("a", "b"):
        prefix = f"layout-{label}"
        paths = {ext: directory / f"{prefix}.{ext}" for ext in ("csv", "trace", "symbols")}
        check_trace(paths["trace"])
        values = read_csv(paths["csv"])
        for extension in ("trace", "csv"):
            path = paths[extension]
            require(digest(path) == recorded.get(path.name), f"{path}: SHA-256 mismatch")
        addresses = symbols(paths["symbols"])
        layouts[label] = {"ns_per_sort": {key: summary(series) for key, series in values.items()},
                          "matched": ratios(values, matched_pairs()),
                          "std": ratios(values, [(x, "full_rust_std") for x in ("full_rails", "full_directed")]),
                          "same_function": ratios(values, [("full_rails_duplicate", "full_rails")]),
                          "addresses_hex": {key: hex(value) for key, value in addresses.items()}}
    relative = []
    for layout in layouts.values():
        addrs = layout["addresses_hex"]
        relative.append(int(addrs[SORT], 16) < int(addrs["directed_" + SORT], 16))
    require(relative == [True, False], f"{directory}: native modules are not in the two claimed link orders")
    return {"directory": str(directory), "environment": env, "layouts": layouts}


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("directories", type=Path, nargs="+", help="extracted host archives containing both layouts")
    args = parser.parse_args()
    try:
        hosts = [host(directory) for directory in args.directories]
    except (OSError, KeyError, ValueError, csv.Error) as error:
        parser.exit(1, f"profile verification failed: {error}\n")
    print(json.dumps({"quartiles": ["p25", "median", "p75"], "rounds": ROUNDS, "batch": 4,
                      "within_round_slot_and_predecessor_count": {k: ROUNDS // len(v) for k, v in GROUPS.items()},
                      "counters": COUNTERS, "merge_triples": 127, "hosts": hosts}, separators=(",", ":")))


if __name__ == "__main__":
    main()
