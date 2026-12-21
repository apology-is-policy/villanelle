"""Count inspections and logical heap writes in a separate Villanelle run."""
from argparse import ArgumentParser
from pathlib import Path
import platform
import re
import subprocess
import tempfile

import measure as study
from check import HERE, DRIVER, validate, v2_measure
from churn_bulk import change

HEAP = ("insert", "remove_at", "rise", "sink", "note")
EVENTS = ("scan__select", "scan__read", *(f"heap__{x}_27e8_ranked__first_27e9_" for x in HEAP))
COUNTERS = r"""
_Static_assert(sizeof(vn2_struct_scan__head) == 24, "heap entry");
_Static_assert(sizeof(size_t) == 8, "position");
static uint64_t visits[7], observed[7];

void visit(uint32_t i) {
    if (i >= 7) abort();
    visits[i]++;
}
"""


def instrument(module):
    # Recover the private call target of each public adapter by name.
    for i, name in enumerate(EVENTS):
        wrapper, = re.findall(r"^define i32 @vn2_call_" + name + r"\(.*?^\}", module, re.M | re.S)
        func, = re.findall(r"call fastcc i32 (@vn2_ctrl_\d+)\(", wrapper)
        entry, = re.findall(r"^define internal fastcc i32 " + func + r"\([^\n]+\nentry:\n",
                            module, re.M)
        module = change(module, entry, entry + f"  call void @visit(i32 {i})\n")
    return module + "\ndeclare void @visit(i32)\n"


def bridge():
    src = (DRIVER / "churn.c").read_text()
    src = change(src, "struct cost {", COUNTERS + "\nstruct cost {")
    src = change(src, "        peak = live;", "        peak = live;\n        memset(visits, 0, sizeof(visits));")
    src = change(src, "meter.after = live;",
                 "meter.after = live;\n        memcpy(observed, visits, sizeof(visits));")
    emit = r"""    for (int i = 0; i < 7; ++i) printf("%" PRIu64 "%c", observed[i], i == 6 ? '\n' : ',');
"""
    return change(src, '    printf("%.3f,', emit + '    printf("%.3f,')


def writes(case, policy, phase, counts):
    n, live, mode = case
    walks, reads, adds, removes, rises, sinks, notes = counts
    assert min(counts) >= 0
    full = phase == "full"
    steps = study.STEPS
    if policy == "scan":
        assert walks == steps + 2 * full
        assert reads == steps * live + (n + live) * full
    if policy == "saved":
        assert walks <= steps + 2 * full and reads >= walks * live
        if mode == "inspect" and not full:
            assert walks == reads == 0
        if mode in ("ready", "delay") and not full:
            assert walks == steps and reads == (live + 1) * steps
    if policy != "indexed":
        assert not any(counts[2:])
        return 0, 0
    assert walks == 0 and rises == adds + sinks and removes >= sinks
    assert notes >= rises + sinks
    if not full:
        if mode == "inspect":
            assert not any(counts)
        if mode in ("ready", "delay"):
            assert reads == adds == removes == steps
            assert sinks == steps * int(live > 1)
        if mode == "pause":
            assert adds >= live and removes >= live
    # Each rise and sink ends with one position write. Its other
    # notes count swaps. Removing a non-final entry takes one more
    # swap and is the only operation to call sink. Exclude self-swaps.
    sift_swaps = notes - rises - sinks
    swaps = sift_swaps + sinks
    entries = adds + 2 * swaps
    positions = notes + removes
    return entries * 24, positions * 8


def measure(vn2, directory, result):
    program = HERE / "heads.rails"
    module, _ = v2_measure.declared(v2_measure.run(vn2, "emit-llvm", program).stdout)
    (directory / "module.ll").write_text(instrument(module))
    (directory / "module.h").write_text(v2_measure.run(vn2, "emit-c", program).stdout)
    (directory / "probe.c").write_text(bridge())
    linker = ["-fuse-ld=lld"] if platform.system() == "Linux" else []
    subprocess.run(["clang", "-O3", "-flto", "-c", "module.ll", "-o", "module.o"],
                   check=True, cwd=directory)
    subprocess.run(["clang", "-O3", "-flto", "-Wall", "-Wextra", "-Werror",
                    *linker, "module.o", "probe.c", "-o", "count"], check=True, cwd=directory)
    records = []
    for case in study.CASES:
        script = study.prepare(directory, *case)
        for phase in ("work", "full"):
            for layout, name in enumerate(study.LAYOUTS):
                cmd = (directory / "count", str(layout), phase, script.file, "1")
                output = subprocess.run(cmd, text=True, capture_output=True, check=True)
                counts, output.stdout = output.stdout.split("\n", 1)
                validate(output, script.result, 1, False, phase)
                values = tuple(map(int, counts.split(",")))
                assert len(values) == 7 and min(values) >= 0
                traffic = writes(case, name, phase, values)
                records.append((*case, name, phase, *values, *traffic))
    fields = ("peak_tubes", "live", "mode", "layout", "phase", "walks", "reads",
              *HEAP, "entry_bytes", "position_bytes")
    study.write(result, fields, records)
    print(len(records), "logical movement profiles")


if __name__ == "__main__":
    parser = ArgumentParser(description=__doc__)
    parser.add_argument("vn2", type=Path)
    parser.add_argument("output", type=Path)
    args = parser.parse_args()
    with tempfile.TemporaryDirectory(prefix="tube-heads-") as work:
        measure(args.vn2.resolve(), Path(work), args.output)
