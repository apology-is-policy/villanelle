"""Check both interpreters on reservation traces and changed kernels."""
from math import gcd
from pathlib import Path
import random
import subprocess
import sys
import tempfile

from measure import LAYOUTS, reference

SOURCE = Path(__file__).with_name("holds.rails")


def scripts():
    for a, b, answer in [(1, 0, "after"), (0, 0, "equal"), (0, 1, "before"),
                         (2, 1, "after"), (1, 2, "before")]:
        yield f"//! run compare_orders({a}, {b}) => done {answer} {{}}"
    rng = random.Random(127)
    for k in range(36):
        n = rng.randrange(1, 24)
        stride = rng.choice([s for s in range(1, n + 1) if gcd(s, n) == 1])
        words = [rng.getrandbits(32) for _ in range(rng.randrange(1, 42))]
        mode = k % 3
        want = reference(words, n, stride, mode)
        for layout in LAYOUTS:
            yield f"//! run {layout}({words}, {n}, {stride}, {mode}) => done done {{{want}}}"


CHANGES = [
    ("(k +% stride) mod live", "(k +% 1) mod live"),
    ("i mod 16 ≠ 0", "i mod 8 ≠ 0"),
    ("mode = 2 → first", "mode = 2 → 0"),
    ("i ÷ 3", "i ÷ 2"),
    ("rows[at].due < rows[best].due", "rows[at].due ≤ rows[best].due"),
    ("¬keep ∨ slot = first", "¬keep ∨ slot ≠ first"),
    ("left.order < right.order", "left.order > right.order"),
    ("left.order > right.order → ■ after", "left.order < right.order → ■ after"),
    ("entry {due, old_entry.order, slot}", "entry {due, slot, slot}"),
    ("rows[slot].due ← due\n│ Δ heap.insert", "rows[slot].due ← 0\n│ Δ heap.insert"),
    ("observe(total, at, rows[at].due)", "observe(total, at, 0)"),
    ("k > 0 ∧ at = 0", "k > 0 ∧ at > len(rows)"),
]


def main(vn):
    controls = """
control compare_orders(a: usize, b: usize) ■ before │ equal │ after
│ forward rank(entry {5, a, 3}, entry {5, b, 7})
╵
"""
    program = SOURCE.read_text() + controls + "\n".join(scripts()) + "\n"
    with tempfile.TemporaryDirectory(dir=SOURCE.parent) as tmp:
        path = Path(tmp) / "trace.rails"
        # Keep the relative path to the heap library valid from the temporary directory.
        program = program.replace('import "../', 'import "../../')
        path.write_text(program)
        result = subprocess.run([vn, 'test', path], capture_output=True, text=True, check=True)
        assert "125 runs, 125 of them compared with the erased semantics, 0 failures" in result.stdout
        print(result.stdout.strip())
        for old, new in CHANGES:
            assert program.count(old) == 1, old
            path.write_text(program.replace(old, new))
            result = subprocess.run([vn, 'test', path], capture_output=True, text=True)
            log = result.stderr + result.stdout
            assert result.returncode and "expected done" in log, (old, log[:300])
            print("caught", old)


if __name__ == "__main__":
    main(sys.argv[1])
