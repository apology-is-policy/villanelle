"""Check replacement order against a deque, then break each implementation."""
from pathlib import Path
import random
import subprocess
import sys
import tempfile

from measure import reference

SOURCE = Path(__file__).with_name("buried.rails").read_text()


def scripts():
    rng = random.Random(137)
    for _ in range(36):
        live = rng.randrange(1, 18)
        slots = live + rng.randrange(1, 16)
        words = [rng.getrandbits(32) for _ in range(rng.randrange(40))]
        every = rng.choice([0, 1, 2, 3, 7, 16])
        want = reference(words, live, every)
        for layout in ("dense", "sparse", "ring"):
            yield f"//! run {layout}({words}, {live}, {slots}, {every}) => done done {{{want}}}"


CHANGES = [
    ("slot = head → after", "slot ≠ head → after"),
    ("slot = spare → ■ picked {live}", "slot = spare → ■ picked {head}"),
    ("i mod every ≠ 0", "i mod every = 0"),
    ("links[front].prev ← spare", "links[front].prev ← tail"),
    ("set_prev(~links, front, spare)", "set_prev(~links, front, tail)"),
    ("q.slide(at, head - 1)", "q.slide(at, at)"),
    ("q.slide(at, head)", "q.slide(at, at)"),
    ("head + 1 = len(q)", "head + 1 ≤ len(q)"),
]


def check(vn2, path):
    path.write_text(SOURCE + "\n".join(scripts()) + "\n")
    cmd = [vn2, "test", path]
    result = subprocess.run(cmd, check=True, capture_output=True, text=True)
    print(result.stdout.strip())
    assert "126 runs, 126 of them compared with the erased semantics, 0 failures" in result.stdout
    for old, new in CHANGES:
        assert old in SOURCE
        path.write_text(SOURCE.replace(old, new))
        result = subprocess.run(cmd, capture_output=True, text=True)
        log = result.stdout + result.stderr
        assert result.returncode and ": run " in log and "expected done" in log, (old, log)
        print("caught", old, "changed to", new)


if __name__ == "__main__":
    with tempfile.TemporaryDirectory() as tmp:
        check(sys.argv[1], Path(tmp) / "probe.rails")
