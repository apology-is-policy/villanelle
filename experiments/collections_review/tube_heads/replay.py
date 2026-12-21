"""Reference results and event streams for cross-tube scheduling."""
from argparse import ArgumentParser
from dataclasses import dataclass
import re
import subprocess
import tempfile
from pathlib import Path

import check

MASK = (1 << 64) - 1
STEPS = 1024
MODES = {"inspect": 3, "ready": 1, "delay": 2, "mixed": 3, "sparse": 0,
         "hot": 3, "pause": 4, "churn": 3}
SHAPES = [(n, n) for n in (1, 4, 8, 16, 32, 64, 128, 160, 256, 1024, 4096)]
SHAPES += [(1024, 16), (4096, 64)]
CASES = [(n, live, mode) for n, live in SHAPES for mode in MODES
         if live > 1 or mode != "churn"]


@dataclass
class Tube:
    ready: int = -1
    delayed: int = -1
    paused: int = -1
    waiting: int = 0


def mix(value, *parts):
    for part in parts:
        value = (value * 257 + part) & MASK
    return value


def reference(kind, n, stride, names, words, swing=False):
    """Use one table of live slots and a separate listing."""
    if (kind not in range(5 if swing else 3) or not 1 <= n <= 65536
            or stride <= 0 or (swing and stride > n) or len(names) < n
            or names[0] != "default" or len(set(names[:n])) != n or len(words) % 3 != 1
            or words[0] not in range(6)):
        return None
    if any(not re.fullmatch(r"(?!-)[a-zA-Z0-9$()+./;_-]{1,200}", s) for s in names[:n]):
        return None

    mode = words[0]
    # For a changing population, stride gives the number initially live.
    order = list(range(stride if swing else n))
    tubes = {s: Tube(s + 1 if mode in (1, 3, 4, 5) else -1,
                     (s + 1) // 2 if mode in (2, 3, 4) else -1,
                     s + 1 if mode == 4 else -1, int(mode in (1, 3, 4)))
             for s in (order if swing else range(0, n, stride))}

    def drop(slot):
        at = order.index(slot)
        order[at] = order[-1]
        order.pop()

    if not swing:
        for s in range(n):
            if s not in tubes:
                drop(s)
    digest = 0
    for i in range(1, len(words), 3):
        op, s, arg = words[i:i + 3]
        if op == 8:
            for t in tubes.values():
                if t.paused <= arg:
                    t.paused = -1
        elif swing and op == 10:
            if not s or s != order[-1] or arg:
                return None
            del tubes[order.pop()]
        elif swing and op == 11:
            if s != len(order) or s >= n or arg:
                return None
            order.append(s)
            tubes[s] = Tube()
        elif op:
            if s not in tubes:
                return None
            t = tubes[s]
            if op == 1:
                t.ready, t.waiting = arg, 1
            elif op == 2:
                t.ready = -1
            elif op == 3:
                t.delayed = arg
            elif op == 4:
                t.delayed = -1
            elif op == 5:
                t.paused = arg
            elif op == 6 and arg <= 1:
                t.waiting = arg
            elif op == 7:
                t.paused = -1
            elif not swing and op == 9 and s:
                drop(s)
                tubes[s] = Tube()
                order.append(s)
            else:
                return None

        # List order breaks ties for the first delay and the first pause.
        # A ready job uses its ID even if the slot has moved in the list.
        ready = delayed = paused = None
        for position, slot in enumerate(order):
            t = tubes[slot]
            if t.ready >= 0 and t.waiting and t.paused < 0:
                item = (t.ready, 2 * (slot + 1), slot)
                if ready is None or item < ready:
                    ready = item
            if t.delayed >= 0 and (delayed is None or t.delayed < delayed[0]):
                delayed = (t.delayed, position, slot)
            if t.paused >= 0 and (paused is None or t.paused < paused[0]):
                paused = (t.paused, position, slot)
        for choice in (ready, delayed, paused):
            if choice is None:
                digest = mix(digest, 0)
            else:
                rank, tie, slot = choice
                digest = mix(digest, slot + 1, rank, tie)
    final = 0
    assert len(order) == len(tubes) and set(order) == tubes.keys()
    for s in order:
        t = tubes[s]
        final = mix(final, s + 1, t.waiting, 1 + t.ready, 1 + t.delayed, 1 + t.paused)
    return digest, final


def inputs(n, live, mode):
    assert 0 < live <= n and n % live == 0
    stride = n // live
    names = ["default"] + [f"t{s:07d}" for s in range(1, n)]
    words = [MODES[mode]]
    state = 0x3e1a60d99b769ca1
    for i in range(STEPS):
        state = (state * 6364136223846793005 + 1442695040888963407) & MASK
        word = state >> 32
        slot = (word % live) * stride
        if mode == "inspect":
            change = 0, 0, 0
        elif mode in ("ready", "delay"):
            # Move the best remaining rank behind the others each time.
            change = 1 if mode == "ready" else 3, (i % live) * stride, n + i + 1
        elif mode == "hot":
            change = 1, 0 if i % 16 else slot, i % 2
        elif mode == "sparse":
            # At most one ready job per sixteen slots, none delayed.
            target = ((word % live) // 16 * 16) * stride
            change = 2 if i % 4 == 3 else 1, target, word >> 16
        elif mode == "pause":
            # First release the entire population. Then release small groups.
            change = (8, 0, n + i) if i % 16 == 0 else (5, slot, n + i)
        elif mode == "churn":
            assert live > 1
            if i % 4 == 0:
                change = 9, (1 + word % (live - 1)) * stride, 0
            else:
                change = (3 if i % 4 == 1 else 1), slot, word >> 16
        else:
            assert mode == "mixed"
            op = (1, 3, 5, 6, 1, 2, 4, 8, 1, 0, 3, 6, 7, 3, 2, 8)[i % 16]
            arg = (word >> 16) % (2 if op == 6 else 2 * live)
            change = op, slot, arg
        words.extend(change)
    assert len(words) == 1 + STEPS * 3
    return n, stride, names, words


@dataclass(frozen=True)
class Script:
    file: Path
    result: tuple


def prepare(directory, n, live, mode):
    args = inputs(n, live, mode)
    result = reference(0, *args)
    assert result is not None, (n, live, mode)
    path = directory / f"{n}-{live}-{mode}.bin"
    check.encode(path, *args)
    return Script(path, result)


def verify():
    good = bad = 0
    for kind, peak, stride, names, words, expected in check.examples():
        result = reference(kind, peak, stride, names, words)
        assert expected == result, (kind, peak, stride, names, words, expected, result)
        good += result is not None
        bad += result is None
    assert (good, bad) == (72, 52)
    names = ["default", "A"]
    for name in ("-", "-bad", "", "t" * 201, "é", "a?", "a\n"):
        assert reference(0, 2, 1, ["default", name], [0]) is None
    for name in ("_$()+./;-", "t" * 200):
        assert reference(0, 2, 1, ["default", name], [0]) == reference(0, 2, 1, names, [0])
    print(good, "accepted", bad, "refused and nine name checks")


def compare(directory, scripts):
    comparisons = 0
    for script in scripts:
        for name in ("rust", "villanelle", "rust-counted", "villanelle-counted"):
            for kind in range(3):
                command = (directory / name, str(kind), "work", script.file, "2")
                output = subprocess.run(command, timeout=60, capture_output=True, text=True)
                check.validate(output, script.result, 2, name.endswith("-counted"), "work")
                comparisons += 1
    assert comparisons == 1236
    print(comparisons, "comparisons", comparisons * STEPS * 2, "events")


if __name__ == "__main__":
    parser = ArgumentParser(description=__doc__)
    parser.add_argument("vn2", type=Path, nargs="?")
    compiler = parser.parse_args().vn2
    verify()
    with tempfile.TemporaryDirectory(prefix="tube-inputs-") as work:
        scripts = [prepare(Path(work), *case) for case in CASES]
        assert len({s.file for s in scripts}) == len(scripts) == 103
        print(len(scripts), "workloads", len(scripts) * STEPS, "events")
        if compiler:
            check.build(compiler.resolve(), Path(work))
            compare(Path(work), scripts)
