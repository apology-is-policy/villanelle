"""How often the scan of a map of `u32` keys is slow, each run a process of its own.

    python3 -B experiments/phase_four/scans.py OUT.csv RUNS NAME=PROGRAM... [-- ENTRIESxREPETITIONSxPATH...]

PROGRAM is `villanelle` as `exit.py run` builds it for `ordered_maps/v2/maps_u32.rails`, or
`rust` under the NAME `rust`. The speed of a process depends on the addresses that its heap
gives it, and the length of the program's path and the number of repetitions are part of that.
So each setting has a copy of the program in a new directory, whose name is PATH letters longer
than the shortest. Without settings there are 45. OUT.csv has a line for each process.
"""
import csv
import itertools
import os
import random
import shutil
import statistics
import subprocess
import sys
import tempfile

SLOW = 5  # nanoseconds an entry; the two speeds of an Apple M2 are 1.5 and 13


def main():
    out, runs, *rest = sys.argv[1:]
    cut = rest.index("--") if "--" in rest else len(rest)
    programs = dict(given.split("=", 1) for given in rest[:cut])
    settings = [tuple(map(int, s.split("x"))) for s in rest[cut + 1:]] or list(
        itertools.product((16384, 32768, 65536), (64, 96, 128, 160, 256), (0, 5, 10)))
    random.Random(1).shuffle(settings)
    rows = []
    for entries, repetitions, path in settings:
        with tempfile.TemporaryDirectory(prefix="vn2-kernel-" + "x" * path) as place:
            for name, program in programs.items():
                os.mkdir(f"{place}/{name:_<10}")
                shutil.copy(program, f"{place}/{name:_<10}/program")
            jobs = list(programs) * int(runs)
            random.Random(entries + repetitions + path).shuffle(jobs)
            for name in jobs:
                case = ["scan", *(["tree"] if name == "rust" else []), str(entries), str(repetitions)]
                line = subprocess.run([f"{place}/{name:_<10}/program", *case], capture_output=True,
                                      text=True, check=True).stdout
                rows.append((name, entries, repetitions, path, float(line.split(",")[0]) / entries))
    with open(out, "w", newline="") as file:
        writer = csv.writer(file, lineterminator="\n")
        writer.writerow(["program", "entries", "repetitions", "path", "ns_per_entry"])
        writer.writerows(rows)
    print("| Entries | Program | Slow | Of | Median, ns an entry | Worst |\n| ---: | --- |" + " ---: |" * 4)
    for entries in sorted({setting[0] for setting in settings}):
        for name in programs:
            times = [row[4] for row in rows if row[:2] == (name, entries)]
            print(f"| {entries} | {name} | {sum(t > SLOW for t in times)} | {len(times)} "
                  f"| {statistics.median(times):.2f} | {max(times):.1f} |")


if __name__ == "__main__":
    main()
