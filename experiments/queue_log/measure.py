"""Measure completed version 7 appends to a preallocated file, without fsync."""
import argparse
import csv
import json
from pathlib import Path
import random
import statistics
import struct
import sys
import tempfile

HERE = Path(__file__).resolve().parent
sys.path.insert(0, str(HERE.parent))
import v2_measure as tools
from collections_review.log_order.measure import counted

ROOT = HERE.parent.parent
HOST = ROOT / "v2/applications/beanstalkd/host"
RAILS = ROOT / "v2/tests/beanstalkd/log_append.rails"
# The last complete writer before the process-exit guard. It is unsafe to
# recover a torn update from this reference. Use it only in this comparison.
DIRECT = "71b4c154de1be93be5898380ccc551c653dab325"
CASES = (("short", 4, 4096), ("full", 0, 4096), ("full", 4, 4096),
         ("full", 1024, 2048), ("full", 65535, 64))
MODES = [(writer, lang) for writer in ("direct", "guarded") for lang in ("villanelle", "reuse", "rust")]
SYSCALLS = """#include <sys/uio.h>
#include <unistd.h>
ssize_t measured_writev(int, const struct iovec *, int);
ssize_t measured_pwrite(int, const void *, size_t, off_t);
#define writev measured_writev
#define pwrite measured_pwrite
"""


def invoke(*args):
    return tools.run(*map(str, args))


def build(vn, out):
    checks = [invoke(vn, action, RAILS).stdout.strip()
              for action in ("check", "test")]
    assert "0 failures" in checks[0] and "26 of them compared" in checks[1], checks
    ir, added = tools.declared(invoke(vn, "emit-llvm", RAILS, "--usize", "64").stdout)
    assert not added
    (out / "module.h").write_text(invoke(vn, "emit-c", RAILS, "--usize", "64").stdout)
    direct = invoke("git", "-C", ROOT, "cat-file", "blob", DIRECT).stdout
    writers = {"direct": direct, "guarded": (HOST / "append.c").read_text()}
    cc = ["clang", "-O3", "-Wall", "-Wextra", "-Werror"]

    def compile_one(source):
        obj = out / (source.stem + ".o")
        flags = (["-Wno-override-module"] if source.suffix == ".ll"
                 else ["-std=gnu11", "-I", out, "-I", HOST])
        invoke(*cc, *flags, "-c", source, "-o", obj)
        return ["-C", f"link-arg={obj}"]

    common = compile_one(HERE / "driver.c") + compile_one(HOST / "directory.c")
    common += compile_one(HOST / "writer.c")
    for suffix in ("", "-counted"):
        module = out / f"encoder{suffix}.ll"
        module.write_text(counted(ir) if suffix else ir)
        compiled = compile_one(module)
        for writer, code in writers.items():
            src = out / f"{writer}{suffix}.c"
            src.write_text((SYSCALLS if suffix else "") + code)
            flags = ["--cfg", "allocation_counts"] if suffix else []
            invoke("rustc", "--edition", "2024", "-D", "warnings", "-C", "opt-level=3",
                      *flags, HERE / "encode.rs", *common, *compiled, *compile_one(src),
                      "-o", out / f"{writer}{suffix}")
    return checks


def expected(kind, length, count):
    payload = bytes((i * 197 + 255) & 255 for i in range(length))
    data = bytearray(struct.pack("<I", 7))

    def append(job, priority, times):
        if not times:
            data.extend(b"\x07\0\0\0default")
        else:
            data.extend(b"\0" * 4)
        data.extend(struct.pack("<QI4xqqI4xqqIIIIIB3x", job, priority, 0, 45000000000,
                                length + 2, 1700000000000000000, 0, times, 0, 0, times,
                                0, 3 if times else 1))
        if not times:
            data.extend(payload)
            data.extend(b"\r\n")

    if kind == "short":
        append(1, 17, 0)
    for i in range(count):
        if kind == "short":
            append(1, 91 + i, 1 + i)
        else:
            append(1 + i, 17 + i, 0)
    return data


def sample(out, mode, case, want, counters):
    writer, lang = mode
    kind, length, count = case
    suffix = "-counted" if counters else ""
    with tempfile.TemporaryDirectory(dir=out) as folder:
        result = invoke(out / (writer + suffix), folder, lang, kind, str(length), str(count))
        got = (Path(folder) / "binlog.1").read_bytes()
    if got != want:
        first = next((i for i, (a, b) in enumerate(zip(got, want)) if a != b),
                     min(len(got), len(want)))
        raise ValueError(f"{mode} {case} first difference at {first}, lengths {len(got)} {len(want)}")
    elapsed, *stats = map(int, result.stdout.split())
    assert len(stats) == 9, result.stdout
    if counters:
        commit = int(writer == "guarded")
        size = 84 if kind == "short" else 93 + length
        assert stats[5:] == [count, commit * count, (size + commit) * count,
                             0 if kind == "short" else length * count], stats
    else:
        assert elapsed > 0 and stats == [0] * 9, result.stdout
    return elapsed / count, stats


def table(path, headings, rows):
    with path.open("w", newline="") as f:
        writer = csv.writer(f, lineterminator="\n")
        writer.writerow(headings.split())
        writer.writerows(rows)


def check_storage(mode, count, cold, batch):
    # The retained header has the same maximum size within each workload.
    # A new one on every append repeats the heap requests, never the peak.
    multiplier = 1 if mode[1] == "reuse" else count
    calls, peak, requested = cold[:3]
    expected_heap = [calls * multiplier, peak, requested * multiplier]
    assert batch[:3] == expected_heap, (mode, count, expected_heap, batch)


def probe(vn, results):
    results.mkdir(parents=True, exist_ok=True)
    with tempfile.TemporaryDirectory(dir=results) as tmp:
        out = Path(tmp)
        for check in build(vn, out):
            print(check)
        for mode in MODES:
            for kind, length, _ in CASES:
                case = (kind, length, 3)
                want = expected(*case)
                sample(out, mode, case, want, False)
                _, stats = sample(out, mode, case, want, True)
                cold = (kind, length, 1)
                _, first = sample(out, mode, cold, expected(*cold), True)
                check_storage(mode, 3, first, stats)
                print(*mode, kind, length, *stats)
    print("90 files. Bytes, writes, borrowing and heap counts agreed.")


def run(vn, results, trials):
    assert trials >= 3
    results.mkdir(parents=True, exist_ok=True)
    env = tools.environment(HERE)
    rng = random.Random(901)
    rows, raw = [], []
    with tempfile.TemporaryDirectory(dir=results) as tmp:
        out = Path(tmp)
        env["checks"] = build(vn, out)
        for case in CASES:
            kind, length, count = case
            want = expected(*case)
            times = {key: [] for key in MODES}
            counters = {}
            batch = {}
            small = (kind, length, 1)
            for key in MODES:
                _, counters[key] = sample(out, key, small, expected(*small), True)
                _, batch[key] = sample(out, key, case, want, True)
                check_storage(key, count, counters[key], batch[key])
            for round_number in range(trials + 1):
                order = MODES.copy()
                rng.shuffle(order)
                for key in order:
                    ns, _ = sample(out, key, case, want, False)
                    raw.append((*case, *key, round_number, round(ns, 3)))
                    if round_number:
                        times[key].append(ns)
            for key in MODES:
                ns = times[key]
                rows.append((*case, *key, round(statistics.median(ns), 3),
                             round(min(ns), 3), round(max(ns), 3), *counters[key], *batch[key][:5]))
    (results / "environment.json").write_text(json.dumps(env, indent=2) + "\n")
    labels = "record payload count writer encoder"
    table(results / "trials.csv", labels + " round ns", raw)
    table(results / "summary.csv", labels + " median_ns min_ns max_ns calls peak requested "
          "vn_copy vn_move writev pwrite transferred borrowed "
          "batch_calls batch_peak batch_requested batch_vn_copy batch_vn_move", rows)
    print(f"{len(rows)} cases, {trials} rounds. Every record and byte count agreed.")


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("vn2", type=Path)
    parser.add_argument("results", type=Path)
    parser.add_argument("--trials", default=13, type=int)
    parser.add_argument("--probe", action="store_true")
    args = parser.parse_args()
    if args.probe:
        probe(args.vn2.resolve(), args.results.resolve())
    else:
        run(args.vn2.resolve(), args.results.resolve(), args.trials)
