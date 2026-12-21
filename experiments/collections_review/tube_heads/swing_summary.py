"""Audit the scheduling thresholds and the two population windows."""
from pathlib import Path
import sys

import bulk
import measure
import population_trials as stages
import report
import swing
import swing_bulk


def costs(folder, cases, layouts):
    table = report.read(folder / "costs.csv", [case for case in cases for _ in layouts])
    table_rows = iter(table)
    profiles = {}
    for case in cases:
        for i, layout in enumerate(layouts):
            row = next(table_rows)
            assert row["layout"] == layout
            for lang in measure.LANGUAGES:
                keys = "calls", "peak_extra", "requested", "before", "after"
                work = tuple(int(row[f"{lang}_work_{k}"]) for k in keys)
                full = tuple(int(row[f"{lang}_full_{k}"]) for k in keys[:3])
                assert min(work) >= 0 and min(full) > 0
                assert work[2] >= work[1] >= work[4] - work[3]
                assert full[0] >= work[0] and full[2] >= work[2]
                assert full[2] >= full[1] >= work[3] + work[1]
                profiles[case, i, lang, "work"] = work
                profiles[case, i, lang, "full"] = (*full, 0, 0)
    print(folder.name, len(profiles), "allocation profiles")
    return profiles


def movement(folder):
    writes = iter(report.read(folder / "logical.csv", [
        case for case in swing.CASES for _ in ("work", "full") for _ in swing.LAYOUTS]))
    bulk_bytes = swing_bulk.read(folder / "bulk.csv", 6, "memmove_bytes")
    fills = swing_bulk.read(folder / "rebuild.csv", 6, "memset_bytes")
    records = []
    for case in swing.CASES:
        for phase in ("work", "full"):
            common = {}
            for layout in swing.LAYOUTS:
                row = next(writes)
                assert (row["layout"], row["phase"]) == (layout, phase)
                counts = {k: int(v) for k, v in list(row.items())[5:]}
                for lang in measure.LANGUAGES:
                    key = (*map(str, case), layout, lang, phase)
                    amounts = bulk_bytes.pop(key)
                    other = bulk.verify(case, phase, layout, lang, amounts, counts, None)
                    assert common.setdefault(lang, other) == other
                    positions, filled = fills.pop(key)
                    assert positions == counts["initial_position_bytes"] and filled >= 0
                    records.append((*key, positions, filled))
    assert not fills and not bulk_bytes
    print(len(records), "optimized profiles and corresponding logical counts")
    print("extra fill bytes per rebuild", swing_bulk.check_fills(records))


def run(root):
    cycles = root / "swing"
    population = root / "population"
    movement(cycles)
    data = costs(cycles, swing.CASES, swing.LAYOUTS)
    for case in swing.CASES:
        for lang in measure.LANGUAGES:
            swing.check_costs(case, lang, *(data[case, i, lang, "work"]
                                            for i in range(len(swing.LAYOUTS))))
    stages.verify_costs(costs(population, stages.CASES, measure.LAYOUTS))
    for n in (1, 2):
        name = f"times-{n}.csv"
        table = report.read(cycles / name, swing.CASES)
        for phase in ("work", "full"):
            report.summary(f"cycles {n}", table, phase, swing.LAYOUTS)
        for low in (1, 2):
            subset = [r for r in table if r["mode"].startswith(f"{low}-")]
            report.summary(f"low {low} run {n}", subset, "work", swing.LAYOUTS)
        table = report.read(population / name, stages.CASES)
        for window in stages.WINDOWS:
            subset = [r for r in table if r["mode"].endswith("-" + window)]
            report.summary(f"{window} {n}", subset, "work")
        report.summary(f"population {n}", table, "full")


if __name__ == "__main__":
    run(Path(sys.argv[1]) if len(sys.argv) > 1 else Path(__file__).with_name("results"))
