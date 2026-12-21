"""Audit two scheduling studies and extract their paired medians and byte counts."""
import csv
import json
import math
import random
from pathlib import Path
from statistics import median
from argparse import ArgumentParser
import tempfile

import measure as study


def read(path):
    with path.open() as f:
        return list(csv.DictReader(f))


def key(row):
    return (int(row["peak_tubes"]), int(row["live"]), row["mode"],
            row["layout"], row["language"], row["phase"])


def audit(directory, scripts, swing=None):
    layouts = swing.LAYOUTS if swing else study.LAYOUTS
    validate = swing.check_costs if swing else study.check_costs
    details = json.loads((directory / "environment.json").read_text())
    assert details["steps"] == study.STEPS and details["repetitions"] > 0
    certs, runs = (7406, 183) if swing else (7066, 124)
    assert f"{certs} certificates validated, 0 failures" in details["build"][0]
    assert f"{runs} of them compared with the erased semantics, 0 failures" in details["build"][1]
    rows = samples_for(directory, scripts, layouts, details)
    count = details["trials"]
    cases = rows.keys()
    for case in scripts:
        for lang in study.LANGUAGES:
            profiles = (rows[(*case, layout, lang, "work")][1] for layout in layouts)
            validate(case, lang, *profiles)
    for k in cases:
        if k[-1] == "work":
            a, b = rows[k][1], rows[(*k[:-1], "full")][1]
            assert b[0] > a[0] and b[1] >= a[3] + a[1] and b[2] > a[2], k
    print(directory.name, count * len(rows), "timings", len(rows), "medians checked")
    return details, rows


def samples_for(directory, scripts, layouts, details):
    count = details["trials"]
    assert count > 1
    cases = {(*case, layout, lang, phase)
             for case in scripts for layout in layouts
             for lang in study.LANGUAGES for phase in ("work", "full")}
    samples = {k: {} for k in cases}
    seen = []
    for row in read(directory / "trials.csv"):
        k, trial = key(row), int(row["trial"])
        assert k in cases and 0 <= trial < count and trial not in samples[k], row
        ns = float(row["ns"])
        assert ns > 0 and math.isfinite(ns), row
        samples[k][trial] = ns
        seen.append((trial, k))
    generator = random.Random(details["seed"])
    for trial in range(count):
        order = [(*case, layout, lang, phase)
                 for case in scripts for layout in layouts
                 for lang in study.LANGUAGES for phase in ("work", "full")]
        generator.shuffle(order)
        begin = trial * len(order)
        assert seen[begin:begin + len(order)] == [(trial, k) for k in order], trial
    rows = {}
    for row in read(directory / "summary.csv"):
        k = key(row)
        assert k in cases and k not in rows and len(samples[k]) == count, k
        times = samples[k]
        ns = median(times[i] for i in range(1, count))
        assert float(row["ns"]) == ns and ns > 0, k
        script = scripts[k[:3]]
        assert (int(row["digest"]), int(row["final"])) == script.result, k
        costs = tuple(int(row[x]) for x in ("calls", "peak_extra", "requested", "before", "after"))
        calls, high, size, before, after = costs
        assert min(costs) >= 0 and size >= high >= after - before, k
        assert (calls == 0) == (size == 0), k
        if k[-1] == "full":
            assert high > 0 and before == after == 0
        rows[k] = (ns, costs)
    assert rows.keys() == cases
    return rows


def extract(folder, runs, workloads, layouts=study.LAYOUTS):
    folder.mkdir(parents=True)
    phases = ("work", "full")
    order = [(layout, lang, phase) for layout in layouts
             for lang in study.LANGUAGES for phase in phases]
    fields = ["peak_tubes", "live", "mode"]
    for i, data in enumerate(runs, 1):
        times = [(*case, *(data[(*case, *k)][0] for k in order)) for case in workloads]
        names = ["_".join((*k, "ns")) for k in order]
        study.write(folder / f"times-{i}.csv", fields + names, times)
    names = ("calls", "peak_extra", "requested", "before", "after")
    costs = []
    for case in workloads:
        for layout in layouts:
            values = []
            for lang in study.LANGUAGES:
                for phase in phases:
                    row = runs[0][(*case, layout, lang, phase)][1]
                    values.extend(row if phase == "work" else row[:3])
            costs.append((*case, layout, *values))
    headers = [f"{lang}_{phase}_{name}" for lang in study.LANGUAGES
               for phase in phases for name in (names if phase == "work" else names[:3])]
    study.write(folder / "costs.csv", fields + ["layout"] + headers, costs)


def paired(a, one, b, two):
    assert a["seed"] != b["seed"]
    for prop in ("trials", "repetitions", "steps", "build"):
        assert a[prop] == b[prop], prop
    assert one.keys() == two.keys()
    for k in one:
        assert one[k][1] == two[k][1], k


def compare(first, second, output=None, workloads=study.CASES, swing=None):
    prepare = swing.prepare if swing else study.prepare
    with tempfile.TemporaryDirectory(prefix="tube-audit-") as work:
        scripts = {case: prepare(Path(work), *case) for case in workloads}
        a, one = audit(first, scripts, swing)
        b, two = audit(second, scripts, swing)
    paired(a, one, b, two)
    print(len(one), "identical allocation profiles")
    if output:
        extract(output, [one, two], workloads, swing.LAYOUTS if swing else study.LAYOUTS)
    return one, two


if __name__ == "__main__":
    parser = ArgumentParser(description=__doc__)
    parser.add_argument("first", type=Path)
    parser.add_argument("second", type=Path)
    parser.add_argument("output", type=Path, nargs="?")
    parser.add_argument("--small", action="store_true")
    args = parser.parse_args()
    compare(args.first, args.second, args.output, study.SMALL if args.small else study.CASES)
