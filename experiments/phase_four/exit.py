"""The exit of phase 4 on one machine: every kernel under `experiments/`,
in the shape that the exit rests on, against the same algorithm and the same
representation in optimized Rust (the author's choice of 3 December 2026).

    python3 -B experiments/phase_four/exit.py run VN2 OUT [KERNEL...]   measure
    python3 -B experiments/phase_four/exit.py table OUT...              tabulate

`run` calls each kernel's `measure.py` (TRIALS in the environment, 7 where it
is not set) with a results directory under OUT. `table` reads them and prints
for each kernel its cases, the geometric mean of their ratios, the worst one
and how many are over 1.2.
"""
import csv
import math
import os
from pathlib import Path
import platform
import subprocess
import sys

EXPERIMENTS = Path(__file__).resolve().parent.parent
# Which cases of a kernel are the exit's, and what they are compared with.
SHAPES = {
    "ordered_bounds": (lambda case: not case.startswith("library_"), "partition_point"),
    "first_match": (lambda case: True, "the same loop"),
    "owned_fold": (lambda case: "(" not in case, "the same loop"),
    "partition": (lambda case: case.startswith("kept "), "a loop that keeps the rest"),
    "stable_ordering": (lambda case: case.startswith("same "), "the same sort"),
    "sequence_storage": (lambda case: case.startswith("bulk "), "split_off and append"),
    "ordered_maps": (lambda case: case.endswith(" tree"), "the same tree"),
    "coroutines": (lambda case: True, "async fn"),
}


def measure(vn2, out, kernels):
    for kernel in kernels or SHAPES:
        for script in sorted((EXPERIMENTS / kernel / "v2").glob("measure*.py")):
            results = Path(out) / kernel / script.stem
            subprocess.run([sys.executable, "-B", str(script), vn2, str(results), "--trials",
                            os.environ.get("TRIALS", "7")], check=True)


def table(out):
    print(f"## {out}\n\n| Kernel | Against | Cases | Mean | Worst | Over 1.2 |")
    print("| --- | --- | ---: | ---: | --- | ---: |")
    for kernel, (belongs, against) in SHAPES.items():
        ratios = {}
        for summary in sorted(Path(out, kernel).rglob("summary.csv")):
            with summary.open() as rows:
                for row in csv.DictReader(rows):
                    v, r = float(row["villanelle_ns"]), float(row["rust_ns"])
                    if belongs(row["case"]) and r > 0:
                        part = summary.parent.relative_to(Path(out, kernel))
                        ratios[f"{part} {row['case']}"] = v / r
        assert ratios, f"{kernel}: no results"
        mean = math.exp(sum(map(math.log, ratios.values())) / len(ratios))
        case = max(ratios, key=ratios.get)
        over = sum(ratio > 1.2 for ratio in ratios.values())
        print(f"| {kernel} | {against} | {len(ratios)} | {mean:.3f} "
              f"| {ratios[case]:.3f} ({case}) | {over} |")
    print()


if __name__ == "__main__":
    command, *rest = sys.argv[1:]
    if command == "run":
        print(platform.platform(), flush=True)
        measure(str(Path(rest[0]).resolve()), rest[1], rest[2:])
    else:
        for directory in rest:
            table(directory)
