"""Cross-check each qualified source against the original observable records."""
import csv
from collections import defaultdict
from pathlib import Path

here = Path(__file__).resolve().parent


def grouped(file, key_fields):
    versions = defaultdict(dict)
    with (here / file).open() as source:
        for record in csv.DictReader(source):
            version = record.pop("version")
            key = tuple(record.pop(field) for field in key_fields)
            assert key not in versions[version]
            versions[version][key] = record
    assert versions.keys() == {"original", "fast", "preserve", "peeled"}
    return versions


ledgers = grouped("allocations.csv", ("bits", "opt", "n", "shape", "descending", "stateful"))
assert len(ledgers["original"]) == 32
for records in ledgers.values():
    assert records == ledgers["original"]

outcomes = grouped("outcomes.csv", ("bits", "shape", "probe", "setting"))
baseline = outcomes["original"]
assert len(baseline) == 44
assert outcomes["peeled"] == baseline
frame_differences = {(bits, "single", "frame", name)
                     for name in ("schedule_step", "merge_pending⟨") for bits in ("32", "64")}
capacity_differences = {(bits, "single", "capacity", n)
                        for bits in ("32", "64") for n in ("1", "30")}
for name, differences in [("fast", frame_differences | capacity_differences),
                          ("preserve", frame_differences)]:
    actual = outcomes[name]
    assert baseline.keys() == actual.keys()
    assert {key for key in baseline if baseline[key] != actual[key]} == differences
    for key in differences:
        assert baseline[key]["end_or_count"] == "exhausted"
        assert actual[key]["end_or_count"] == "done done {31}"
print("32 allocation ledgers and 44 outcome records per version agree with the reported distinctions")
