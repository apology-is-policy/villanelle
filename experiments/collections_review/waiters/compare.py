"""Cross-check timings and allocations before comparing layouts."""

from collections import defaultdict
import csv
import json
import math
from pathlib import Path
import statistics
import sys

import measure

LANGUAGES = ("villanelle", "rust")


def read(directory):
    config = json.loads((directory / "environment.json").read_text())
    assert config["trials"] == 14 and config["repetitions"] == 5
    assert "394 certificates validated, 0 failures" in config["check"]
    assert "105 runs, 105 of them compared with the erased semantics, 0 failures" in config["test"]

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
                calls, peak, requested = counts
                assert calls > 0 and requested >= peak >= measure.CASES[case][1] * 8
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
    for n, stride in measure.SIZES:
        for mode in ("take", "mixed", "withdraw"):
            times = []
            for layout in measure.LAYOUTS:
                case = f"{layout} {n} {stride} {mode}"
                a, b = [result[case]["villanelle"][0] for result in (first, second)]
                peak = first[case]["villanelle"][1][1]
                times.append(f"{layout} {a/1000:.2f} {b/1000:.2f} us {peak} bytes")
            print(n, stride, mode, *times)
    print(len(first), "paired configurations")


if __name__ == "__main__":
    assert len(sys.argv) == 3 and not Path(sys.argv[1]).samefile(sys.argv[2])
    compare(*(read(Path(name)) for name in sys.argv[1:]))
