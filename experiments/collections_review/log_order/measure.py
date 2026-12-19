"""Compare three ways to visit log segments. The two programs share one header reader."""
import argparse
import csv
import json
from pathlib import Path
import platform
import random
import re
import statistics
import sys
import tempfile

HERE = Path(__file__).resolve().parent
sys.path.insert(0, str(HERE.parent.parent))
import v2_measure as tools

ORDERS = ("increasing", "decreasing", "shuffled")
LANGUAGES = ("villanelle", "rust")
SHAPES = [(0, 1, 0), (1, 1, 0)]
SHAPES += [(n, 1, order) for n in (8, 64, 1024, 4096) for order in range(3)]
SHAPES += [(65, 1, 2), (128, 1, 2), (64, 2, 2), (64, 128, 2), (64, 1024, 2),
           (1024, 8, 2), (4096, 8, 2)]
DISK = [(1, 1, 0), (8, 1, 2), (64, 1, 2), (1024, 1, 2), (64, 2, 2),
        (64, 128, 2), (1024, 8, 2)]
CASES = [(storage, method, n, step, order)
         for storage, shapes in (("memory", SHAPES), ("files", DISK))
         for n, step, order in shapes
         for method in ("span", "vector", "tree")]
MASK = (1 << 64) - 1


def counted(module):
    """Count the byte lengths of explicit copy and move calls before optimization."""
    result = []
    kinds = set()
    for line in tools.counted(module).splitlines():
        if "call " in line and re.search(r"@(?:llvm\.)?mem(?:cpy|move)", line):
            m = re.search(r"@(llvm\.)?mem(cpy|move).*?\(.*?, .*?, i64 ([^,)]+)", line)
            assert m, line
            kind, size = m.group(2, 3)
            kinds.add(kind)
            result.append(f"  call void @observe_{kind}(i64 {size})")
        result.append(line)
    assert kinds == {"cpy", "move"}
    return "\n".join(result) + "\ndeclare void @observe_cpy(i64)\ndeclare void @observe_move(i64)\n"


def build(vn, out):
    source = str(HERE / "order.rails")
    checks = [tools.run(vn, action, source).stdout.strip() for action in ("check", "test")]
    assert "0 failures" in checks[0] and "33 of them compared" in checks[1], checks
    ir, added = tools.declared(tools.run(vn, "emit-llvm", source).stdout)
    assert not added
    (out / "module.h").write_text(tools.run(vn, "emit-c", source).stdout)
    clang = ["clang", "-O3", "-Wall", "-Wextra", "-Werror", "-I", out]
    tools.run(*clang, "-c", HERE / "headers.c", "-o", out / "headers.o")
    linker = ["-fuse-ld=lld"] if platform.system() == "Linux" else []
    for suffix in ("", "-counted"):
        module = out / f"module{suffix}.ll"
        module.write_text(counted(ir) if suffix else ir)
        counter = ["-DCOUNT_MOVEMENT"] if suffix else []
        tools.run(*clang, *counter, "-flto", "-Wno-override-module", *linker, HERE / "driver.c",
                  module, out / "headers.o", "-o", out / f"villanelle{suffix}")
        flags = ["--cfg", "allocation_counts"] if suffix else []
        for name, cfg in (("rust", []), ("unstable", ["--cfg", "unstable_sort"])):
            tools.run("rustc", "--edition", "2024", "-D", "warnings", "-C", "opt-level=3",
                      "-C", f"link-arg={out}/headers.o", *flags, *cfg, HERE / "order.rs",
                      "-o", out / f"{name}{suffix}")
    return checks


def languages(case):
    return (*LANGUAGES, "unstable") if case[1] == "vector" else LANGUAGES


def times(case):
    storage, method, n, step, _ = case
    probes = (n - 1) * step + 1 if n and method == "span" else n
    budget = 1024 if storage == "files" else 65536
    return max(1, budget // max(1, probes))


def measure(out, case, language, loops):
    storage, method, n, step, order = case
    directory = out / f"{n}-{step}" if storage == "files" else "-"
    result = tools.run(out / language, method, *map(str, (n, step, order, loops)), directory)
    elapsed, allocations, peak, requested, probes, first, total = result.stdout.split(",")
    expected = 0
    for i in range(n):
        v = 5 if i % 7 == 0 else 7
        expected = (expected * 257 + (1 + i * step) * 11 + v) & MASK
    attempts = (n - 1) * step + 1 if n and method == "span" else n
    assert (int(probes), int(first), int(total)) == (
        attempts, expected, (loops * expected) & MASK), (case, result.stdout)
    movement = list(map(int, result.stderr.split(","))) if result.stderr else []
    assert len(movement) == (2 if language == "villanelle-counted" else 0)
    return float(elapsed), (int(allocations), int(peak), int(requested), *movement), attempts


def table(path, columns, rows):
    with path.open("w", newline="") as f:
        writer = csv.writer(f, lineterminator="\n")
        writer.writerow(columns)
        writer.writerows(rows)


def run(vn, results, trials):
    assert trials >= 3
    results.mkdir(parents=True, exist_ok=True)
    with tempfile.TemporaryDirectory() as work:
        out = Path(work)
        checks = build(vn, out)
        for n, step, _ in DISK:
            directory = out / f"{n}-{step}"
            directory.mkdir()
            for i in range(n):
                path = directory / f"binlog.{1 + i * step}"
                path.write_bytes(bytes([5 if i % 7 == 0 else 7]) + bytes(4095))
        counts = {}
        probes = {}
        before = tools.environment(HERE)
        draws = {(case, lang): [] for case in CASES for lang in languages(case)}
        for case, lang in draws:
            _, counts[case, lang], probes[case] = measure(out, case, lang + "-counted", 1)
        rng = random.Random(1729)
        for _ in range(trials):
            order = list(draws)
            rng.shuffle(order)
            for case, lang in order:
                elapsed, _, _ = measure(out, case, lang, times(case))
                draws[case, lang].append(elapsed)
        after = tools.environment(HERE)
    rows, raw = [], []
    for case in CASES:
        key = (*case[:4], ORDERS[case[4]], times(case), probes[case])
        v, r = (statistics.median(draws[case, lang][1:]) for lang in LANGUAGES)
        extra = ([""] * 4 if case[1] != "vector" else [
            round(statistics.median(draws[case, "unstable"][1:]), 3), *counts[case, "unstable"]])
        rows.append((*key, round(v, 3), round(r, 3), round(v / r, 3),
                     *counts[case, "villanelle"], *counts[case, "rust"], *extra))
        for lang in languages(case):
            raw.append((*key, lang, *draws[case, lang]))
    common = ("storage", "method", "files", "stride", "order", "repetitions", "attempts")
    table(results / "summary.csv", (*common, "vn_ns", "rust_ns", "ratio", "vn_calls", "vn_peak",
          "vn_requested", "vn_memcpy", "vn_memmove", "rust_calls", "rust_peak", "rust_requested",
          "unstable_ns", "unstable_calls", "unstable_peak", "unstable_requested"), rows)
    table(results / "trials.csv", (*common, "language", *range(trials)), raw)
    (results / "environment.json").write_text(json.dumps(dict(
        before=before, after=after, checks=checks, trials=trials), indent=2) + "\n")
    print(f"{len(rows)} cases, {trials} rounds. Every count and digest agreed.")


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("vn", type=Path)
    parser.add_argument("results", type=Path)
    parser.add_argument("--trials", type=int, default=13)
    args = parser.parse_args()
    run(args.vn.resolve(), args.results, args.trials)
