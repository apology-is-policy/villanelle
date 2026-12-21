"""Count comparisons and bulk memory calls in both optimised modules.

Use clang from the LLVM release used by rustc. Compile the instrumented
modules without another LLVM optimisation pass. Timings come from the
original binaries, never from this probe.
"""
from argparse import ArgumentParser
import csv
from pathlib import Path
import re
import subprocess
import tempfile

import churn_measure as study
from churn_check import HERE, validate, v2_measure


PROBE = r"""
#include <inttypes.h>
#include <stdio.h>
#include <stdlib.h>

static int active;
static uint64_t totals[4];

void mark(unsigned step) {
    if (step > 1 || active != (int)step) abort();
    active = !step;
    if (step) {
        for (int i = 0; i < 4; ++i) {
            fprintf(stderr, "%" PRIu64 "%c", totals[i], i == 3 ? '\n' : ',');
        }
    }
}

void event(unsigned kind, uint64_t len) {
    if (kind > 2) abort();
    if (active) {
        if (!kind) ++totals[0];
        totals[kind+1] += len;
    }
}
"""


def instrument(ir):
    names = {"memcmp": 0, "bcmp": 0, "memcpy": 1, "memmove": 2,
             "llvm.memcpy.p0.p0.i64": 1, "llvm.memmove.p0.p0.i64": 2}
    seen = set()
    out = []
    for line in ir.splitlines():
        target = re.search(r"\b(?:call|invoke)\s+[^@]*@((?:llvm\.)?(?:bcmp|memcmp|memcpy|memmove)[^(]*)\(", line)
        if target:
            name = target[1]
            assert name in names, name
            kind = names[name]
            # LLVM may carry length bounds on the operand, as in
            # i64 range(i64 1, 201) %name.1 for a validated tube name.
            arg, = re.findall(r", i64 (?:noundef |range\(i64 -?\d+, -?\d+\) )*"
                              r"(%[\w.]+|\d+)(?=, i1 false\)|\))", line)
            out.append(f"  call void @event(i32 {kind}, i64 {arg})")
            seen.add(kind)
        out.append(line)
    assert seen == {0, 1, 2}
    return "\n".join(out) + "\ndeclare void @event(i32, i64) nounwind\n"


def change(source, old, new):
    assert source.count(old) == 1, old
    return source.replace(old, new)


def build(directory, vn2, cc):
    def run(*cmd):
        subprocess.run(cmd, check=True, cwd=directory)

    (directory / "probe.c").write_text(PROBE)
    run(cc, "-O2", "-Wall", "-Wextra", "-Werror", "-c", "probe.c")
    source = (HERE / "churn.rs").read_text()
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
        "--crate-type=lib", "--emit=llvm-ir", "study.rs", "-o", "rust.ll")
    program = HERE / "churn.rails"
    module, _ = v2_measure.declared(v2_measure.run(vn2, "emit-llvm", program).stdout)
    (directory / "module.ll").write_text(module)
    (directory / "module.h").write_text(v2_measure.run(vn2, "emit-c", program).stdout)
    source = change((HERE / "churn.c").read_text(), "if (phase == 0) {",
                    "extern void mark(unsigned);\n    mark(phase);\n    if (phase == 0) {")
    (directory / "driver.c").write_text(source)
    run(cc, "-O3", "-S", "-emit-llvm", "module.ll", "-o", "villanelle.ll")
    for lang in study.LANGUAGES:
        file = directory / f"{lang}.ll"
        (directory / "count.ll").write_text(instrument(file.read_text()))
        run(cc, "-O0", "-Xclang", "-disable-llvm-passes", "-c", "count.ll", "-o", f"{lang}.o")
    run(cc, "-O3", "-Wall", "-Wextra", "-Werror", "driver.c", "villanelle.o", "probe.o",
        "-o", "villanelle")
    run("rustc", "--edition=2021", "-D", "warnings", "driver.rs", "-Clink-arg=rust.o",
        "-Clink-arg=probe.o", "-o", "rust")


def check(case, phase, script, lang, counts, previous):
    calls, compared, copied, shifted = counts
    assert min(counts) >= 0 and compared >= calls > 0
    assert (shifted == 0) == (case[0] < 160)
    if phase == "work":
        width = 200 if case[2] == "wide" else 8
        copies = 1 if case[0] < 160 else 2
        assert copied >= script.replacements * width * copies
    if lang == "villanelle":
        assert calls <= int(previous["comparisons"])
        assert compared == int(previous["memcmp_bytes"])
        # Some constant-sized moves become copies.
        assert copied + shifted == int(previous["memcpy_bytes"]) + int(previous["memmove_bytes"])


def measure(directory, earlier, output):
    with earlier.open() as stream:
        samples = iter(list(csv.DictReader(stream)))
    rows = []
    for case in study.CASES:
        script = study.prepare(directory, *case)
        for phase in ("work", "full"):
            common = {}
            for layout, name in enumerate(study.LAYOUTS):
                old = next(samples)
                assert [*map(str, case), name, phase] == list(old.values())[:5]
                for lang in study.LANGUAGES:
                    cmd = (directory / lang, str(layout), phase, script.file, "1")
                    result = subprocess.run(cmd, text=True, capture_output=True, check=True)
                    counts, result.stderr = result.stderr.split("\n", 1)
                    validate(result, script.result, 1, False, phase)
                    calls, compared, copied, shifted = map(int, counts.split(","))
                    check(case, phase, script, lang, (calls, compared, copied, shifted), old)
                    key = "scan" if case[0] < 160 else lang
                    assert (calls, compared, shifted) == common.setdefault(key, (calls, compared, shifted))
                    rows.append((*case, name, lang, phase, calls, compared, copied, shifted))
    assert next(samples, None) is None
    columns = ["peak_tubes", "live", "mode", "layout", "language", "phase",
               "memcmp_calls", "memcmp_bytes", "memcpy_bytes", "memmove_bytes"]
    study.write(output, columns, rows)
    print(len(rows), "optimised profiles")


if __name__ == "__main__":
    parser = ArgumentParser(description=__doc__)
    parser.add_argument("vn2", type=Path)
    parser.add_argument("earlier", type=Path, help="output of churn_movement.py")
    parser.add_argument("output", type=Path)
    parser.add_argument("--clang", default="clang")
    args = parser.parse_args()
    with tempfile.TemporaryDirectory(prefix="tube-bulk-") as work:
        build(Path(work), args.vn2.resolve(), args.clang)
        measure(Path(work), args.earlier, args.output)
