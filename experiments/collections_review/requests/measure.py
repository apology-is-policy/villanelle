"""Measure moves, cancellations and sends in a fixed population of waiting clients."""

from dataclasses import dataclass
from functools import lru_cache
from pathlib import Path
import struct
import sys
import tempfile

import check as native

CHURN = 4096
MASK = (1 << 64) - 1
SHAPES = [(1, 1), (8, 1), (8, 8), (64, 1), (64, 8), (64, 64),
          (1024, 8), (1024, 64), (1024, 256), (1024, 1024),
          (4096, 1), (4096, 64), (4096, 256), (4096, 512),
          (4096, 1024), (4096, 2048), (4096, 4096), (65536, 64)]
TRACES = [(n, a, "random") for n, a in SHAPES]
TRACES += [(n, a, order) for n, a in [(1024, 64), (4096, 1024), (4096, 4096)]
           for order in ("round", "hot")]
OPERATIONS = ("move", "abandon", "send")
WORKLOADS = [(n, a, order, op) for n, a, order in TRACES for op in OPERATIONS]
CASES = {f"{layout} {n} {a} {order} {op} {phase}": (layout, n, a, order, op, phase)
         for n, a, order, op in WORKLOADS
         for phase in ("cycle", "full") for layout in native.LAYOUTS}


@dataclass(frozen=True)
class Work:
    words: tuple
    digest: int
    remaining: int
    direct_swaps: int
    packed_swaps: int


@lru_cache(maxsize=None)
def prepare(n, active, order):
    assert 0 < active <= n <= 65536 and n % active == 0
    assert order in ("random", "round", "hot")
    clients = list(range(n // active - 1, n, n // active))
    words = []
    state = 1729
    digest = direct = packed = 0
    last = clients[-1]
    for i in range(CHURN):
        state = (state * 6364136223846793005 + 1442695040888963407) & MASK
        rank = (state >> 32) % active
        if order == "round":
            rank = i % active
        elif order == "hot" and i % 16:
            rank = 0
        client = clients[rank]
        words.append(client)
        digest = (digest * 257 + client + 1) & MASK
        # Count only exchanges of distinct positions. The direct and
        # boxed tables swap twice. Packed appends the replacement.
        if client != n - 1:
            direct += 2
        if client != last:
            packed += 1
        last = client
    return Work(tuple(words), digest, sum(i + 1 for i in clients), direct, packed)


def check(case, repetitions, fields):
    _, n, active, order, _, _ = CASES[case]
    trace = prepare(n, active, order)
    a, b = trace.digest, trace.remaining
    assert tuple(map(int, fields)) == (0, a, b, repetitions * a & MASK, repetitions * b & MASK), (
        case, fields)


def run(directory):
    @lru_cache(maxsize=None)
    def events(n, active, order):
        path = directory / f"{n}-{active}-{order}.bin"
        path.write_bytes(struct.pack(f"<{CHURN}I", *prepare(n, active, order).words))
        return path

    def arguments(case, repetitions):
        layout, n, active, order, op, phase = CASES[case]
        return (layout, str(n), str(active), str(OPERATIONS.index(op)), phase,
                str(events(n, active, order)), str(repetitions))

    native.v2_measure.main(__doc__, native.HERE, "service.rails", "driver.c", "service.rs",
                           list(CASES), arguments, check, 5)


if __name__ == "__main__":
    with tempfile.TemporaryDirectory(prefix="request-traces-") as work:
        run(Path(work))
