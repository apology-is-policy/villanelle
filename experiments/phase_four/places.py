"""Times cases of the kernels with the code at four places, on Linux.

    python3 -B experiments/phase_four/places.py OUT NAME=VN2,CLANG... -- KERNEL:CASE[,CASE...]...

How fast a loop runs depends on where a linker puts it, so one link says
little (review, RB37). A place is a shift of all code of a module, or of the
Rust crate, by 0, 16, 32 or 48 bytes modulo 64. Each NAME is a build of the
compiler and a clang. Every program runs in a shuffled order in each round
(ROUNDS in the environment, 9 where it is not set), after one that is not
counted. A line gives the four medians of both languages in nanoseconds and
the ratios of their geometric means and of the slowest places. `places.json`
in OUT holds the medians.
"""
import importlib.util
import json
import math
import os
from pathlib import Path
import random
import statistics
import sys

EXPERIMENTS = Path(__file__).resolve().parent.parent
sys.path.insert(0, str(EXPERIMENTS))
import v2_measure  # noqa: E402

SHIFTS = (0, 16, 32, 48)
ROUNDS = int(os.environ.get("ROUNDS", "9"))


def output(*command):
    return v2_measure.run(*command).stdout


def described(kernel):
    """What the kernel's measure.py gives to `v2_measure.main`."""
    path = EXPERIMENTS / kernel / "v2" / "measure.py"
    if not path.exists():  # a study, which has no v1 beside it
        path = EXPERIMENTS / kernel / "measure.py"
    spec = importlib.util.spec_from_file_location(f"measure_{kernel}", path)
    module, given = importlib.util.module_from_spec(spec), []
    main, v2_measure.main = v2_measure.main, lambda *a, **k: given.append(a)
    try:
        spec.loader.exec_module(module)
        if not given:
            module.main()
    finally:
        v2_measure.main = main
    return given[0]


def build(out, builds, here, program, driver, rust):
    """A binary for each name and place; `rust` is the baseline's name."""
    binaries = {}
    for name, (vn2, clang) in builds.items():
        into = out / name
        into.mkdir(parents=True)
        (into / "module.h").write_text(output(vn2, "emit-c", str(here / program)))
        ir = v2_measure.declared(output(vn2, "emit-llvm", str(here / program)))[0]
        for shift in SHIFTS:
            module, binary = into / f"{shift}.ll", into / str(shift)
            place = ("text", "balign 64", f"skip {shift}")
            module.write_text("".join(f'module asm ".{line}"\n' for line in place) + ir)
            output(clang, "-O3", "-flto=thin", "-fuse-ld=lld", "-Wno-override-module",
                   "-I", str(EXPERIMENTS), "-I", str(into), str(module),
                   str(here / driver), "-o", str(binary))
            binaries[name, shift] = binary
    into = out / "rust"
    into.mkdir(parents=True)
    for shift in SHIFTS:
        pad, linker, binary = into / f"{shift}.s", into / f"link{shift}", into / str(shift)
        pad.write_text(f'.text\n.balign 64\n.skip {shift}\n'
                       '.section .note.GNU-stack,"",%progbits\n')
        output("cc", "-c", str(pad), "-o", str(pad.with_suffix(".o")))
        linker.write_text(f'#!/bin/sh\nexec cc {pad.with_suffix(".o")} "$@"\n')
        linker.chmod(0o755)
        output("rustc", "--edition", "2021", "-C", "opt-level=3", "-C",
               f"linker={linker}", str(here / rust), "-o", str(binary))
        binaries["rust", shift] = binary
    return binaries


def mean(values):
    return math.exp(sum(map(math.log, values)) / len(values))


def main():
    out, *rest = sys.argv[1:]
    cut = rest.index("--")
    builds = {}
    for given in rest[:cut]:
        name, tools = given.split("=", 1)
        vn2, clang = tools.split(",", 1)
        builds[name] = (str(Path(vn2).resolve()), clang)
    medians = {}
    for kernel, cases in (given.split(":", 1) for given in rest[cut + 1:]):
        cases = cases.split(",")
        _, here, program, driver, rust, known, arguments, _, repetitions, *_ = described(kernel)
        assert set(cases) <= set(known), f"{kernel} has the cases {sorted(known)}"
        if not isinstance(arguments, dict):
            arguments = {language: arguments for language in v2_measure.LANGUAGES}
        binaries = build(Path(out).resolve() / kernel, builds, here, program, driver, rust)
        times = {}
        for turn in range(ROUNDS + 1):
            jobs = [(built, case) for built in binaries for case in cases]
            random.Random(turn).shuffle(jobs)
            for built, case in jobs:
                language = "rust" if built[0] == "rust" else "villanelle"
                line = output(str(binaries[built]), *arguments[language](case, repetitions))
                if turn:
                    times.setdefault((case, *built), []).append(float(line.split(",")[0]))
        for case in cases:
            row = {name: [statistics.median(times[case, name, shift]) for shift in SHIFTS]
                   for name in (*builds, "rust")}
            medians[f"{kernel} {case}"] = row
            theirs = row["rust"]
            for name in builds:
                ours = row[name]
                print(f"{kernel} {case} | {name} {' '.join(f'{x:.1f}' for x in ours)} "
                      f"| rust {' '.join(f'{x:.1f}' for x in theirs)} "
                      f"| mean {mean(ours) / mean(theirs):.3f} "
                      f"slowest {max(ours) / max(theirs):.3f}", flush=True)
    (Path(out) / "places.json").write_text(json.dumps(medians, indent=1) + "\n")


if __name__ == "__main__":
    main()
