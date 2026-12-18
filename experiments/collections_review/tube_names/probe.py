"""Check the lookup digest, reject invalid inputs and exercise both map layouts."""
import json
from pathlib import Path
import random
import subprocess
import sys
import tempfile

SOURCE = Path(__file__).with_name("names.rails")


def scripts():
    rng = random.Random(159)
    for n in (1, 4, 8, 16, 32, 63, 64, 65, 66, 96, 128, 160):
        for run in range(8):
            prefix = "A" * 197 if run == 0 else "tube"
            names = [f"{prefix}{i:03d}" for i in range(n + 3)]
            order = rng.sample(range(n + 3), n)
            slots = {names[i]: i + 1 for i in order}
            queries = [names[order[0]], names[order[-1]], names[order[n // 2]],
                       names[order[0]].lower(), "absent"]
            queries.extend(rng.choices(names, k=11))
            value = 0
            for key in queries:
                value = (value * 257 + slots.get(key, 0)) % (1 << 64)
            args = ", ".join(map(json.dumps, [names, order, queries]))
            yield f"//! run both({args}) => done same {{{value}}}"


CHANGES = [
    ("names[slot] = key", "names[slot] ≠ key"),
    ("→ ■ found {slot}", "→ ■ found {i}"),
    ("len(active) → ■ missing", "len(active) → ■ invalid"),
    ("├ missing      → ↑ next(i + 1, h)", "├ missing      → ↑ next(i + 1, h +% 1)"),
    ("replaced → ■ duplicate", "replaced → ■ invalid"),
    ("clone(names[slot]), slot", "clone(names[slot]), i"),
    ("clone(names[slot]), slot", 'clone("other"), slot'),
    ("├ duplicate → ■ duplicate", "├ duplicate → ■ invalid"),
    ("└ invalid   → ■ invalid", "└ invalid   → ■ duplicate"),
    ("queries[i] = name", "queries[i] ≠ name"),
    ("u64(other) +% 1", "u64(other) +% 2"),
    ("names[first], first, queries", "names[first], 0, queries"),
    ("closed {len(index)}", "closed {0}"),
]


def main(vn):
    base = SOURCE.read_text()
    program = base + "\n".join(scripts()) + "\n"
    with tempfile.TemporaryDirectory() as tmp:
        path = Path(tmp) / "trace.rails"
        path.write_text(program)
        result = subprocess.run([vn, "test", path], capture_output=True, text=True)
        assert not result.returncode, (result.stderr + result.stdout)[:300]
        assert "105 runs, 105 of them compared with the erased semantics, 0 failures" in result.stdout
        print(result.stdout.strip())
        for old, new in CHANGES:
            assert base.count(old) == 1, old
            path.write_text(base.replace(old, new))
            result = subprocess.run([vn, "test", path], capture_output=True, text=True)
            log = result.stderr + result.stdout
            assert result.returncode and "expected done" in log, (old, log[:300])
            print("caught", old)


if __name__ == "__main__":
    main(sys.argv[1])
