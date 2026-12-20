"""Time the tube candidates with the same commands and a separate allocation probe."""
from argparse import ArgumentParser
import csv
from dataclasses import dataclass
import json
from pathlib import Path
import random
from statistics import median
import subprocess
import tempfile

import churn_check as check
from churn_check import v2_measure

LANGUAGES = ("villanelle", "rust")
LAYOUTS = ("combined", "separate", "indirect")
SHAPES = [(n, n) for n in (1, 8, 32, 64, 128, 159, 160, 161, 1024, 4096)]
SHAPES += [(160, 8), (1024, 16), (4096, 64), (4096, 256)]
CASES = [(n, live, mode) for n, live in SHAPES
         for mode in ("mixed", "hot", "churn", "wide") if live > 1 or mode == "mixed"]
STEPS = 2048


@dataclass(frozen=True)
class Script:
    file: Path
    result: tuple
    replacements: int
    misses: int


def prepare(directory, n, live, mode):
    """Keep the original default tube. Remove other tubes by stable number."""
    assert 0 < live <= n and n % live == 0
    stride = n // live
    order = list(range(n))
    ids = list(range(n))
    pauses = [0] * n
    commands = []
    digest = replacements = misses = 0

    def remove(slot):
        at = order.index(slot)
        last = order.pop()
        if last != slot:
            order[at] = last

    for slot in range(n):
        if slot % stride:
            remove(slot)
    # This model chooses a surviving slot first. The two measured
    # programs receive only its current name, including after a rename.
    state = 0x3e1a60d99b769ca1
    for i in range(STEPS):
        state = (state * 6364136223846793005 + 1442695040888963407) & check.MASK
        word = state >> 32
        first = mode == "hot" and i % 16 != 0
        event = i // 16 if mode == "hot" else i
        change = live > 1 and not first and event % (2 if mode == "churn" else 8) == 0
        digest = digest * 257 & check.MASK
        if not first and event % 8 == 3:
            commands.append(4 * n)
            misses += 1
            continue
        slot = 0 if first else (word % live) * stride
        if change and not slot:
            slot = (1 + word % (live - 1)) * stride
        commands.append(2 * ids[slot] + int(change))
        if change:
            replacements += 1
            remove(slot)
            order.append(slot)
            ids[slot] = slot if ids[slot] >= n else slot + n
            pauses[slot] = 0
        else:
            pauses[slot] += 1
        digest = (digest + (slot + 1) * 65537 + pauses[slot]) & check.MASK
    final = 0
    assert len(order) == live and sorted(order) == list(range(0, n, stride))
    for slot in order:
        final = (final * 257 + (ids[slot] + 1) * 65537 + pauses[slot]) & check.MASK
    path = directory / f"{n}-{live}-{mode}.bin"
    width = 199 if mode == "wide" else 7
    names = ["default"] + [f"t{i:0{width}d}" for i in range(1, 2 * n + 1)]
    check.encode(path, n, stride, names, commands)
    return Script(path, (digest, final), replacements, misses)


def capacity(n):
    return max(4, 1 << (n - 1).bit_length()) if n else 0


def allocation_check(case, script, layout, language, costs):
    n, live, mode = case
    calls, high, size, before, after = costs
    # Below the index threshold predict all costs during the command loop.
    if n < 160:
        label = 200 if mode == "wide" else 8
        nul = int(language == "villanelle")
        boxed = layout == 2
        pointer = 16 if nul else 8
        unit = 32 + 8 + (pointer if boxed else 160)
        state = 160 if boxed else 0
        free = n - live
        old = unit * capacity(n) + 8 * capacity(free)
        old += (label + state + nul) * live + 7 - label
        new = capacity(free + int(script.replacements > 0))
        growth = new > capacity(free)
        delta = (new - capacity(free)) * 8
        expected = (script.replacements * (1 + boxed) + growth, delta,
                    script.replacements * (label + state + nul) + 8 * new * growth,
                    old, old + delta)
        assert costs == expected, (case, layout, language, costs, expected)
    assert before > 0 and after > 0 and size >= high >= after - before
    if not script.replacements:
        assert calls == high == size == 0 and after == before

def one(directory, script, layout, language, phase, repetitions):
    cmd = (directory / language, str(layout), phase, script.file, str(repetitions))
    result = subprocess.run(cmd, text=True, capture_output=True, timeout=60)
    counted = language.endswith("-counted")
    check.validate(result, script.result, repetitions, counted, phase)
    ns, *data = result.stdout.strip().split(",")
    assert float(ns) > 0
    return float(ns), tuple(map(int, data[:3] + data[-2:]))


def profiles(directory, scripts):
    result = {}
    for case, script in scripts.items():
        for layout in range(3):
            for language in LANGUAGES:
                for phase in ("work", "full"):
                    _, cost = one(directory, script, layout, language + "-counted", phase, 1)
                    if phase == "work":
                        allocation_check(case, script, layout, language, cost)
                    result[case, layout, language, phase] = cost
    return result


def write(path, fields, rows):
    with path.open("x") as stream:
        writer = csv.writer(stream, lineterminator="\n")
        writer.writerow(fields)
        writer.writerows(rows)


def run(directory, args):
    measured = args.results
    measured.mkdir(parents=True)
    env = {"trials": args.trials, "repetitions": args.repetitions, "steps": STEPS,
           "seed": args.seed, "before": v2_measure.environment(check.HERE)}
    env["build"] = v2_measure.build(args.vn2.resolve(), check.HERE, "churn.rails",
                                   "churn.c", "churn.rs", directory)
    scripts = {case: prepare(directory, *case) for case in CASES}
    costs = profiles(directory, scripts)
    print(len(costs), "allocation measurements", flush=True)
    samples = {key: [] for key in costs}
    randomizer = random.Random(args.seed)
    trials = []
    for trial in range(args.trials):
        cases = list(samples)
        randomizer.shuffle(cases)
        for key in cases:
            case, layout, language, phase = key
            ns, _ = one(directory, scripts[case], layout, language, phase, args.repetitions)
            trials.append((trial, *case, LAYOUTS[layout], language, phase, ns))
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
        rows.append((*case, LAYOUTS[layout], language, phase, median(times),
                     *costs[key], script.replacements, script.misses, *script.result))
    write(measured / "summary.csv", [*columns, "ns", "calls", "peak_extra", "requested",
                                    "before", "after", "replaced", "missed", "digest", "final"], rows)
    (measured / "environment.json").write_text(json.dumps(env, indent=2) + "\n")
    print(len(trials), "timings", len(rows), "medians")


if __name__ == "__main__":
    parser = ArgumentParser(description=__doc__)
    parser.add_argument("vn2", type=Path)
    parser.add_argument("results", type=Path)
    parser.add_argument("--trials", type=int, default=14)
    parser.add_argument("--repetitions", type=int, default=5)
    parser.add_argument("--seed", type=int, default=1)
    options = parser.parse_args()
    assert options.trials >= 2 and options.repetitions >= 1
    with tempfile.TemporaryDirectory(prefix="tube-study-") as work:
        run(Path(work), options)
