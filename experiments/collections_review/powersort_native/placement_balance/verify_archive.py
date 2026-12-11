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


def verify(directory, runners, scheme="timings"):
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
            subprocess.run([sys.executable, HERE / "check.py", scheme, *paths], check=True, stdout=subprocess.DEVNULL)
            def addresses(layout):
                records = {}
                for line in (root / f"layout-{layout}.nm.selected").read_text().splitlines():
                    address, _size, _kind, name = line.split()
                    records.setdefault(name, []).append(int(address, 16))
                return records
            a, b = addresses("a"), addresses("b")
            for name in ("main","late_vn2_call_arrange","rust_powersort","scan_powersort","rust_standard","vn2_ctrl_6"):
                assert a[name] == b[name]
            assert len(a["vn2_ctrl_6"]) == 3
            assert a["vn2_call_arrange"] == b["early_vn2_call_arrange"]
            assert b["vn2_call_arrange"] == a["early_vn2_call_arrange"]
        out = subprocess.check_output([sys.executable, HERE / "contrast.py", *sorted(target.glob("*/measure-?.csv"))])
        assert out == (directory / "contrasts.csv").read_bytes()
        return sum(1 for _ in out.splitlines()) - 1


if __name__ == "__main__":
    print(f"{verify(HERE, RUNNERS)} Arm contrasts verified")
    if (HERE / "x86/manifest.csv").exists():
        x86 = {"placement-ubuntu-22.04-3", "placement-ubuntu-24.04-2"}
        print(f"{verify(HERE / 'x86', x86, 'timings-x86')} x86 contrasts verified")
