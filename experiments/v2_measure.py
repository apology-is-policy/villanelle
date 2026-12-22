"""What the measurements of the kernels under `experiments/` with the v2 crate
share (review finding RB6).

A kernel's `v2/measure.py` names its Rails program, its C driver and its Rust
baseline, lists its cases, says what arguments a case gives both binaries
and checks what they print. This module does the rest, alike for every
kernel:

- `vn2 check` must accept the program and `vn2 test` must run its directives
  with no failure;
- `vn2 emit-llvm` and `vn2 emit-c` give the module and its C interface;
  where the module uses an aggregate type it does not declare (review finding
  RB14), the three declarations are added, which changes no code, and
  `environment.json` says so; the module and the driver are compiled together
  by clang at `-O3 -flto=thin`, so that a call from one into the other can be
  inlined, as within the Rust crate, and a second time with the module's `malloc`, `realloc` and
  `free` renamed to the counting functions `vn2_m_malloc`, `vn2_m_realloc`
  and `vn2_m_free`, which the driver defines (before the partition kernel,
  the timed binary was the counting one too, which made no difference to the
  three kernels measured then, since none of them allocates);
- the baseline is compiled by rustc at `-C opt-level=3`, and a second time
  with `--cfg allocation_counts`, which selects the counting allocator of
  `ordered_maps/src/allocations.rs`;
- the allocations of one call of each case are counted by the two counting
  binaries, outside the timer; the plain binaries are timed;
- the timed trials are interleaved in a shuffled order, the first round is
  discarded, and the medians of the rest are reported;
- `summary.csv`, `trials.csv` and `environment.json` are written to the
  results directory.

Until 22 December 2026 the link was `-flto`. Its last passes over a loop
differ from those of an ordinary compilation: they leave a copy of the index
where a loop ends that the pass before code generation cannot look through,
and the loop then keeps an index where rustc's code, and clang's without the
flag, step a pointer (review, RB38). With `-flto=thin` the module gets the
passes of an ordinary compilation at the link.

Each binary prints one line for a run: nanoseconds per call, allocations,
peak extra bytes and requested bytes of the counted call, and then fields of
the kernel's own, which the kernel's check compares with the answer it
computes independently, on every run.
"""
import argparse
import csv
import json
import os
from pathlib import Path
import platform
import random
import statistics
import subprocess
import tempfile

LANGUAGES = ("villanelle", "rust")


def run(*command, **options):
    done = subprocess.run(command, text=True, capture_output=True, **options)
    if done.returncode != 0:
        raise SystemExit(f"{' '.join(command)} failed ({done.returncode}):\n{done.stderr}")
    return done


AGGREGATES = ("%vn2.string = type { ptr, i64, i64 }\n"
              "%vn2.vec = type { ptr, i64, i64 }\n"
              "%vn2.map = type { ptr, i64, i64 }\n")


def declared(ir):
    """The module, with the declarations of the three aggregate types added
    where it uses one and declares none (review finding RB14), and whether
    they were added. Declarations of types change no code."""
    uses = any(name in ir for name in ("%vn2.vec", "%vn2.string", "%vn2.map"))
    if not uses or "%vn2.vec = type" in ir:
        return ir, False
    head, _, rest = ir.partition("\n")
    return f"{head}\n{AGGREGATES}{rest}", True


def counted(ir):
    """The module with its allocation calls renamed to the driver's counters."""
    out = (ir.replace("call ptr @malloc(", "call ptr @vn2_m_malloc(")
             .replace("call ptr @realloc(", "call ptr @vn2_m_realloc(")
             .replace("call void @free(", "call void @vn2_m_free("))
    declarations = []
    if "@vn2_m_malloc(" in out:
        declarations.append("declare ptr @vn2_m_malloc(i64)")
    if "@vn2_m_realloc(" in out:
        declarations.append("declare ptr @vn2_m_realloc(ptr, i64)")
    if "@vn2_m_free(" in out:
        declarations.append("declare void @vn2_m_free(ptr)")
    return out + "\n" + "\n".join(declarations) + "\n"


def environment(here):
    def output(*command):
        try:
            return run(*command).stdout.strip()
        except (OSError, SystemExit):
            return "unknown"
    def machine():
        if platform.system() != "Linux":
            return output("sysctl", "-n", "machdep.cpu.brand_string")
        for line in Path("/proc/cpuinfo").read_text().splitlines():
            if line.startswith("model name"):
                return line.split(":", 1)[1].strip()
        return "unknown"
    return {
        "machine": machine(),
        "system": platform.platform(),
        "clang": output("clang", "--version").splitlines()[0],
        "rustc": output("rustc", "--version"),
        "commit": output("git", "-C", str(here), "rev-parse", "--short", "HEAD"),
        "load": os.getloadavg(),
    }


def build(vn2, here, kernel, driver, rust, into):
    """Checks the kernel, and compiles `villanelle`, `villanelle-counted`,
    `rust` and `rust-counted` into the directory `into`."""
    program = here / kernel
    checked = run(str(vn2), "check", str(program)).stdout
    assert " 0 failures" in checked, checked
    tested = run(str(vn2), "test", str(program)).stdout
    assert " 0 failures" in tested, tested
    module, added = declared(run(str(vn2), "emit-llvm", str(program)).stdout)
    (into / "module.ll").write_text(module)
    (into / "module-counted.ll").write_text(counted(module))
    (into / "module.h").write_text(run(str(vn2), "emit-c", str(program)).stdout)
    (into / "driver.c").write_text((here / driver).read_text())
    # On Linux the system linker takes no LLVM bitcode; lld does.
    linker = ["-fuse-ld=lld"] if platform.system() == "Linux" else []
    for name, ir in (("villanelle", "module.ll"), ("villanelle-counted", "module-counted.ll")):
        run("clang", "-O3", "-flto=thin", "-I", str(Path(__file__).resolve().parent), "-Wall",
            "-Wextra", "-Werror", "-Wno-override-module", *linker, ir, "driver.c", "-o",
            name, cwd=into)
    for name, extra in (("rust", []), ("rust-counted", ["--cfg", "allocation_counts"])):
        run("rustc", "--edition", "2021", "-C", "opt-level=3", *extra,
            str(here / rust), "-o", str(into / name))
    return checked.strip().splitlines()[-1], tested.strip().splitlines()[-1], added


def main(description, here, kernel, driver, rust, cases, arguments, check, repetitions,
         part=None):
    """Measures `cases` (names, in order). `arguments(case, repetitions)` gives
    the command-line arguments of a run after the binary, or `arguments` maps
    `villanelle` and `rust` to such a function each, where the driver and the
    baseline take different arguments; `check(case, repetitions, fields)`
    asserts the kernel's own fields of its output. A kernel of several
    programs measures each in a call of its own, naming it as `part`, whose
    results go to that subdirectory of the results."""
    parser = argparse.ArgumentParser(description=description)
    parser.add_argument("vn2", type=Path)
    parser.add_argument("results", type=Path)
    parser.add_argument("--trials", type=int, default=13)
    parser.add_argument("--repetitions", type=int, default=repetitions)
    args = parser.parse_args()
    assert args.trials > 1
    vn2 = args.vn2.resolve()
    results = args.results.resolve() / (part or "")
    results.mkdir(parents=True, exist_ok=True)

    with tempfile.TemporaryDirectory(prefix="vn2-kernel-") as scratch:
        into = Path(scratch)
        built = build(vn2, here, kernel, driver, rust, into)

        def measure(language, case, count):
            given = arguments if callable(arguments) else arguments[language.split("-")[0]]
            line = run(str(into / language), *given(case, count)).stdout.strip()
            nanos, calls, peak, requested, *fields = line.split(",")
            check(case, count, fields)
            return float(nanos), int(calls), int(peak), int(requested)

        before = environment(here)
        allocations = {}
        for case in cases:
            _, calls, peak, requested = measure("villanelle-counted", case, 1)
            rust_counts = measure("rust-counted", case, 1)
            allocations[case] = (calls, peak, requested, *rust_counts[1:])

        times = {(case, language): [] for case in cases for language in LANGUAGES}
        trials = []
        for trial in range(args.trials):
            order = [(case, language) for case in cases for language in LANGUAGES]
            random.shuffle(order)
            for case, language in order:
                nanos = measure(language, case, args.repetitions)[0]
                trials.append((trial, case, language, nanos))
                if trial > 0:
                    times[(case, language)].append(nanos)
        after = environment(here)

    with (results / "trials.csv").open("w") as out:
        writer = csv.writer(out, lineterminator="\n")
        writer.writerow(("trial", "case", "language", "nanoseconds_per_call"))
        writer.writerows(trials)
    summary, ratios = [], []
    for case in cases:
        v = statistics.median(times[(case, "villanelle")])
        r = statistics.median(times[(case, "rust")])
        # The mean takes the ratios as they are: one that rounds to 0.000 has no logarithm.
        if r > 0:
            ratios.append(v / r)
        ratio = f"{v / r:.3f}" if r > 0 else "nan"
        summary.append((case, f"{v:.3f}", f"{r:.3f}", ratio, *allocations[case]))
    with (results / "summary.csv").open("w") as out:
        writer = csv.writer(out, lineterminator="\n")
        writer.writerow(("case", "villanelle_ns", "rust_ns", "ratio",
                         "villanelle_allocations", "villanelle_peak_bytes",
                         "villanelle_requested_bytes", "rust_allocations", "rust_peak_bytes",
                         "rust_requested_bytes"))
        writer.writerows(summary)
    (results / "environment.json").write_text(json.dumps(
        {"before": before, "after": after, "trials": args.trials,
         "repetitions": args.repetitions, "check": built[0], "test": built[1],
         "aggregate_types_added_rb14": built[2]},
        indent=2) + "\n")

    print("| Case | Villanelle ns | Rust ns | Ratio | Allocations (V / R) |")
    print("| --- | ---: | ---: | ---: | ---: |")
    for row in summary:
        print(f"| {row[0]} | {row[1]} | {row[2]} | {row[3]} | {row[4]} / {row[7]} |")
    print(f"worst ratio {max(ratios):.3f}, geometric mean "
          f"{statistics.geometric_mean(ratios):.3f}, load {before['load']} -> {after['load']}")
