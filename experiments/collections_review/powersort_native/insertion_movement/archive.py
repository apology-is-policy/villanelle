"""Preserve original measurements and rebuild the balanced comparisons from raw trials."""
import argparse
import collections
import csv
import gzip
from hashlib import sha256
import io
import itertools
from pathlib import Path
import re
import statistics
import tarfile

HERE = Path(__file__).resolve().parent
RESULTS = HERE / "results"
METHODS = {
    "movement": ("ordinary", "block", "early_copy", "rust_original", "rust_block", "rust_std"),
    "single": ("directed", "single", "ordinary_source", "rust_original", "rust_block", "rust_std"),
    "direction": ("block", "directed", "ordinary_source", "rust_original", "rust_block", "rust_std"),
    "outline": ("inlined", "outlined", "ordinary_source", "rust_original", "rust_block", "rust_std"),
}
FILES = ("measure-a.csv", "measure-b.csv", "summary.csv", "sections.txt", "evidence.txt",
         "sha256.txt", "schedule.txt")


def record(stage, downloads):
    RESULTS.mkdir(exist_ok=True)
    records = []
    for folder in sorted(downloads.iterdir()):
        sample = folder.name.rsplit("-", 1)[-1]
        host = (folder / "environment.txt").read_text()
        model = re.search(r"^Model name:\s*(.+)$", host, re.M)[1]
        clang = re.search(r"^.*clang version (\S+)", host, re.M)[1]
        rust = re.search(r"^rustc (\S+)", host, re.M)[1]
        filename = f"{stage}-{sample}.tar.gz"
        archive = RESULTS / filename
        paths = list(FILES)
        if stage in {"movement","direction","single"}:
            paths.extend(f"{variant}/{name}.csv" for variant in ("original", "candidate")
                         for name in ("counts", "sanitizer"))
        content = io.BytesIO()
        with tarfile.open(fileobj=content, mode="w") as tar:
            for name in paths:
                data = (folder / name).read_bytes()
                info = tarfile.TarInfo(name)
                info.size = len(data)
                tar.addfile(info, io.BytesIO(data))
        archive.write_bytes(gzip.compress(content.getvalue(), compresslevel=9, mtime=0))
        records.append([stage, sample, model, clang, rust, filename, sha256(archive.read_bytes()).hexdigest()])
    with (RESULTS / f"{stage}-manifest.csv").open("w") as output:
        writer = csv.writer(output, lineterminator="\n")
        writer.writerow(["stage", "sample", "cpu", "clang", "rustc", "archive", "sha256"])
        writer.writerows(records)


def measurements(data, names):
    groups = collections.defaultdict(list)
    balanced = collections.Counter()
    schedules = []
    actual = csv.DictReader(io.StringIO(data.decode()))
    for r in actual:
        mode, pattern, down = r["mode"], r["pattern"], r["descending"]
        case = (mode, pattern, down)
        method = r["method"]
        assert method in names
        expected_n = 32768 if pattern == "runs" else 4096
        batch = int(r["batch"])
        assert int(r["n"]) == expected_n and batch == (1 if expected_n == 32768 else 4)
        for key in ("vector_address", "first_owner_address"):
            addresses = r[key].split("|")
            assert len(addresses) == len(set(addresses)) == batch and all(int(v,16) for v in addresses)
        schedules.append((case, r["schedule"], r["repeat"], r["phase"], r["slot"], r["predecessor"], method))
        if r["schedule"] == "2":
            balanced[case, int(r["repeat"]), int(r["slot"]) % 6, r["predecessor"], method] += 1
            groups[case, method].append(int(r["ns"]) / batch)
    cases = set(itertools.product(("fresh", "pooled"), (("duplicates", "0"), ("random", "1"), ("runs", "0"))))
    cases = {(mode, pattern, down) for mode, (pattern, down) in cases}
    assert set(balanced) == set(itertools.product(cases, range(3), range(6), names, names))
    assert set(balanced.values()) == {1}
    assert all(len(values) == 108 for values in groups.values())
    return cases, {key: statistics.median(v) for key,v in groups.items()}, schedules


def reproduce(stage):
    sink = io.StringIO()
    result = csv.writer(sink, lineterminator="\n")
    names = METHODS[stage]
    result.writerow(["sample", "cpu", "clang", "layout", "storage", "pattern", "down",
                     *(name+"_ns" for name in names), "candidate/base", "candidate/rust_block",
                     "candidate/rust_original", "candidate/rust_std"])
    with (RESULTS / f"{stage}-manifest.csv").open() as manifest:
        records = list(csv.DictReader(manifest))
    assert {r["sample"] for r in records} == {"one","two","three"}
    for record in records:
        raw = (RESULTS / record["archive"]).read_bytes()
        assert sha256(raw).hexdigest() == record["sha256"]
        with tarfile.open(fileobj=io.BytesIO(raw), mode="r:gz") as tar:
            def data(name):
                return tar.extractfile(name).read()
            hashes = {line.split()[1]: line.split()[0] for line in data("sha256.txt").decode().splitlines()}
            for name in tar.getnames():
                if name in hashes:
                    assert sha256(data(name)).hexdigest() == hashes[name]
            previous = None
            archived = {tuple(r[k] for k in ("layout","mode","pattern","descending","method")): float(r["median_ns"])
                        for r in csv.DictReader(io.StringIO(data("summary.csv").decode())) if r["schedule"] == "2"}
            for layout in ("measure-a", "measure-b"):
                cases, medians, schedule = measurements(data(layout+".csv"), names)
                assert previous is None or schedule == previous
                previous = schedule
                for c in sorted(cases):
                    times = [medians[c, name] for name in names]
                    assert times == [archived[(layout, *c, name)] for name in names]
                    result.writerow([record["sample"],record["cpu"],record["clang"],layout,*c,*times,
                                     *(f"{times[1]/times[i]:.5f}" for i in (0,4,3,5))])
    return sink.getvalue()


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("stage", choices=METHODS)
    parser.add_argument("--record", type=Path, help="directory of original downloaded workflow artifacts")
    args = parser.parse_args()
    if args.record:
        record(args.stage, args.record)
    print(reproduce(args.stage), end="")
