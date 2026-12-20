"""Exercise the native comparison with short, deliberately wrong reports."""

import subprocess
import unittest

import check


class Reports(unittest.TestCase):
    def test_examples(self):
        for layout in check.LAYOUTS:
            cases = check.examples(layout)
            self.assertEqual(len(cases), 72)
            self.assertEqual(sum(row[-1] == "invalid {}" for row in cases), 42)
            self.assertEqual(cases, check.examples("direct"))

    def test_refusal(self):
        for status, output, error in ((1, "", "invalid event"), (0, "", "invalid event"),
                                      (1, "reply", "invalid event"), (2, "", "parse error")):
            result = subprocess.CompletedProcess([], status, output, error)
            if status == 1 and not output:
                check.validate(result, None, 7, True, "full")
            else:
                with self.assertRaises(AssertionError):
                    check.validate(result, None, 7, True, "full")

    def test_reply(self):
        def read(text, counted=True, phase="full", status=0):
            result = subprocess.CompletedProcess([], status, text, "")
            check.validate(result, (check.MASK, 6), 7, counted, phase)

        fields = ["1.0", "7", "40", "48", "0", str(check.MASK), "6", str(check.MASK - 6), "42"]
        line = ",".join(fields)
        read(line)
        zeros = line.replace("7,40,48", "0,0,0")
        read(zeros, False)
        read(zeros, True, "cycle")
        with self.assertRaises(AssertionError):
            read(line.replace("7,40,48", "7,-1,48"), True, "cycle")
        with self.assertRaises(AssertionError):
            read(zeros)
        with self.assertRaises(AssertionError):
            read(line, False)
        with self.assertRaises(AssertionError):
            read(line, status=1)
        for i, bad in [(0, "inf"), (0, "nan"), (0, "-1"), (1, "-1"), (1, "0"),
                       (2, "-1"), (2, "0"), (2, "49"), (3, "39"), (4, "1"),
                       (5, "1"), (6, "1"), (7, "1"), (8, "1")]:
            changed = fields.copy()
            changed[i] = bad
            with self.subTest(field=i, change=bad), self.assertRaises(AssertionError):
                read(",".join(changed))
        with self.assertRaises(AssertionError):
            read(line + ",1")


if __name__ == "__main__":
    unittest.main()
