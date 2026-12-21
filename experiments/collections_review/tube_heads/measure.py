"""Measure scheduling choices on the same initial populations and events."""
from argparse import ArgumentParser
import csv
import json
from pathlib import Path
import random
from statistics import median
import subprocess
import tempfile

import check
from check import v2_measure
from replay import CASES, MODES, STEPS, inputs, prepare, verify

SMALL = [(n, n, mode) for n in (1, 2, 3, 4, 5, 6, 8, 12, 16)
         for mode in MODES if n > 1 or mode != "churn"]
SMALL += [(4096, live, mode) for live in (1, 2, 4, 8)
          for mode in ("ready", "mixed", "pause", "inspect")]
LANGUAGES = ("villanelle", "rust")
LAYOUTS = ("scan", "saved", "indexed")


def capacity(n):
    return max(4, 1 << (n - 1).bit_length()) if n else 0


def growth(n, live, mode):
    """Predict growth of the one initially empty heap that can gain entries."""
    if mode == "pause":
        return live  # All ready jobs become eligible on the first event.
    if mode not in ("mixed", "sparse"):
        return 0
    words = inputs(n, live, mode)[-1]
    active = {}
    largest = 0
    for i in range(1, len(words), 3):
        op, s, arg = words[i:i + 3]
        if mode == "sparse":
            if op == 1:
                active[s] = arg
            elif op == 2:
                active.pop(s, None)
        elif op == 5:
            active[s] = arg
        elif op == 7:
            active.pop(s, None)
        elif op == 8:
            active = {k: v for k, v in active.items() if v > arg}
        largest = max(largest, len(active))
    return largest


def check_costs(case, language, scan, saved, indexed):
    n, live, mode = case
    calls, high, size, before, after = scan
    assert saved == scan, (case, language, saved, scan)
    if mode not in ("sparse", "churn"):
        assert calls == high == size == 0 and before == after, (case, language, scan)
    if n < 160:
        label = (n - 1) * 9 if language == "villanelle" else 8 * n - 1
        queues = 0 if mode == "sparse" else 1 if mode in ("ready", "delay") else 2
        # The directory starts with one element, the heaps with none.
        # Villanelle doubles any positive capacity. Rust grows these
        # three singleton vectors to at least four on the first push.
        slots = 1 if n == 1 else capacity(n)
        if language == "villanelle":
            slots = 1 << (n - 1).bit_length()
        expected = 200 * slots + label + 96 * n * queues
        assert n == live and before == expected, (case, language, before, expected)

    # Three slot-to-position vectors and one 24-byte entry per heap position.
    populated = 0 if mode == "sparse" else 1 if mode in ("ready", "delay") else 2
    initial = 24 * (1 + populated) * capacity(n)
    extra = capacity(growth(n, live, mode))
    requests = []
    limit = 4
    while limit <= extra:
        requests.append(24 * limit)
        limit *= 2
    expected = (calls + len(requests), high + 24 * extra, size + sum(requests),
                before + initial, after + initial + 24 * extra)
    assert indexed == expected, (case, language, indexed, expected)


def one(directory, script, layout, language, phase, repetitions):
    cmd = (directory / language, str(layout), phase, script.file, str(repetitions))
    result = subprocess.run(cmd, text=True, capture_output=True, timeout=60)
    counted = language.endswith("-counted")
    check.validate(result, script.result, repetitions, counted, phase)
    ns, *data = result.stdout.strip().split(",")
    assert float(ns) > 0
    return float(ns), tuple(map(int, data[:3] + data[-2:]))


def profiles(directory, scripts, layouts=LAYOUTS, validate=check_costs):
    result = {}
    for case, script in scripts.items():
        for layout in range(len(layouts)):
            for language in LANGUAGES:
                for phase in ("work", "full"):
                    _, cost = one(directory, script, layout, language + "-counted", phase, 1)
                    result[case, layout, language, phase] = cost
        for language in LANGUAGES:
            validate(case, language, *(result[case, i, language, "work"] for i in range(len(layouts))))
    return result


def write(path, fields, rows):
    with path.open("x") as stream:
        writer = csv.writer(stream, lineterminator="\n")
        writer.writerow(fields)
        writer.writerows(rows)


def run(directory, args, workloads, swing=None):
    layouts = swing.LAYOUTS if swing else LAYOUTS
    build_script = swing.prepare if swing else prepare
    validate = swing.check_costs if swing else check_costs
    measured = args.results
    measured.mkdir(parents=True)
    env = {"trials": args.trials, "repetitions": args.repetitions, "steps": STEPS,
           "seed": args.seed, "before": v2_measure.environment(check.HERE)}
    if swing:
        swing.verify()
    else:
        verify()
    compiler = args.vn2.resolve()
    program = check.HERE / ("swing.rails" if swing else "heads.rails")
    checked = v2_measure.run(compiler, "check", program).stdout
    tested = v2_measure.run(compiler, "test", program).stdout
    count = 183 if swing else 124
    assert " 0 failures" in checked and f"{count} of them compared with the erased semantics, 0 failures" in tested
    env["build"] = [checked.strip().splitlines()[-1], tested.strip().splitlines()[-1]]
    check.build(compiler, directory, swing=swing is not None)
    scripts = {case: build_script(directory, *case) for case in workloads}
    assert len(scripts) == len(workloads)
    costs = profiles(directory, scripts, layouts, validate)
    collect(directory, args, scripts, costs, layouts, env, one)


def collect(directory, args, scripts, costs, layouts, env, sample):
    measured = args.results
    print(len(costs), "allocation measurements", flush=True)
    samples = {key: [] for key in costs}
    randomizer = random.Random(args.seed)
    trials = []
    for trial in range(args.trials):
        cases = list(samples)
        randomizer.shuffle(cases)
        for key in cases:
            case, layout, language, phase = key
            ns, _ = sample(directory, scripts[case], layout, language, phase, args.repetitions)
            trials.append((trial, *case, layouts[layout], language, phase, ns))
            if trial:
                samples[key].append(ns)
        print("round", trial, len(cases), "checked samples", flush=True)
    env["after"] = v2_measure.environment(check.HERE)
    columns = ["peak_tubes", "live", "mode", "layout", "language", "phase"]
    write(measured / "trials.csv", ["trial", *columns, "ns"], trials)
    rows = []
    for key, times in samples.items():
        case, layout, language, phase = key
        script = scripts[case]
        assert len(times) == args.trials - 1
        rows.append((*case, layouts[layout], language, phase, median(times),
                     *costs[key], *script.result))
    write(measured / "summary.csv", [*columns, "ns", "calls", "peak_extra", "requested",
                                    "before", "after", "digest", "final"], rows)
    (measured / "environment.json").write_text(json.dumps(env, indent=2) + "\n")
    print(len(trials), "timings", len(rows), "medians")


if __name__ == "__main__":
    parser = ArgumentParser(description=__doc__)
    parser.add_argument("vn2", type=Path)
    parser.add_argument("results", type=Path)
    parser.add_argument("--trials", type=int, default=14)
    parser.add_argument("--repetitions", type=int, default=3)
    parser.add_argument("--seed", type=int, default=1)
    parser.add_argument("--small", action="store_true", help="time small populations and returns to them")
    options = parser.parse_args()
    assert options.trials >= 2 and options.repetitions >= 1
    with tempfile.TemporaryDirectory(prefix="tube-heads-") as work:
        run(Path(work), options, SMALL if options.small else CASES)
