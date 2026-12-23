"""Times two or more queue servers under the workloads of load.rs, on Linux.

    python3 -B experiments/queue_server/measure.py OUT.csv NAME=SERVER... [-- CASE...]

Every run has a server of its own, in a new directory. Server and client run on
processors of their own where the machine has them. In each round (ROUNDS in the
environment, 7 where it is not set) the runs come in a shuffled order, and one
round before them is not counted. OUT.csv has a line for each run. The table
gives medians: the time that the client saw and the processor time of the server,
both for one command, the part of that spent outside the kernel, and the greatest
memory that the server had. The first server is the one that the others are
divided by. A case that ends in `+log` runs with `-b` and `-F`: every change is
written to files in memory (/dev/shm) and no file is synced.
"""
import csv
import os
from pathlib import Path
import random
import signal
import socket
import statistics
import subprocess
import sys
import tempfile
import time

HERE = Path(__file__).resolve().parent
ROUNDS = int(os.environ.get("ROUNDS", "7"))
CASES = {
    "single": 20_000, "large": 4_000, "window": 128_000, "deep": 100_000, "delayed": 100_000,
    "tubes": 50_000, "clients": 40_000, "waiters": 40_000,
    "single+log": 20_000, "window+log": 64_000, "deep+log": 50_000,
}
TICK = 1e9 / os.sysconf("SC_CLK_TCK")


def used(pid):
    """Nanoseconds that all threads ran, and what the kernel counts as user and system time."""
    ran = sum(int(task.joinpath("schedstat").read_text().split()[0])
              for task in Path(f"/proc/{pid}/task").iterdir())
    fields = Path(f"/proc/{pid}/stat").read_text().rsplit(")", 1)[1].split()
    return ran, int(fields[11]) * TICK, int(fields[12]) * TICK


def peak(pid):
    lines = Path(f"/proc/{pid}/status").read_text().splitlines()
    return next(int(line.split()[1]) for line in lines if line.startswith("VmHWM:"))


def pinned(cpu):
    allowed = sorted(os.sched_getaffinity(0))
    return lambda: os.sched_setaffinity(0, {allowed[cpu % len(allowed)]})


def run(load, server, case):
    workload, _, log = case.partition("+")
    with tempfile.TemporaryDirectory(dir="/dev/shm") as place:
        at = f"{place}/socket"
        command = [server, "-l", f"unix:{at}"]
        if log:
            os.mkdir(f"{place}/log")
            command += ["-b", f"{place}/log", "-F"]
        process = subprocess.Popen(command, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL,
                                   preexec_fn=pinned(0))
        try:
            for _ in range(500):
                try:
                    with socket.socket(socket.AF_UNIX) as probe:
                        probe.connect(at)
                    break
                except OSError:
                    assert process.poll() is None, f"{server} stopped"
                    time.sleep(0.01)
            before = used(process.pid)
            done = subprocess.run([load, at, workload, str(CASES[case])], preexec_fn=pinned(2),
                                  capture_output=True, text=True, timeout=300)
            assert done.returncode == 0, f"{server} {case}: {done.stderr}"
            after = used(process.pid)
            memory = peak(process.pid)
        finally:
            process.send_signal(signal.SIGTERM)
            process.wait(timeout=30)
    wall, commands = map(int, done.stdout.split())
    ran, user, system = (b - a for a, b in zip(before, after))
    return wall / commands, ran / commands, user / max(user + system, 1), memory


def main():
    out, *rest = sys.argv[1:]
    cut = rest.index("--") if "--" in rest else len(rest)
    servers = dict(given.split("=", 1) for given in rest[:cut])
    cases = rest[cut + 1:] or list(CASES)
    results = {}
    with tempfile.TemporaryDirectory() as build:
        load = f"{build}/load"
        subprocess.run(["rustc", "--edition", "2024", "-C", "opt-level=3", str(HERE / "load.rs"),
                        "-o", load], check=True)
        for turn in range(ROUNDS + 1):
            jobs = [(case, name) for case in cases for name in servers]
            random.Random(turn).shuffle(jobs)
            for case, name in jobs:
                result = run(load, servers[name], case)
                if turn:
                    results.setdefault((case, name), []).append(result)
    with open(out, "w", newline="") as file:
        writer = csv.writer(file, lineterminator="\n")
        writer.writerow(["case", "server", "round", "wall ns", "cpu ns", "user part", "peak KiB"])
        for (case, name), runs in sorted(results.items()):
            for turn, (wall, ran, user, memory) in enumerate(runs, 1):
                writer.writerow([case, name, turn, f"{wall:.1f}", f"{ran:.1f}", f"{user:.3f}", memory])
    first = next(iter(servers))
    print("| Case | Server | Wall, ns | Ratio | CPU, ns | Ratio | outside the kernel, ns | Ratio "
          "| Peak, KiB | Ratio |\n| --- | --- |" + " ---: |" * 8)
    for case in cases:
        medians = {}
        for name in servers:
            runs = results[case, name]
            medians[name] = [statistics.median(values) for values in (
                [r[0] for r in runs], [r[1] for r in runs], [r[1] * r[2] for r in runs],
                [r[3] for r in runs])]
            cells = " | ".join(f"{value:.0f} | {value / max(base, 1e-9):.2f}"
                               for value, base in zip(medians[name], medians[first]))
            print(f"| {case} | {name} | {cells} |", flush=True)


if __name__ == "__main__":
    main()
