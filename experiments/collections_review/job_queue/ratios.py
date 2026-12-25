"""The ratios of the three heaps from the medians that `places.py` wrote on the
hosted machines (results/hosted-held): the geometric mean of the four places of
the code on each machine, and the least and the greatest over the machines.
`library` in those files is the heap by exchanges (`swaps` in the programs
now), which was the library's heap when they were written; `held` is the
library's heap since.

Usage (from the repository root):
    python3 -B experiments/collections_review/job_queue/ratios.py
"""
import json
import math
from pathlib import Path

RESULTS = Path(__file__).resolve().parent / "results" / "hosted-held"
CASES = [f"{pattern} {steady}" for pattern in ("random", "equal") for steady in (16, 1024, 65536)]
PAIRS = [
    ("held / by exchanges, Villanelle", ("held", "villanelle"), ("library", "villanelle")),
    ("held / by exchanges, Rust", ("held", "rust"), ("library", "rust")),
    ("held, Villanelle / Rust", ("held", "villanelle"), ("held", "rust")),
    ("held / study's heap, Villanelle", ("held", "villanelle"), ("heap", "villanelle")),
    ("by exchanges / study's heap, Villanelle", ("library", "villanelle"), ("heap", "villanelle")),
]


def mean(values):
    return math.exp(sum(map(math.log, values)) / len(values))


machines = [json.loads(path.read_text()) for path in sorted(RESULTS.glob("*.json"))]
for title, one, other in PAIRS:
    print(f"\n{title} | " + " | ".join(CASES))
    columns = []
    for case in CASES:
        def of(machine, which):
            return mean(machine["nanoseconds_at_four_places"][f"{which[0]} {case}"][which[1]])
        columns.append([of(machine, one) / of(machine, other) for machine in machines])
    for at, machine in enumerate(machines):
        print(f"{machine['machine']} | " + " | ".join(f"{column[at]:.3f}" for column in columns))
    print("all | " + " | ".join(f"{min(column):.2f} to {max(column):.2f}" for column in columns))
