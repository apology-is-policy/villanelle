"""Measure a fixed population waiting on overlapping sets of tubes."""

from dataclasses import dataclass
from functools import lru_cache
from pathlib import Path
import struct
import sys
import tempfile

import check as native

CHURN = 4096
MASK = (1 << 64) - 1
# Clients, tubes, watches per client, whether every client watches tube zero.
SHAPES = [(n, 1, 1, False) for n in (8, 64, 1024, 4096)]
SHAPES += [(n, 2, 2, False) for n in (8, 32, 64, 256, 1024, 4096)]
SHAPES += [(64, 8, 2, False), (1024, 8, 2, False), (1024, 64, 4, False),
           (4096, 8, 8, False), (4096, 512, 2, False)]
SHAPES += [(64, 8, 2, True), (1024, 128, 2, True), (4096, 512, 2, True),
           (4096, 64, 4, True)]
WORKLOADS = [(n, t, fan, shared, mode) for n, t, fan, shared in SHAPES
             for mode in ("take", "mixed", "withdraw", "default")
             if shared or mode != "default"]
CASES = {f"{layout} {n} {t} {fan} {int(shared)} {mode} {phase}":
         (layout, n, t, fan, shared, mode, phase)
         for n, t, fan, shared, mode in WORKLOADS
         for phase in ("cycle", "full")
         for layout in native.LAYOUTS}


@dataclass
class Work:
    words: list
    digest: int
    probes: int
    moves: int


@lru_cache(maxsize=None)
def prepare(n, t, fan, shared, mode):
    watches = []
    lines = [[] for _ in range(t)]
    for client in range(n):
        if shared:
            row = [0] + [1 + (client + i) % (t - 1) for i in range(fan - 1)]
        else:
            row = [(client + i) % t for i in range(fan)]
        watches.append(row)
        for tube in row:
            lines[tube].append(client)
    cursors = [0] * t
    words = []
    state = 1729
    digest = probes = moves = 0
    for i in range(CHURN):
        state = (state * 6364136223846793005 + 1442695040888963407) & MASK
        pick = state >> 32
        if mode == "withdraw" or (mode == "mixed" and i % 16 == 0):
            client = pick % n
            source = t + client
        else:
            source = 0 if mode == "default" else pick % t
            chosen = lines[source]
            selected = cursors[source] % len(chosen)
            client = chosen[selected]
            cursors[source] = selected + 1
        words.append(source)
        digest = (digest * 257 + client + 1) & MASK
        for tube in watches[client]:
            line = lines[tube]
            if source == tube:
                at = selected
            else:
                at = line.index(client)
                probes += at + 1
            if at + 1 != len(line):
                moves += 1
                line[at] = line[-1]
            line[-1] = client
    for cursor, line in zip(cursors, lines):
        digest = ((digest * 257 + cursor) * 257 + len(line)) & MASK
        for client in line:
            digest = (digest * 257 + client + 1) & MASK
    return Work(words, digest, probes, moves)


def check(case, repetitions, fields):
    _, n, t, fan, shared, mode, _ = CASES[case]
    expected = prepare(n, t, fan, shared, mode).digest
    assert tuple(map(int, fields)) == (0, expected, repetitions * expected & MASK), (case, fields)


def run(directory):
    @lru_cache(maxsize=None)
    def events(n, t, fan, shared, mode):
        path = directory / f"{n}-{t}-{fan}-{int(shared)}-{mode}.bin"
        words = prepare(n, t, fan, shared, mode).words
        path.write_bytes(struct.pack(f"<{len(words)}I", *words))
        return path

    def arguments(case, repetitions):
        layout, n, t, fan, shared, mode, phase = CASES[case]
        return (layout, str(n), str(t), str(fan), str(int(shared)), phase,
                str(events(n, t, fan, shared, mode)), str(repetitions))

    native.v2_measure.main(__doc__, native.HERE, "service.rails", "driver.c", "service.rs",
                           list(CASES), arguments, check, 5)


if __name__ == "__main__":
    with tempfile.TemporaryDirectory(prefix="watches-traces-") as work:
        run(Path(work))
