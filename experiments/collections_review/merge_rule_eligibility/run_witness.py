#!/usr/bin/env python3
"""Compare prebuilt ordinary and experimental owning-merge consumers."""

import argparse
from pathlib import Path
import re
import signal
import subprocess


METHODS = ("ordered", "observed", "forwarded", "escaping", "two_field")
CASES = ((3, 4, 0), (4, 3, 1), (0, 4, 0), (4, 0, 0), (0, 0, 0))


def require(ok, message):
    if not ok:
        raise ValueError(message)


def run(executable):
    name = str(executable.resolve())
    normal = subprocess.run([name], text=True, capture_output=True, check=True)
    observed = {}
    for line in normal.stdout.splitlines():
        method, left, right, down, spare, calls, requests, events = line.split(" ")
        left, right, down, spare, calls, requests = map(int, (left, right, down, spare, calls, requests))
        key = (method, left, right, down, spare)
        require(key not in observed, f"{name}: duplicate case {key}")
        require(re.fullmatch(r"(?:[MRCF]\d+,)*", events), f"{name}: unknown event in {key}")
        seq = events.split(",")[:-1]
        require(sum(token[0] == "C" for token in seq) == calls, f"{name}: callback count in {key}")
        require(sum(token[0] in "MR" for token in seq) == requests, f"{name}: allocation count in {key}")
        if left and right:
            require(requests > 0, f"{name}: scratch allocation missing in {key}")
            require((calls > 0) == (method in ("observed", "forwarded")), f"{name}: absent or extra observer in {key}")
        else:
            require(calls == 0, f"{name}: comparison of an empty run in {key}")
        observed[key] = seq
    expected = {(m, l, r, d, s) for m in METHODS for d in (0, 1) for l, r, s in CASES}
    require(observed.keys() == expected, f"{name}: missing or extra fixture cases")
    # The same public, state-observing call first grows the consuming left
    # vector, then reserves a half-sized merge buffer. Trigger each real
    # request in its own process. Pre-refusal frees are visible in the prefix.
    stops = 0
    for method in ("ordered", "observed"):
        seq = observed[method, 3, 4, 0, 0]
        allocations = [i for i, token in enumerate(seq) if token[0] in "MR"]
        require(len(allocations) >= 2, f"{name}: expected both owning append and scratch allocation, observed {seq}")
        for count, pos in enumerate(allocations, 1):
            prefix = seq[:pos + 1]
            require(all(token[0] != "C" for token in prefix), f"{name}: comparison before allocation {count}")
            stopped = subprocess.run([name, "refuse", method, str(count)], text=True, capture_output=True)
            require(stopped.returncode in (-signal.SIGILL, -signal.SIGTRAP),
                    f"{name}: expected native exhaustion trap after request {count}, got {stopped.returncode} {stopped.stderr}")
            want = f"refused {count} {','.join(prefix)},"
            require(stopped.stderr.strip() == want, f"{name}: incorrect refusal evidence {stopped.stderr!r}, expected {want!r}")
        stops += len(allocations)
    return normal.stdout, stops


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("executables", type=Path, nargs="+", help="ordinary first, followed by candidate binaries")
    args = parser.parse_args()
    require(len(args.executables) >= 2, "supply both an ordinary baseline and a candidate")
    expected, stops = run(args.executables[0])
    for candidate in args.executables[1:]:
        actual, _ = run(candidate)
        require(actual == expected, f"{candidate}: returned owners or native event order differ from {args.executables[0]}")
    print(expected, end="")
    print(f"matched {len(args.executables)} binaries on 50 owner-checked cases and {stops} allocator refusal prefixes each")


if __name__ == "__main__":
    main()
