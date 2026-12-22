"""Cross the scheduling threshold repeatedly on the same live slots."""
from argparse import ArgumentParser
from pathlib import Path
import sys
import tempfile

import check
import compare
import measure
from measure import capacity
from replay import Script, STEPS, reference

LAYOUTS = (*measure.LAYOUTS, "drop_two", "drop_one")
SHAPES = [(3, 3), (8, 8), (160, 3), (4096, 3)]
CASES = [(peak, high, f"{low}-{gap}") for peak, high in SHAPES
         for low in (1, 2) for gap in (0, 16, 128)]


def verify():
    good = bad = 0
    for *args, want in check.examples(swing=True):
        result = reference(*args, swing=True)
        assert result == want, (args, result, want)
        good += result is not None
        bad += result is None
    assert (good, bad) == (78, 105)
    print(good, "accepted", bad, "refused")


def plan(high, mode):
    low, gap = map(int, mode.split("-"))
    assert 1 <= low <= 2 < high and gap >= 0
    cycles = STEPS // (4 * (high - low) + 2 * gap)
    assert cycles
    return low, gap, cycles


def inputs(peak, high, mode):
    low, gap, cycles = plan(high, mode)
    names = ["default"] + [f"t{i:07d}" for i in range(1, peak)]
    words = [3]

    def change(n, count):
        for i in range(count):
            words.extend((1, i % n, peak + len(words)))

    for _ in range(cycles):
        for s in reversed(range(low, high)):
            words.extend((10, s, 0))
        change(low, gap)
        for s in range(low, high):
            words.extend((11, s, 0, 1, s, s + 1, 3, s, (s + 1) // 2))
        change(high, gap)
    change(high, STEPS - len(words) // 3)
    assert len(words) == 1 + STEPS * 3
    return peak, high, names, words


def prepare(directory, peak, high, mode):
    args = inputs(peak, high, mode)
    result = reference(0, *args, swing=True)
    assert result is not None
    path = directory / f"{peak}-{high}-{mode}.bin"
    check.encode(path, *args)
    return Script(path, result)


def costs(peak, high, mode):
    """Allocation requests per rebuild, excluding the common directory."""
    low, _, cycles = plan(high, mode)
    places = capacity(peak)
    entries = capacity(high)
    requests = []
    for count, width, end in [(3, 8, places), (2, 24, entries)]:
        limit = 4
        while limit <= end:
            requests += [width * limit] * count
            limit *= 2
    return low, cycles, requests, 24 * places + 48 * entries


def check_costs(case, language, scan, saved, indexed, drop_two, drop_one):
    peak, high, mode = case
    low, cycles, requests, retained = costs(*case)
    calls, extra, size, before, after = scan
    assert saved == scan, (case, language, saved, scan)
    start = before + 72 * capacity(peak)
    keep = (calls, extra, size, start, after + 72 * capacity(peak))
    assert indexed == keep, (case, language, indexed, keep)
    rebuilt = (calls + cycles * len(requests), size + cycles * sum(requests),
               start, after + retained)
    for cutoff, profile in [(2, drop_two), (1, drop_one)]:
        if low > cutoff:
            assert profile == keep, (case, language, cutoff, profile, keep)
        else:
            assert (profile[0], *profile[2:]) == rebuilt, (case, language, cutoff, profile, rebuilt)
            assert profile[1] >= max(0, profile[4] - start)


def main():
    parser = ArgumentParser(description=__doc__)
    commands = parser.add_subparsers(dest="action", required=True)
    time = commands.add_parser("measure")
    time.add_argument("vn2", type=Path)
    time.add_argument("results", type=Path)
    time.add_argument("--trials", type=int, default=14)
    time.add_argument("--repetitions", type=int, default=5)
    time.add_argument("--seed", type=int, required=True)
    audit = commands.add_parser("compare")
    audit.add_argument("first", type=Path)
    audit.add_argument("second", type=Path)
    audit.add_argument("results", type=Path)
    args = parser.parse_args()
    module = sys.modules[__name__]
    if args.action == "measure":
        assert args.trials >= 2 and args.repetitions >= 1
        with tempfile.TemporaryDirectory(prefix="tube-change-") as work:
            measure.run(Path(work), args, CASES, swing=module)
    else:
        verify()
        compare.compare(args.first, args.second, args.results, CASES, swing=module)


if __name__ == "__main__":
    main()
