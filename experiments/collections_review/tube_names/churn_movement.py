"""Count work requested in the generated IR, outside the timing runs."""
import csv
from pathlib import Path
import platform
import re
import subprocess
import sys
import tempfile

import churn_measure as study
from churn_check import HERE, validate, v2_measure
from movement import COUNTERS

TYPES = (("label", 32), ("tube", 160), ("record", 192))


def instrument(module):
    for name in ("memcmp", "memcpy", "memmove"):
        assert f"@{name}(" in module
        module = module.replace(f"@{name}(", f"@tracked_{name}(")
    for signature in ("i1 @vn2_str_eq", "i32 @vn2_str_cmp"):
        head = f"define internal fastcc {signature}(ptr %a, ptr %b) nounwind {{\nentry:\n"
        assert module.count(head) == 1
        module = module.replace(head, head + "  call void @comparison()\n")
    # These are typed whole-value stores, including temporaries, before
    # optimisation. The final machine code can eliminate or combine them.
    label, = re.findall(r"^(%vn2\.struct\.\d+) = type \{ %vn2\.string, i64 \}$", module, re.M)
    tube, = re.findall(r"^(%vn2\.struct\.\d+) = type \{ i64, %vn2\.vec, %vn2\.vec, i64, "
                       r"%vn2\.variant\.\d+, i64, %vn2\.struct\.\d+, i64, i64, i64, i32, i32, i32, i32 \}$",
                       module, re.M)
    record, = re.findall(r"^(%vn2\.struct\.\d+) = type \{ " + re.escape(f"{label}, {tube}") + r" \}$",
                         module, re.M)
    for index, name in enumerate((label, tube, record)):
        target = f"  store {name} "
        assert target in module
        module = module.replace(target, f"  call void @layout_store(i32 {index})\n" + target)
    return module + "\ndeclare void @comparison()\ndeclare void @layout_store(i32)\n"


def bridge():
    src = (HERE / "churn.c").read_text()
    counters = COUNTERS + """
static uint64_t writes[3], saved[7];

void layout_store(uint32_t i) {
    if (i >= 3) abort();
    writes[i]++;
}
"""
    for name, size in TYPES:
        tag = "schedule" if name == "tube" else "slots"
        counters += f'_Static_assert(sizeof(vn2_struct_{tag}__{name}) == {size}, "{name} size");\n'
    changes = [
        ("struct cost {", counters + "\nstruct cost {"),
        ("peak = live;\n        calls", """peak = live;
        comparisons = compared = copied = shifted = 0;
        memset(writes, 0, sizeof(writes));
        calls"""),
        ("meter.after = live;", """meter.after = live;
        saved[0] = comparisons;
        saved[1] = compared;
        saved[2] = copied;
        saved[3] = shifted;
        for (int i = 0; i < 3; ++i) saved[4+i] = writes[i];"""),
        ('    printf("%.3f,', r"""    for (int i = 0; i < 7; ++i) printf("%" PRIu64 "%c", saved[i], i == 6 ? '\n' : ',');
    """ + 'printf("%.3f,'),
    ]
    for previous, changed in changes:
        assert src.count(previous) == 1, previous
        src = src.replace(previous, changed)
    return src


def check_stores(case, script, layout, phase, values):
    # Counts in the measured IR, including initialisation of temporaries.
    # An append writes five tubes. Clearing writes the whole
    # empty state in both inline cases and drops just the box otherwise.
    initial = case[0] if phase == "full" else 0
    holes = initial - case[1] if initial else 0
    insertions = initial + script.replacements
    deletions = holes + script.replacements
    labels = 3 * (insertions + deletions)
    tubes = 5 * initial + 4 * holes + 8 * script.replacements
    if layout == 2:
        tubes -= 3 * deletions
    records = insertions + deletions if layout == 0 else 0
    assert values[4:] == (labels, tubes, records), (case, layout, phase, values)
    if case[0] < 160:
        width = 200 if case[2] == "wide" else 8
        copies = insertions * width + (7 - width if initial else 0)
        assert values[2:4] == (copies, 0), (case, layout, phase, values)


def measure(vn2, directory, result):
    program = HERE / "churn.rails"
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
            common = None
            for layout, name in enumerate(study.LAYOUTS):
                cmd = (directory / "count", str(layout), phase, script.file, "1")
                output = subprocess.run(cmd, text=True, capture_output=True, check=True)
                counts, output.stdout = output.stdout.split("\n", 1)
                validate(output, script.result, 1, False, phase)
                values = tuple(map(int, counts.split(",")))
                assert len(values) == 7 and min(values) >= 0
                comparisons, compared, copies, moves = values[:4]
                if common is None:
                    common = values[:4]
                assert common == values[:4], (case, phase, name, values, common)
                assert comparisons >= study.STEPS and compared > 0
                if phase == "work":
                    assert copies >= script.replacements * (200 if case[2] == "wide" else 8)
                    if case[0] < 160:
                        assert moves == 0
                check_stores(case, script, layout, phase, values)
                typed = sum(count * size for count, (_, size) in zip(values[4:], TYPES))
                records.append((*case, name, phase, *values, typed))
    fields = ("peak_tubes", "live", "mode", "layout", "phase", "comparisons",
              "memcmp_bytes", "memcpy_bytes", "memmove_bytes", "label_stores",
              "tube_stores", "record_stores", "typed_bytes")
    with result.open("x") as stream:
        writer = csv.writer(stream, lineterminator="\n")
        writer.writerow(fields)
        writer.writerows(records)
    print(len(records), "movement profiles")


if __name__ == "__main__":
    with tempfile.TemporaryDirectory(prefix="tube-movement-") as work:
        measure(Path(sys.argv[1]).resolve(), Path(work), Path(sys.argv[2]))
