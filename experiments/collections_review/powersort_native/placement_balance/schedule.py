"""Generate reproducible cyclic method orders for the checked owning-row sorter."""
import itertools
import random
import sys

METHODS = 6
RING = 6
REPEATS = 3
CASES = ((32768, 5, 0), (32768, 5, 1), (32768, 4, 0), (32768, 0, 0))
# Indices into the complete method table in the one linked executable.
FIVE = (1, 0, 3, 4, 5)
SIX = tuple(range(METHODS))


def euler_cycle(rng):
    # Every vertex has all six outgoing edges including its loop.
    outgoing = [list(range(METHODS)) for _ in range(METHODS)]
    for targets in outgoing:
        rng.shuffle(targets)
    path, reversed_tour = [rng.randrange(METHODS)], []
    while path:
        if outgoing[path[-1]]:
            path.append(outgoing[path[-1]].pop())
        else:
            reversed_tour.append(path.pop())
    cycle = list(reversed(reversed_tour))[1:]
    assert sorted(zip(cycle[-1:] + cycle[:-1], cycle)) == list(itertools.product(SIX, repeat=2))
    return cycle


def write_case(rng, mode, n, pattern, down):
    blocks = []
    for repeat in range(REPEATS):
        cycle = euler_cycle(rng)
        # Each pair occupies each ring slot exactly once per repeat, independently
        # of the randomly chosen cycle, method names or iteration order.
        offsets = list(range(RING))
        rng.shuffle(offsets)
        for offset in offsets:
            seq = cycle[offset:] + cycle[:offset]
            blocks.append((2, repeat, offset, seq[-1], seq))
    for label, methods in enumerate((FIVE, SIX)):
        # Exactly three full rotations of each method at every within-case slot.
        for r in range(3 * len(methods)):
            off = (r + pattern + down) % len(methods)
            seq = methods[off:] + methods[:off]
            blocks.append((label, r // len(methods), off, seq[-1], seq))
    rng.shuffle(blocks)
    for label, repeat, phase, pred, sequence in blocks:
        print(mode, n, pattern, down, label, repeat, phase, -1, pred)
        for slot, method in enumerate(sequence):
            print(mode, n, pattern, down, label, repeat, phase, slot, method)


def main():
    rng = random.Random(211219)
    # Both allocation disciplines replay byte-identical schedules; order their
    # execution independently of which ELF object occupies the selected address.
    fixtures = ((4096, 3, 0), (4096, 4, 1), (32768, 5, 0)) if "--x86" in sys.argv else CASES
    cases = list(itertools.product((0, 1), fixtures))
    rng.shuffle(cases)
    for mode, (n, pattern, down) in cases:
        per_case = random.Random(83717 + pattern * 10 + down)
        write_case(per_case, mode, n, pattern, down)


if __name__ == "__main__":
    main()
