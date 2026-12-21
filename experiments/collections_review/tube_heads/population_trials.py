"""Separate name creation and retirement from the timed queue events."""
from argparse import ArgumentParser
from dataclasses import dataclass
import json
import math
from pathlib import Path
import subprocess
import tempfile

import check
import compare
import measure
import population
import replay

SHAPES = [(n, 3) for n in (8, 64, 159, 160, 161, 256, 1024, 4096)]
SHAPES += [(1024, 64), (4096, 64)]
JOBS = {"empty": 0, "both": 3}
WINDOWS = {"create": 0, "retire": 1}
CASES = [(peak, high, f"{jobs}-{clock}") for peak, high in SHAPES
         for jobs in JOBS for clock in WINDOWS]


def expected(layout, peak, high, names, words):
    if layout > 2 or len(words) != 2 or words[1] > 1:
        return None
    # The setup driver observes the heads once, without changing them.
    return replay.reference(layout, peak, high, names, [words[0], 0, 0, 0], swing=True)


@dataclass
class Script:
    file: Path
    result: tuple
    words: list


def prepare(directory):
    for *args, want in population.examples():
        assert expected(*args) == want, args
    scripts = {}
    for case in CASES:
        peak, high, mode = case
        jobs, clock = mode.split("-")
        names = ["default"] + [f"t{i:07d}" for i in range(1, peak)]
        words = [JOBS[jobs], WINDOWS[clock]]
        result = expected(0, peak, high, names, words)
        assert result is not None
        path = directory / f"{peak}-{high}-{mode}.bin"
        check.encode(path, peak, high, names, words)
        scripts[case] = Script(path, result, words)
    return scripts


def sample(directory, script, layout, language, phase, repetitions):
    command = directory / language, str(layout), phase, script.file, str(repetitions)
    result = subprocess.run(command, text=True, capture_output=True, timeout=60)
    population.validate(result, script.result, repetitions, language.endswith("-counted"),
                        phase, script.words)
    ns, *data = result.stdout.strip().split(",")
    assert math.isfinite(float(ns)) and float(ns) > 0, (command, ns)
    return float(ns), tuple(map(int, data[:3] + data[-2:]))


def verify_costs(costs):
    for peak, high in SHAPES:
        for jobs in JOBS:
            extra = (24 if jobs == "empty" else 72) * measure.capacity(peak)
            create, retire = [(peak, high, f"{jobs}-{clock}") for clock in WINDOWS]
            for lang in measure.LANGUAGES:
                for i, layout in enumerate(measure.LAYOUTS):
                    a, b = [costs[c, i, lang, "work"] for c in (create, retire)]
                    full = costs[create, i, lang, "full"]
                    assert full == costs[retire, i, lang, "full"]
                    assert a[3] == full[3] == full[4] == 0
                    assert a[4] == b[3] > 0 and b[4] > 0
                    assert full[:3] == (a[0] + b[0], max(a[1], a[4] + b[1]), a[2] + b[2])
                    if layout == "saved":
                        for c in (create, retire):
                            for phase in ("work", "full"):
                                assert costs[c, i, lang, phase] == costs[c, 0, lang, phase]
                    if layout == "indexed":
                        base = costs[retire, 0, lang, "work"]
                        assert b == (*base[:3], base[3] + extra, base[4] + extra)


def run(directory, args):
    scripts = prepare(directory)
    args.results.mkdir(parents=True)
    env = {"trials": args.trials, "repetitions": args.repetitions, "steps": 0,
           "clock": population.CLOCK, "seed": args.seed,
           "before": check.v2_measure.environment(check.HERE)}
    vn = args.vn2.resolve()
    env["build"] = [check.v2_measure.run(vn, op, population.SOURCE).stdout.strip().splitlines()[-1]
                    for op in ("check", "test")]
    assert "7204 certificates validated, 0 failures" in env["build"][0]
    assert "189 of them compared with the erased semantics, 0 failures" in env["build"][1]
    population.build(vn, directory)
    costs = {(case, i, lang, phase): sample(directory, script, i, lang + "-counted", phase, 1)[1]
             for case, script in scripts.items() for i in range(len(measure.LAYOUTS))
             for lang in measure.LANGUAGES for phase in ("work", "full")}
    verify_costs(costs)
    measure.collect(directory, args, scripts, costs, measure.LAYOUTS, env, sample)


def audit(directory, scripts):
    details = json.loads((directory / "environment.json").read_text())
    assert details["clock"] in ("CLOCK_MONOTONIC", "CLOCK_MONOTONIC_RAW")
    assert details["steps"] == 0 and details["repetitions"] > 0
    assert "7204 certificates validated, 0 failures" in details["build"][0]
    assert "189 of them compared with the erased semantics, 0 failures" in details["build"][1]
    rows = compare.samples_for(directory, scripts, measure.LAYOUTS, details)
    verify_costs({(k[:3], measure.LAYOUTS.index(k[3]), *k[4:]): data[1] for k, data in rows.items()})
    print(directory.name, len(rows) * details["trials"], "timings", len(rows), "medians checked")
    return details, rows


def main():
    parser = ArgumentParser(description=__doc__)
    commands = parser.add_subparsers(dest="action", required=True)
    timer = commands.add_parser("measure")
    timer.add_argument("vn2", type=Path)
    timer.add_argument("results", type=Path)
    timer.add_argument("--trials", type=int, default=14)
    timer.add_argument("--repetitions", type=int, default=5)
    timer.add_argument("--seed", type=int, required=True)
    pair = commands.add_parser("compare")
    pair.add_argument("first", type=Path)
    pair.add_argument("second", type=Path)
    pair.add_argument("results", type=Path)
    args = parser.parse_args()
    with tempfile.TemporaryDirectory(prefix="tube-population-") as work:
        if args.action == "measure":
            assert args.trials >= 2 and args.repetitions >= 1
            run(Path(work), args)
        else:
            scripts = prepare(Path(work))
            a, one = audit(args.first, scripts)
            b, two = audit(args.second, scripts)
            assert a["clock"] == b["clock"]
            compare.paired(a, one, b, two)
            print(len(one), "identical allocation profiles")
            compare.extract(args.results, [one, two], CASES)


if __name__ == "__main__":
    main()
