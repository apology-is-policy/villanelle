"""Check the replay-order study on files with known changes before timing it."""
from pathlib import Path
import subprocess
import sys
import tempfile

import measure as m


def probe(out):
    directory = out / "3-4"
    directory.mkdir()
    for i, n in enumerate((1, 5, 9)):
        (directory / f"binlog.{n}").write_bytes((7 if i else 5).to_bytes(4, "little"))
    changes = 0
    for name in ("span", "vector", "tree"):
        case = ("files", name, 3, 4, 2)
        for lang in m.languages(case):
            m.measure(out, case, lang, 3)
            m.measure(out, case, lang + "-counted", 1)
            cmd = [out / lang, name, "3", "4", "2", "1", directory]
            middle = directory / "binlog.5"
            before = middle.read_bytes()
            try:
                middle.unlink()
                missing = subprocess.run(cmd, capture_output=True)
                assert missing.returncode in (1, 101), (name, lang, missing)
                middle.write_bytes(before[0:3])
                short = subprocess.run(cmd, capture_output=True)
                assert short.returncode in (1, 101), (name, lang, short)
                middle.write_bytes((5).to_bytes(4, "little"))
                try:
                    m.measure(out, case, lang, 1)
                except AssertionError as mismatch:
                    assert mismatch.args[0][0] == case
                else:
                    raise AssertionError((name, lang, "wrong version escaped"))
                changes += 3
            finally:
                middle.write_bytes(before)
    assert changes == 21
    print(f"Three files, two gaps. {changes} changes caught.")


if __name__ == "__main__":
    with tempfile.TemporaryDirectory() as work:
        root = Path(work)
        m.build(Path(sys.argv[1]).resolve(), root)
        probe(root)
