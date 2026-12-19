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
    assert config["check"] == "1 files checked, 1190 certificates validated, 0 failures"
    assert config["test"] == ("1 files, 48 runs, 48 of them compared with the erased "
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
    costs = {}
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
                layout, n, t, fan, shared, _, phase = measure.CASES[case]
                if phase == "cycle":
                    assert counts == (0, 0, 0)
                else:
                    # Each membership needs at least a client on one list
                    # and a tube on another. Linked entries also name their
                    # positions and ordinals.
                    width = 32 if layout == "linked" else 16
                    assert calls > 0 and requested >= peak >= n * fan * width
                    key = language, layout, n, t, fan, shared
                    assert counts == costs.setdefault(key, counts)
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
    for n, t, fan, shared, mode in measure.WORKLOADS:
        for phase in ("cycle", "full"):
            words = f"{n} {t} {fan} {int(shared)} {mode}"
            times = []
            for layout in measure.native.LAYOUTS:
                case = f"{layout} {words} {phase}"
                a, b = [result[case]["villanelle"][0] for result in (first, second)]
                peak = first[f"{layout} {words} full"]["villanelle"][1][1]
                times.append(f"{layout} {a/1000:.2f} {b/1000:.2f} us {peak} bytes total peak")
            print(words, phase, *times)
    print(len(first), "paired configurations")


if __name__ == "__main__":
    assert len(sys.argv) == 3 and not Path(sys.argv[1]).samefile(sys.argv[2])
    compare(*(read(Path(name)) for name in sys.argv[1:]))
