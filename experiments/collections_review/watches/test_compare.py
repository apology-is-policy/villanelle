"""Exercise the comparison with artificial reports. No timings are measured here."""

import contextlib
import csv
import io
import json
from pathlib import Path
import tempfile
import unittest

import compare
import measure


def fixture(directory):
    config = dict(trials=14, repetitions=5, check="1 files checked, 1190 certificates validated, 0 failures",
                  test="1 files, 48 runs, 48 of them compared with the erased semantics, 0 failures")
    (directory / "environment.json").write_text(json.dumps(config))
    with (directory / "trials.csv").open("w") as out:
        writer = csv.writer(out)
        writer.writerow(["trial", "case", "language", "nanoseconds_per_call"])
        for case in measure.CASES:
            for language, delta in [("villanelle", 7), ("rust", 0)]:
                for i in range(14):
                    writer.writerow([i, case, language, 1000 if not i else delta + i])
    with (directory / "summary.csv").open("w") as out:
        writer = csv.writer(out)
        writer.writerow(["case", "villanelle_ns", "rust_ns", "ratio",
                         "villanelle_allocations", "villanelle_peak_bytes",
                         "villanelle_requested_bytes", "rust_allocations",
                         "rust_peak_bytes", "rust_requested_bytes"])
        for case in measure.CASES:
            counts = [0, 0, 0] if case.endswith("cycle") else [10000, 2000000, 4000000]
            writer.writerow([case, 14, 7, "2.000", *counts, *counts])


class Reports(unittest.TestCase):
    def setUp(self):
        scratch = tempfile.TemporaryDirectory()
        self.addCleanup(scratch.cleanup)
        self.directory = Path(scratch.name)
        fixture(self.directory)

    def test_comparison(self):
        data = compare.read(self.directory)
        self.assertEqual(len(data), 366)
        output = io.StringIO()
        with contextlib.redirect_stdout(output):
            compare.compare(data, data)
        lines = output.getvalue().splitlines()
        self.assertEqual(len(lines), 123)
        self.assertTrue(lines[0].startswith("8 1 1 0 take cycle scan 0.01 0.01 us 2000000 bytes"))
        self.assertEqual(lines[-1], "366 paired configurations")
        changed = compare.read(self.directory)
        changed["scan 8 1 1 0 take full"]["rust"] = 7, (9999, 2000000, 4000000)
        with self.assertRaises(AssertionError):
            compare.compare(data, changed)

    def test_configuration(self):
        file = self.directory / "environment.json"
        config = json.loads(file.read_text())
        for field in config:
            with self.subTest(field=field):
                file.write_text(json.dumps({**config, field: 0}))
                with self.assertRaises(AssertionError):
                    compare.read(self.directory)

    def reject(self, name, changes):
        path = self.directory / name
        original = path.read_text().splitlines()
        for row, col, value in changes:
            with self.subTest(table=name, row=row, col=col, value=value):
                records = original.copy()
                if col is None:
                    if value == "remove":
                        del records[row]
                    else:
                        records.append(records[row])
                else:
                    fields = records[row].split(",")
                    fields[col] = value
                    records[row] = ",".join(fields)
                path.write_text("\n".join(records) + "\n")
                with self.assertRaises(AssertionError):
                    compare.read(self.directory)

    def test_trials(self):
        self.reject("trials.csv", [
            (1, 0, "14"), (1, 0, "-1"), (1, 1, "other"), (1, 2, "other"),
            (1, 3, "nan"), (1, 3, "inf"), (1, 3, "-1"), (1, 3, "0"),
            (1, None, "duplicate"), (1, None, "remove"), (8, 3, "30"),
        ])

    def test_summary(self):
        self.reject("summary.csv", [
            (1, None, "remove"), (1, None, "duplicate"), (1, 0, "other"),
            (1, 1, "10"), (1, 2, "10"), (1, 3, "1.999"),
            (1, 4, "1"), (1, 8, "1"), (1, 9, "1"),
            (4, 4, "0"), (4, 5, "127"), (4, 6, "1"), (4, 7, "9999"),
        ])


if __name__ == "__main__":
    unittest.main()
