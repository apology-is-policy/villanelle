"""Ordered queries of the compiled Villanelle v2 kernel versus Rust's
`slice::partition_point`, on arm64 macOS.

The kernel is `bounds.rails`. `vn2 check` must accept it and `vn2 test` must
run its directives in the oracle; `vn2 emit-llvm` and `vn2 emit-c` give the
module and its C interface, which `driver.c` calls. The Rust baseline is
`bounds.rs`. Each case is an operation, a length and the needles: one of the
four needles of `../measure.py` in every query, or a sequence drawn by a
generator that the driver, the baseline and this script share, so that the
branches of the search are not learnt from one needle repeated. Both binaries
make the needles before the timer starts, and time REPETITIONS queries, each
a call through a function pointer the compiler cannot see through (the
module's exported control, and the Rust query, which inlines
`partition_point`); input construction and output are outside the timer.
Every result of every trial is checked against Python's `bisect`: the first
query's index and value, and a sum over all queries. Trials are interleaved
in a shuffled order, the first round is discarded, and the medians of the
rest are reported. Allocations are counted on one query, outside the timer:
the module's malloc, realloc and free are renamed to counting functions of
the driver, and the Rust baseline is built a second time with a counting
global allocator.

Usage (from the repository root):
    python3 -B experiments/ordered_bounds/v2/measure.py VN2 experiments/ordered_bounds/results/v2
"""
import argparse
import bisect
import csv
import functools
import json
import os
from pathlib import Path
import platform
import random
import statistics
import subprocess
import tempfile

HERE = Path(__file__).resolve().parent
OPERATIONS = ("lower_bound", "upper_bound", "first_equal", "library_lower_bound")
LANGUAGES = ("villanelle", "rust")

parser = argparse.ArgumentParser(description=__doc__.split("\n\n")[0])
parser.add_argument("vn2", type=Path)
parser.add_argument("results", type=Path)
parser.add_argument("--trials", type=int, default=13)
parser.add_argument("--repetitions", type=int, default=200_000)
args = parser.parse_args()
assert args.trials > 1
vn2 = args.vn2.resolve()
results = args.results.resolve()
results.mkdir(parents=True, exist_ok=True)

cases = {}
for n in (0, 8, 128, 4096, 1 << 20):
    for name, needles in (("early", "0"), ("middle", str(n // 6)),
                          ("last", str(max(0, (n - 1) // 3))), ("missing", str(n // 3 + 1)),
                          ("random", "random")):
        for operation in OPERATIONS:
            cases[f"{operation}/{n}-{name}"] = (operation, n, needles)


def run(*command, **options):
    return subprocess.run(command, check=True, text=True, capture_output=True, **options)


def needles_of(n, needles, repetitions):
    if needles != "random":
        return [int(needles)] * repetitions
    state, out = 1, []
    for _ in range(repetitions):
        state = (state * 6364136223846793005 + 1442695040888963407) % (1 << 64)
        out.append((state >> 33) % (n // 3 + 2))
    return out


def answer(operation, values, needle):
    if operation == "upper_bound":
        return bisect.bisect_right(values, needle), -1
    index = bisect.bisect_left(values, needle)
    if operation == "first_equal" and index < len(values) and values[index] == needle:
        return index, needle
    return index, -1


@functools.lru_cache(maxsize=None)
def expected(operation, n, needles, repetitions):
    """The first query's index and value, and the sum over all queries."""
    values = [i // 3 for i in range(n)]
    asked = needles_of(n, needles, repetitions)
    first = answer(operation, values, asked[0])
    if needles != "random":
        return first, (repetitions * (first[0] + first[1] + 1)) % (1 << 64)
    total = 0
    for needle in asked:
        index, value = answer(operation, values, needle)
        total += index + value + 1
    return first, total % (1 << 64)


def counted(ir):
    """The module with its allocation calls renamed to the driver's counters."""
    out = (ir.replace("call ptr @malloc(", "call ptr @vn2_m_malloc(")
             .replace("call ptr @realloc(", "call ptr @vn2_m_realloc(")
             .replace("call void @free(", "call void @vn2_m_free("))
    declarations = []
    if "@vn2_m_malloc(" in out:
        declarations.append("declare ptr @vn2_m_malloc(i64)")
    if "@vn2_m_realloc(" in out:
        declarations.append("declare ptr @vn2_m_realloc(ptr, i64)")
    if "@vn2_m_free(" in out:
        declarations.append("declare void @vn2_m_free(ptr)")
    return out + "\n" + "\n".join(declarations) + "\n"


def environment():
    def output(*command):
        try:
            return run(*command).stdout.strip()
        except (OSError, subprocess.CalledProcessError):
            return "unknown"
    return {
        "machine": output("sysctl", "-n", "machdep.cpu.brand_string"),
        "system": platform.platform(),
        "clang": output("clang", "--version").splitlines()[0],
        "rustc": output("rustc", "--version"),
        "commit": output("git", "-C", str(HERE), "rev-parse", "--short", "HEAD"),
        "load": os.getloadavg(),
    }


with tempfile.TemporaryDirectory(prefix="vn2-bounds-") as scratch:
    build = Path(scratch)
    kernel = HERE / "bounds.rails"
    checked = run(str(vn2), "check", str(kernel)).stdout
    assert " 0 failures" in checked, checked
    tested = run(str(vn2), "test", str(kernel)).stdout
    assert " 0 failures" in tested, tested
    (build / "module.ll").write_text(counted(run(str(vn2), "emit-llvm", str(kernel)).stdout))
    (build / "module.h").write_text(run(str(vn2), "emit-c", str(kernel)).stdout)
    (build / "driver.c").write_text((HERE / "driver.c").read_text())
    # One unit for the optimizer, as the Rust crate is: the query's wrapper in
    # the driver can inline the module's control, as `lower` inlines
    # `partition_point` in Rust.
    run("clang", "-O3", "-flto", "-Wall", "-Wextra", "-Werror", "-Wno-override-module",
        "module.ll", "driver.c", "-o", "villanelle", cwd=build)
    for name, extra in (("rust", []), ("rust-counted", ["--cfg", "allocation_counts"])):
        run("rustc", "--edition", "2021", "-C", "opt-level=3", *extra,
            str(HERE / "bounds.rs"), "-o", str(build / name))

    def measure(language, case, repetitions):
        operation, n, needles = cases[case]
        binary = build / language
        line = run(str(binary), operation, str(n), needles, str(repetitions)).stdout
        nanos, calls, peak, requested, index, value, total = line.strip().split(",")
        got = ((int(index), int(value)), int(total))
        want = expected(operation, n, needles, repetitions)
        assert got == want, (language, case, got, want)
        return float(nanos), int(calls), int(peak), int(requested)

    before = environment()
    allocations = {}
    for case in cases:
        _, calls, peak, requested = measure("villanelle", case, 1)
        rust = measure("rust-counted", case, 1)
        allocations[case] = (calls, peak, requested, rust[1], rust[2], rust[3])

    times = {(case, language): [] for case in cases for language in LANGUAGES}
    trials = []
    for trial in range(args.trials):
        order = [(case, language) for case in cases for language in LANGUAGES]
        random.shuffle(order)
        for case, language in order:
            nanos = measure(language, case, args.repetitions)[0]
            trials.append((trial, case, language, nanos))
            if trial > 0:
                times[(case, language)].append(nanos)
    after = environment()

with (results / "trials.csv").open("w") as out:
    writer = csv.writer(out, lineterminator="\n")
    writer.writerow(("trial", "case", "language", "nanoseconds_per_query"))
    writer.writerows(trials)
summary = []
for case in cases:
    v = statistics.median(times[(case, "villanelle")])
    r = statistics.median(times[(case, "rust")])
    ratio = f"{v / r:.3f}" if r > 0 else "nan"
    summary.append((case, f"{v:.3f}", f"{r:.3f}", ratio, *allocations[case]))
with (results / "summary.csv").open("w") as out:
    writer = csv.writer(out, lineterminator="\n")
    writer.writerow(("case", "villanelle_ns", "rust_ns", "ratio",
                     "villanelle_allocations", "villanelle_peak_bytes", "villanelle_requested_bytes",
                     "rust_allocations", "rust_peak_bytes", "rust_requested_bytes"))
    writer.writerows(summary)
(results / "environment.json").write_text(json.dumps(
    {"before": before, "after": after, "trials": args.trials,
     "repetitions": args.repetitions}, indent=2) + "\n")

print("| Case | Villanelle ns | Rust ns | Ratio | Allocations (V / R) |")
print("| --- | ---: | ---: | ---: | ---: |")
for row in summary:
    print(f"| {row[0]} | {row[1]} | {row[2]} | {row[3]} | {row[4]} / {row[7]} |")
ratios = [float(row[3]) for row in summary]
print(f"worst ratio {max(ratios):.3f}, geometric mean "
      f"{statistics.geometric_mean(ratios):.3f}, load {before['load']} -> {after['load']}")
