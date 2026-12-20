"""Cross-check timings and allocations before comparing layouts."""

import argparse
from collections import defaultdict
import csv
import json
import math
from pathlib import Path
import statistics

import measure

LANGUAGES = ("villanelle", "rust")


def expected(case, language):
    """Count the 64-bit allocations independently of the event order."""
    layout, n, active, _, op, phase = measure.CASES[case]
    # Channel, entry, direct seat, boxed seat, packed row, deadline buffer.
    pair, entry, seat, link, row, deadlines = {
        "villanelle": (96, 72, 80, 16, 80, 96),
        "rust": (88, 64, 64, 8, 72, 24),
    }[language]
    fresh = op != "move"
    boxed = layout == "boxed"
    calls = (int(fresh) + int(boxed)) * measure.CHURN
    requested = (pair * fresh + entry * boxed) * measure.CHURN
    # The old box is gone before a new pair is created. The old
    # answer is gone before a replacement box is allocated.
    peak = pair - entry * boxed if fresh else 0
    if phase == "cycle":
        return calls, peak, requested

    fixed = active * (pair + deadlines + entry * boxed)
    peak += fixed
    requested += fixed
    calls += active * (2 + int(boxed))
    vectors = [(active, 8)]  # receivers
    if layout == "packed":
        vectors.extend([(n, 8), (active, row)])
    else:
        vectors.append((n, link if boxed else seat))
    for count, width in vectors:
        cap = 4
        calls += 1
        requested += cap * width
        while cap < count:
            cap *= 2
            calls += 1
            requested += cap * width
        peak += cap * width
    return calls, peak, requested


def read(directory, *, before_unpacking=False):
    config = json.loads((directory / "environment.json").read_text())
    assert config["trials"] == 14 and config["repetitions"] == 5
    certificates = 9294 if before_unpacking else 9278
    assert config["check"] == f"1 files checked, {certificates} certificates validated, 0 failures"
    assert config["test"] == ("1 files, 56 runs, 56 of them compared with the erased "
                              "semantics, 0 failures")

    with (directory / "trials.csv").open() as source:
        trials = defaultdict(dict)
        for row in csv.DictReader(source):
            case = row["case"]
            language = row["language"]
            assert case in measure.CASES and language in LANGUAGES
            times = trials[case, language]
            trial = int(row["trial"])
            assert 0 <= trial < 14 and trial not in times
            elapsed = float(row["nanoseconds_per_call"])
            assert math.isfinite(elapsed) and elapsed > 0
            times[trial] = elapsed

    results = {}
    with (directory / "summary.csv").open() as source:
        for row in csv.DictReader(source):
            case = row["case"]
            assert case in measure.CASES and case not in results
            pair = {}
            for language in LANGUAGES:
                times = trials[case, language]
                assert len(times) == 14
                duration = statistics.median(times[i] for i in range(1, 14))
                assert float(row[f"{language}_ns"]) == duration
                counts = tuple(int(row[f"{language}_{item}"])
                               for item in ("allocations", "peak_bytes", "requested_bytes"))
                assert counts == expected(case, language), (case, language, counts)
                pair[language] = duration, counts
            ratio = pair["villanelle"][0] / pair["rust"][0]
            assert row["ratio"] == f"{ratio:.3f}"
            results[case] = pair
    assert results.keys() == measure.CASES.keys()
    return results


def compare(first, second):
    for case in measure.CASES:
        left, right = first[case], second[case]
        for language in LANGUAGES:
            assert left[language][1] == right[language][1], (case, language)
    for n, active, order, op in measure.WORKLOADS:
        for phase in ("cycle", "full"):
            words = f"{n} {active} {order} {op}"
            times = []
            for layout in measure.native.LAYOUTS:
                case = f"{layout} {words} {phase}"
                a, b = [result[case]["villanelle"][0] for result in (first, second)]
                peak = first[f"{layout} {words} full"]["villanelle"][1][1]
                times.append(f"{layout} {a/1000:.2f} {b/1000:.2f} us {peak} bytes total peak")
            print(words, phase, *times)
    print(len(first), "paired configurations")


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--before-unpacking", action="store_true",
                        help="check the original reports that called post.parts")
    parser.add_argument("reports", type=Path, nargs=2)
    args = parser.parse_args()
    assert not args.reports[0].samefile(args.reports[1])
    compare(*(read(path, before_unpacking=args.before_unpacking) for path in args.reports))
