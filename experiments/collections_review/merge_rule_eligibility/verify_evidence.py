"""Verify an extracted merge-receiver archive and print complete-sort timing medians."""
import argparse
import csv
import hashlib
import re
import sys
from collections import Counter, defaultdict
from pathlib import Path
from statistics import median


MATCHED = ("ordinary", "local_copy", "split", "rust_adjacent")
TIMED = (*MATCHED, "rust_std", "ordinary_duplicate")
CASES = ((4096, "random", 1), (4096, "random", 0), (31, "reverse", 0))
COUNTERS = ("comparisons", "rows_written", "scratch_rows", "stack_peak", "pushes",
            "pops", "allocations", "requested_bytes", "peak_live_bytes", "frees")
# Frozen observations of the matched algorithms and of Rust's separately counted
# sort. Instrumentation has no access to the latter's row or stack operations.
COUNTED = {
    CASES[0]: ((64769, 108145, 2048, 7, 127, 127, 3, 65728, 65664, 2), 53113),
    CASES[1]: ((62900, 104357, 2048, 7, 127, 127, 3, 65728, 65664, 2), 52940),
    CASES[2]: ((30, 30, 0, 0, 0, 0, 0, 0, 0, 0), 30),
    (257, "duplicates", 1): ((2813, 4772, 128, 4, 8, 8, 2, 4160, 4160, 2), 1485),
    (257, "duplicates", 0): ((2814, 4787, 128, 4, 8, 8, 2, 4160, 4160, 2), 1573),
}
HOSTS = ("epyc9v45", "epyc9v74-first", "epyc9v74-second", "epyc9v74-third")


def require(ok, message):
    if not ok:
        raise ValueError(str(message))


def digest(path):
    return hashlib.sha256(path.read_bytes()).hexdigest()


def hashes(path):
    result = {}
    for line in path.read_text().splitlines():
        match = re.fullmatch(r"([0-9a-f]{64}) [ *](.+)", line)
        require(match, f"{path}: invalid hash record {line!r}")
        sha, name = match.groups()
        name = str(Path(name))
        require(name not in result, f"{path}: duplicate {name}")
        result[name] = sha
    return result


def verify_files(root, filename, names):
    records = hashes(root / filename)
    require(set(records) == names, f"{filename}: missing or extra {set(records) ^ names}")
    for name in names:
        require(digest(root / name) == records[name], f"{filename}: changed {name}")
    return records


def qualification(directory):
    modules = {f"{mode}-{source}-{width}.ll"
               for mode in ("base", "original", "copy", "split")
               for source in ("consumer", "profile") for width in (32, 64)}
    headers = {f"{source}-{width}.h" for source in ("consumer", "profile") for width in (32, 64)}
    records = verify_files(directory, "modules.sha256", modules | headers | {"module.h"})
    for width in (32, 64):
        for source in ("consumer", "profile"):
            names = [f"{mode}-{source}-{width}.ll" for mode in ("base", "original", "copy", "split")]
            require(records[names[0]] == records[names[1]] and len({records[n] for n in names}) == 3,
                    f"unexpected module identities: {names}")
        # Independently reconstruct the allocation and observer events. Both
        # legalization paths and every fallback are replayed in both directions.
        stride = 24 if width == 32 else 32
        want = []
        for method in ("ordered", "observed", "forwarded", "escaping", "two_field"):
            for down in (0, 1):
                for left, right, slack in ((3, 4, 0), (4, 3, 1), (0, 4, 0), (4, 0, 0), (0, 0, 0)):
                    pairs = []
                    events = []
                    if left and right:
                        events = ([f"R{7 * stride}"] if not slack else []) + ["F0", f"M{3 * stride}"]
                        if method in ("observed", "forwarded"):
                            pairs = [3, 13, 14, 24] if left == 3 else [36, 26, 25, 24, 14, 4]
                        events += [f"C{pair}" for pair in pairs] + ["F0"]
                    allocations = sum(e[0] in "MR" for e in events)
                    line = f"{method} {left} {right} {down} {slack} {len(pairs)} {allocations}"
                    if events:
                        line += " " + ",".join(events) + ","
                    want.append(line)
        want.append("matched 3 binaries on 50 owner-checked cases and 4 allocator refusal prefixes each")
        for opt in ("O0", "O2"):
            file = directory / f"witness-{width}-{opt}.txt"
            require([line.rstrip() for line in file.read_text().splitlines()] == want, file)
    require((directory / "observer.txt").read_text().strip() ==
            "The external observer rejected a substituted receiver address at its first comparison.",
            "observer counterexample missing")
    require((directory / "profile-scripts.txt").read_text().strip() ==
            "1 files, 2 runs, 2 of them compared with the erased semantics, 0 failures",
            "profile script observations missing")
    return records


def case(row):
    return int(row["n"]), row["pattern"], int(row["descending"])


def counts(directory):
    paths = {f"pairs-{n}-{pattern}-{down}-{method}.bin"
             for n, pattern, down in COUNTED for method in (*MATCHED, "rust_std")}
    verify_files(directory, "pairs.sha256", paths)
    seen = set()
    with (directory / "counts.csv").open() as source:
        for row in csv.DictReader(source):
            key, method = case(row), row["implementation"]
            n, pattern, down = key
            name = f"pairs-{n}-{pattern}-{down}-{method}.bin"
            require(name in paths and name not in seen, name)
            seen.add(name)
            measured = tuple(int(row[c]) for c in COUNTERS)
            expected, std_calls = COUNTED[key]
            require(int(row["batch"]) == 1 and int(row["round"]) == 0, name)
            stream = (directory / name).read_bytes()
            require(len(stream) == measured[0] * 16, name)
            reference = (directory / f"pairs-{n}-{pattern}-{down}-ordinary.bin").read_bytes()
            if key == CASES[2]:
                reverse_run = "".join(f"{i:08x}{i-1:08x}" for i in range(1, n)).encode()
                require(stream == reverse_run, f"{name}: reverse run compares neighbors once")
            if method == "rust_std":
                allocations = int(n > 31)
                require(measured == (std_calls, 0, 0, 0, 0, 0, allocations,
                                     32 * n * allocations, 32 * n * allocations, allocations), name)
                require((stream == reference) == (key == CASES[2]), f"{name}: std pair sequence")
            else:
                require(measured == expected and stream == reference, f"{name}: work or pair order")
    require(seen == paths, f"missing counted cases: {paths-seen}")


def timings(directory, label):
    path = directory / f"{label}.csv"
    with path.open() as source:
        rows = list(csv.DictReader(source))
    require(len(rows) == len(CASES) * 37 * len(TIMED), path)
    result = {}
    for idx, key in enumerate(CASES):
        slots, predecessors = Counter(), Counter()
        ns = defaultdict(list)
        for rnd in range(37):
            start = (idx * 37 + rnd) * len(TIMED)
            methods = []
            for slot, row in enumerate(rows[start:start + len(TIMED)]):
                method, batch, elapsed = row["implementation"], int(row["batch"]), int(row["ns"])
                require(case(row) == key and int(row["round"]) == rnd and elapsed > 0, path)
                require(batch == (4 if key[0] == 4096 else 256), f"{path}: batch for {key}")
                require(all(int(row[c]) == 0 for c in COUNTERS), f"{path}: timed instrumentation")
                methods.append(method)
                if rnd:
                    slots[slot, method] += 1
                    ns[method].append(elapsed / batch)
            require(set(methods) == set(TIMED), f"{path}: {key} round {rnd}")
            if rnd:
                predecessors.update(zip(methods, methods[1:]))
        require(len(slots) == 36 and set(slots.values()) == {6}, f"{path}: slot balance")
        require(len(predecessors) == 30 and set(predecessors.values()) == {6}, f"{path}: predecessor balance")
        result[key] = {m: median(ns[m]) for m in TIMED}
    return result


def run(root):
    objects = list(root.rglob("*"))
    require(not any(p.is_symlink() for p in objects), "unexpected symbolic link in archive")
    file_names = {str(p.relative_to(root)) for p in objects if p.is_file()}
    verify_files(root, "MANIFEST.sha256", file_names - {"MANIFEST.sha256"})
    modules = qualification(root / "qualification")
    counts(root / "counts")
    out = csv.writer(sys.stdout)
    out.writerow(("host", "layout", "n", "pattern", "descending", "method", "median_ns",
                  "vs_ordinary", "vs_rust_adjacent", "vs_rust_std"))
    for host in HOSTS:
        directory = root / "timing" / host
        env = (directory / "environment.txt").read_text()
        cpu = "9V45" if host == "epyc9v45" else "9V74"
        require(f"AMD EPYC {cpu}" in env and "clang version 15.0.7" in env and
                "rustc 1.97.1" in env, f"{host}: toolchain or CPU")
        registry = hashes(directory / "timing.sha256")
        require(registry["timing.c"] == "7108f29ee00c0552b102f6fde7374d242f0793845aca334a63e29e044930947b",
                f"{host}: different timing driver")
        for name in ("base-profile-64.ll", "original-profile-64.ll", "copy-profile-64.ll",
                     "split-profile-64.ll", "consumer-64.h", "profile-64.h"):
            require(registry[name] == modules[name], f"{host}: timed different {name}")
        for label in ("a", "b"):
            csv_name = f"{label}.csv"
            require(registry[csv_name] == digest(directory / csv_name), f"{host}: {csv_name}")
            addresses = {}
            for line in (directory / f"{label}.addresses").read_text().splitlines():
                addr, _, _, symbol = line.split()
                require(symbol not in addresses, f"{host}: duplicate symbol {symbol}")
                addresses[symbol] = int(addr, 16)
            native = [addresses[n + "vn2_call_arrange"] for n in ("", "copy_", "split_")]
            require(sorted(native, reverse=label == "b") == native and len(set(native)) == 3,
                    f"{host}: {label} link order")
            for key, times in timings(directory, label).items():
                for method, t in times.items():
                    ratios = [t / times[m] for m in ("ordinary", "rust_adjacent", "rust_std")]
                    out.writerow((host, label, *key, method, f"{t:.3f}", *[f"{r:.6f}" for r in ratios]))


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("archive", type=Path)
    try:
        run(parser.parse_args().archive)
    except (OSError, KeyError, ValueError) as error:
        parser.exit(1, f"invalid evidence: {error}\n")
