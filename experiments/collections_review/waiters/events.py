"""Audit the trace generator independently with a slot-to-position dictionary."""

from collections import Counter
import measure


def verify(n, stride, mode):
    work = measure.prepare(n, stride, mode)
    assert len(work.words) == n + 2 * measure.CHURN
    line = []
    pos = {}
    counts = Counter()
    digest = cursor = moved = probes = 0
    state = 1729
    for i, word in enumerate(work.words):
        digest *= 257
        if word % 2:
            slot = word // 2
            assert slot not in pos
            if i < n:
                assert slot + 1 == (i + 1) * stride
            else:
                assert (i - n) % 2 == 1 and slot == last
            pos[slot] = len(line)
            line.append(slot)
        else:
            assert len(line) == n and i >= n and (i - n) % 2 == 0
            state = (state * 6364136223846793005 + 1442695040888963407) % (1 << 64)
            if word == 0:
                at = cursor % len(line)
                cursor = at + 1
                counts["take"] += 1
            else:
                assert word == 2 * stride * (1 + (state >> 32) % n)
                at = pos[word // 2 - 1]
                probes += at + 1
                counts["withdraw"] += 1
                if mode == "mixed":
                    assert (i - n) % 32 == 0
            last = line[at]
            assert pos.pop(last) == at
            tail = line.pop()
            if at < len(line):
                moved += 1
                line[at] = tail
                pos[tail] = at
            digest += last + 1
        digest %= 1 << 64
    assert len(line) == len(pos) == n
    assert counts["take"] + counts["withdraw"] == 4096
    assert counts["withdraw"] == {"take": 0, "mixed": 256, "withdraw": 4096}[mode]
    assert (probes, moved) == (work.probes, work.moves)
    for value in [cursor] + [slot + 1 for slot in line]:
        digest = (digest * 257 + value) % (1 << 64)
    assert digest == work.digest
    return probes, moved


def main():
    kinds = Counter()
    for n, stride in measure.SIZES:
        for mode in ("take", "mixed", "withdraw"):
            probes, moved = verify(n, stride, mode)
            print(n, stride, mode, probes, "probes", moved, "tail moves")
            kinds[mode] += 1
    assert kinds == {"take": 13, "mixed": 13, "withdraw": 13}
    assert len(measure.CASES) == 117


if __name__ == "__main__":
    main()
