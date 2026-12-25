"""What the generic heap pays for moving its items by exchanges: three heaps
in Rust (`queue.rs`), doing the work of `measure.py`.

`heap` is the study's own heap, `swaps` the generic heap of
`swap_heap.rails` written again in Rust, and `held` is `swaps` with the
moving item held in a name, which asks that an item is `Copy`, as the heap
of the library is. (In results/apple-m2-library/held.csv, `library` is
`swaps`: it was the library's heap then.) Each case is run in 13 shuffled
rounds of 8 calls, the first round is discarded, and the medians are
written to RESULTS/held.csv.

Usage (from the repository root):
    python3 -B experiments/collections_review/job_queue/held.py RESULTS
"""
import csv
from pathlib import Path
import random
import statistics
import subprocess
import sys
import tempfile

HERE = Path(__file__).resolve().parent
STRUCTURES = ("heap", "swaps", "held")
CASES = [(pattern, steady) for pattern in ("random", "equal") for steady in (16, 1024, 65536)]
ROUNDS = 13
CALLS = 8

results = Path(sys.argv[1])
results.mkdir(parents=True, exist_ok=True)
with tempfile.TemporaryDirectory() as build:
    program = Path(build) / "queue"
    subprocess.run(["rustc", "--edition", "2021", "-C", "opt-level=3", "-o", str(program),
                    str(HERE / "queue.rs")], check=True)
    nanos, sums = {}, {}
    for trial in range(ROUNDS):
        order = [(structure, case) for structure in STRUCTURES for case in CASES]
        random.Random(trial).shuffle(order)
        for structure, (pattern, steady) in order:
            fields = subprocess.run([str(program), structure, pattern, str(steady), str(CALLS)],
                                    capture_output=True, text=True, check=True).stdout.split(",")
            sums.setdefault((pattern, steady), set()).add(fields[5])
            if trial:
                nanos.setdefault((structure, pattern, steady), []).append(float(fields[0]))
assert all(len(found) == 1 for found in sums.values()), sums
with (results / "held.csv").open("w", newline="") as out:
    writer = csv.writer(out)
    writer.writerow(["case", "heap_ns", "swaps_ns", "held_ns", "swaps_to_heap",
                     "held_to_heap", "held_to_swaps"])
    for pattern, steady in CASES:
        heap, swaps, held = (statistics.median(nanos[(structure, pattern, steady)])
                               for structure in STRUCTURES)
        row = [f"{pattern} {steady}", f"{heap:.3f}", f"{swaps:.3f}", f"{held:.3f}",
               f"{swaps / heap:.3f}", f"{held / heap:.3f}", f"{held / swaps:.3f}"]
        writer.writerow(row)
        print(" | ".join(row))
