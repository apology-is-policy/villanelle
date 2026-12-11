"""Verify retained artifact bytes and regenerate the Arm study's comparisons."""
import csv
import gzip
import hashlib
from pathlib import Path
import subprocess
import sys
import tempfile

HERE = Path(__file__).resolve().parent
RUNNERS = {"placement-ubuntu-22.04-arm-3", "placement-ubuntu-24.04-arm-1", "placement-ubuntu-24.04-arm-2"}
FILES = {"measure-a.csv", "measure-b.csv", "layout-a.nm.selected", "layout-b.nm.selected", "sha256.txt"}


def verify(directory, runners):
    with tempfile.TemporaryDirectory() as tmp:
        target = Path(tmp)
        visited = set()
        for row in csv.DictReader((directory / "manifest.csv").open()):
            runner, name = row["runner"], row["file"]
            assert runner in runners and name in FILES and (runner, name) not in visited
            visited.add((runner, name))
            assert row["archive"] == f"raw/{runner}-{name}.gz"
            data = gzip.decompress((directory / row["archive"]).read_bytes())
            assert len(data) == int(row["uncompressed_bytes"]) and hashlib.sha256(data).hexdigest() == row["sha256"]
            (target / runner).mkdir(exist_ok=True)
            (target / runner / name).write_bytes(data)
        assert visited == {(r, f) for r in runners for f in FILES}
        for runner in sorted(runners):
            root = target / runner
            paths = [root / f"measure-{i}.csv" for i in "ab"]
            hashes = {name: digest for digest, name in (line.split() for line in (root / "sha256.txt").read_text().splitlines())}
            assert all(hashlib.sha256(p.read_bytes()).hexdigest() == hashes[p.name] for p in paths)
            subprocess.run([sys.executable, HERE / "check.py", "timings", *paths], check=True, stdout=subprocess.DEVNULL)
        out = subprocess.check_output([sys.executable, HERE / "contrast.py", *sorted(target.glob("*/measure-?.csv"))])
        assert out == (directory / "contrasts.csv").read_bytes()
        return sum(1 for _ in out.splitlines()) - 1


if __name__ == "__main__":
    print(f"{verify(HERE, RUNNERS)} contrasts verified")
