"""Count bulk memory operations in two separately optimised modules.

Use clang from the LLVM release used by rustc. Reuse the instrumentation
of the tube layout measurement. The timing runs use unmodified binaries.
"""
from argparse import ArgumentParser
import csv
from pathlib import Path
import subprocess
import tempfile

import measure as study
import movement
import swing
from check import HERE, DRIVER, PROBE, change, instrument, validate, v2_measure


def build(directory, vn2, cc, transitions=False, probe=PROBE, observe=instrument):
    def run(*cmd):
        subprocess.run(cmd, check=True, cwd=directory)

    (directory / "probe.c").write_text(probe)
    run(cc, "-O2", "-Wall", "-Wextra", "-Werror", "-c", "probe.c")
    files = ("board.rs", "directory.rs")
    for name in files + (("swing.rs",) if transitions else ()):
        (directory / name).write_bytes((HERE / name).read_bytes())
    source = (HERE / "heads.rs").read_text()
    source = change(source, "fn main() {", """unsafe extern "C" { fn mark(step: u32); }
#[unsafe(no_mangle)]
pub fn study_main() {""")
    source = change(source, "let start = Instant::now();",
                    "unsafe { mark(0); }\n    let start = Instant::now();")
    source = change(source, "let nanos = start.elapsed().as_nanos();",
                    "let nanos = start.elapsed().as_nanos();\n    unsafe { mark(1); }")
    (directory / "study.rs").write_text(source)
    (directory / "driver.rs").write_text("""unsafe extern "Rust" { fn study_main(); }
fn main() { unsafe { study_main() } }
""")
    run("rustc", "--edition=2021", "-D", "warnings", "-Copt-level=3", "-Ccodegen-units=1",
        *(["--cfg", "swing"] if transitions else []),
        "--crate-type=lib", "--emit=llvm-ir", "study.rs", "-o", "rust.ll")
    program = HERE / ("swing.rails" if transitions else "heads.rails")
    module, _ = v2_measure.declared(v2_measure.run(vn2, "emit-llvm", program).stdout)
    (directory / "module.ll").write_text(module)
    (directory / "module.h").write_text(v2_measure.run(vn2, "emit-c", program).stdout)
    source = change((DRIVER / "churn.c").read_text(), "if (phase == 0) {",
                    "extern void mark(unsigned);\n    mark(phase);\n    if (phase == 0) {")
    (directory / "driver.c").write_text(source)
    run(cc, "-O3", "-S", "-emit-llvm", "module.ll", "-o", "villanelle.ll")
    for lang in study.LANGUAGES:
        file = directory / f"{lang}.ll"
        (directory / "count.ll").write_text(observe(file.read_text()))
        run(cc, "-O0", "-Xclang", "-disable-llvm-passes", "-c", "count.ll", "-o", f"{lang}.o")
    run(cc, "-O3", "-Wall", "-Wextra", "-Werror", "driver.c", "villanelle.o", "probe.o",
        "-o", "villanelle")
    run("rustc", "--edition=2021", "-D", "warnings", "driver.rs", "-Clink-arg=rust.o",
        "-Clink-arg=probe.o", "-o", "rust")


def default_visits(case):
    """Count updates to slot zero and pauses the clock ends on it."""
    words = study.inputs(*case)[-1]
    changed = resumed = 0
    until = 1 if words[0] == 4 else None
    for i in range(1, len(words), 3):
        op, slot, arg = words[i:i + 3]
        if slot == 0 and 1 <= op <= 7:
            changed += 1
            if op == 5:
                until = arg
            elif op == 7:
                until = None
        if op == 8 and until is not None and until <= arg:
            resumed += 1
            until = None
    return changed, resumed


def transition_hits(case, layout, phase, row):
    fills, rem = divmod(row["initial_position_bytes"], 8)
    counts = (row["walks"], row["reads"], *(row[k] for k in movement.HEAP), row["builds"], fills)
    assert rem == 0
    assert movement.transition(case, layout, phase, counts) == (row["entry_bytes"], row["position_bytes"])
    # Slot zero is checked once per walk or build and on each
    # update. A cache or an active index checks an update again.
    hits = row["walks"] + row["builds"]
    cutoff = {"drop_two": 2, "drop_one": 1}.get(layout, 0)
    active = layout != "scan"
    words = swing.inputs(*case)[-1]
    for i in range(1, len(words), 3):
        op, slot, _ = words[i:i + 3]
        if op == 10 and slot == cutoff:
            active = False
        elif op == 11 and slot == 2 and cutoff:
            active = True
        elif op == 1 and slot == 0:
            hits += 1 + active
    return hits


def verify(case, phase, layout, lang, counts, logical, visits):
    calls, compared, copied, shifted = counts
    assert min(counts) >= 0 and compared >= calls
    assert (calls == 0) == (compared == 0)
    # Checking slot zero compares its name with the permanent label.
    # A walk checks it once. Cached and indexed updates recheck it.
    if visits is None:
        hits = transition_hits(case, layout, phase, logical)
    else:
        changed, resumed = visits
        hits = logical["walks"] + changed
        if layout != "scan":
            hits += changed
        if layout == "indexed":
            hits += 2 * resumed + int(phase == "full")
    # In this Rust build each sift swap shifts one entry and so does
    # swap_remove, including a removal at the last position.
    swaps = logical["note"] - logical["rise"] - logical["sink"]
    assert swaps >= 0
    moved = 24 * (swaps + logical["remove_at"]) if lang == "rust" else 0
    other = calls - hits, compared - 7 * hits, shifted - moved
    assert min(other) >= 0, (case, layout, lang, counts)
    if visits is None:
        # All of these workloads repeatedly remove and recreate
        # names at the end of the list. Only setup moves tree nodes.
        assert other[0] > 0 and other[0] * 7 <= other[1] <= other[0] * 8
        if phase == "work":
            assert other[2] == 0, (case, counts)
    elif phase == "work" and case[2] != "churn":
        assert other == (0, 0, 0), (case, layout, lang, counts)
    elif case[2] == "churn":
        assert other[0] > 0 and copied >= 8 * (study.STEPS // 4), (case, counts)
    if case[0] < 160:
        assert other[2] == 0, (case, counts)
    return other


def measure(directory, earlier, output, transitions=False):
    workload = swing if transitions else study
    with earlier.open() as stream:
        samples = iter(list(csv.DictReader(stream)))
    rows = []
    for case in workload.CASES:
        script = workload.prepare(directory, *case)
        visits = None if transitions else default_visits(case)
        for phase in ("work", "full"):
            common = {}
            for layout, name in enumerate(workload.LAYOUTS):
                previous = next(samples)
                assert list(previous.values())[:5] == [*map(str, case), name, phase]
                logical = {k: int(v) for k, v in list(previous.items())[5:]}
                for lang in study.LANGUAGES:
                    cmd = (directory / lang, str(layout), phase, script.file, "1")
                    result = subprocess.run(cmd, text=True, capture_output=True, check=True)
                    counts, result.stderr = result.stderr.split("\n", 1)
                    validate(result, script.result, 1, False, phase)
                    values = tuple(map(int, counts.split(",")))
                    group = verify(case, phase, name, lang, values, logical, visits)
                    assert group == common.setdefault(lang, group), (case, name, lang)
                    rows.append((*case, name, lang, phase, *values))
    assert next(samples, None) is None
    columns = ["peak_tubes", "live", "mode", "layout", "language", "phase",
               "memcmp_calls", "memcmp_bytes", "memcpy_bytes", "memmove_bytes"]
    study.write(output, columns, rows)
    print(len(rows), "optimised profiles")


if __name__ == "__main__":
    parser = ArgumentParser(description=__doc__)
    parser.add_argument("vn2", type=Path)
    parser.add_argument("earlier", type=Path, help="output of movement.py")
    parser.add_argument("output", type=Path)
    parser.add_argument("--clang", default="clang")
    parser.add_argument("--swing", action="store_true")
    args = parser.parse_args()
    with tempfile.TemporaryDirectory(prefix="tube-bulk-") as work:
        build(Path(work), args.vn2.resolve(), args.clang, args.swing)
        measure(Path(work), args.earlier, args.output, args.swing)
