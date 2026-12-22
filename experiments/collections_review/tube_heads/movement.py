"""Count inspections and logical heap writes in a separate Villanelle run."""
from argparse import ArgumentParser
from pathlib import Path
import platform
import re
import subprocess
import tempfile

import measure as study
import swing
from check import HERE, DRIVER, change, validate, v2_measure

HEAP = ("insert", "remove_at", "rise", "sink", "note")
EVENTS = ("scan__select", "scan__read", *(f"heap__{x}_27e8_ranked__first_27e9_" for x in HEAP),
          "index__create")
COUNTERS = r"""
_Static_assert(sizeof(vn2_struct_scan__head) == 24, "heap entry");
_Static_assert(sizeof(size_t) == 8, "position");
static uint64_t visits[9], observed[9];

void visit(uint32_t i) {
    if (i >= 9) abort();
    visits[i]++;
}
"""


def body(module, name):
    """Recover the private call target of a single public adapter."""
    wrapper, = re.findall(r"^define i32 @vn2_call_" + name + r"\(.*?^\}", module, re.M | re.S)
    func, = re.findall(r"call fastcc i32 (@vn2_ctrl_\d+)\(", wrapper)
    impl, = re.findall(r"^define internal fastcc i32 " + func + r"\(.*?^\}", module, re.M | re.S)
    return impl


def instrument(module):
    for i, name in enumerate(EVENTS):
        impl = body(module, name)
        measured = change(impl, "\nentry:\n", f"\nentry:\n  call void @visit(i32 {i})\n")
        module = change(module, impl, measured)
    # A reused slot can call grow without entering its loop. Count
    # only the sentinel stores that initialize new positions.
    impl = body(module, "ranked__grow")
    init, = re.findall(r"^  store i64 18446744073709551615, ptr %\w+$", impl, re.M)
    measured = change(impl, init, init + "\n  call void @visit(i32 8)")
    module = change(module, impl, measured)
    return module + "\ndeclare void @visit(i32)\n"


def bridge():
    src = (DRIVER / "churn.c").read_text()
    src = change(src, "struct cost {", COUNTERS + "\nstruct cost {")
    src = change(src, "        peak = live;", "        peak = live;\n        memset(visits, 0, sizeof(visits));")
    src = change(src, "meter.after = live;",
                 "meter.after = live;\n        memcpy(observed, visits, sizeof(visits));")
    emit = r"""    for (int i = 0; i < 9; ++i) printf("%" PRIu64 "%c", observed[i], i == 8 ? '\n' : ',');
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
    assert walks == 0
    if not full:
        if mode == "inspect":
            assert not any(counts)
        if mode in ("ready", "delay"):
            assert reads == adds == removes == steps
            assert sinks == steps * int(live > 1)
        if mode == "pause":
            assert adds >= live and removes >= live
    return heap_bytes(adds, removes, rises, sinks, notes)


def heap_bytes(adds, removes, rises, sinks, notes):
    assert rises == adds + sinks and removes >= sinks
    assert notes >= rises + sinks
    # Each rise and sink ends with one position write. Its other
    # notes count swaps. Removing a non-final entry takes one more
    # swap and is the only operation to call sink. Exclude self-swaps.
    sift_swaps = notes - rises - sinks
    swaps = sift_swaps + sinks
    entries = adds + 2 * swaps
    positions = notes + removes
    return entries * 24, positions * 8


def cache_reads(peak, high, words, full):
    # The minimum delay stays on slot zero. Ready changes and
    # removals are the only events that can invalidate a winner.
    priorities = {i: i + 1 for i in range(high)}
    walks, reads = int(full), peak * full
    live = high
    for i in range(1, len(words), 3):
        op, slot, rank = words[i:i + 3]
        best = min(priorities, key=priorities.get)
        lost = slot == best and (op == 10 or op == 1 and rank > priorities[best])
        if op == 10:
            live -= 1
            del priorities[slot]
        else:
            reads += 1
            if op == 11:
                live += 1
            elif op == 1:
                priorities[slot] = rank
            else:
                assert op == 3 and slot > 0
        if lost:
            walks += 1
            reads += live
    return walks, reads


def transition(case, layout, phase, counts):
    peak, high, mode = case
    low, _, cycles = swing.plan(high, mode)
    full = phase == "full"
    walks, reads, *heap, builds, fills = counts
    schedule = layout in ("indexed", "drop_one", "drop_two")
    cutoff = {"drop_two": 2, "drop_one": 1}.get(layout, 0)
    rebuilds = cycles if low <= cutoff else 0
    assert builds == full * schedule + rebuilds
    assert fills == 3 * peak * builds
    assert min(counts) >= 0
    words = swing.inputs(*case)[-1]
    if layout == "saved":
        assert (walks, reads) == cache_reads(peak, high, words, full)
    else:
        # Count each lookup in the mode active after that event.
        # Building at three inspects all three live slots once.
        active = schedule
        live = high
        searches = 0 if active else 3 * full
        visits = full * (peak if active else 2 * peak + high)
        for op in words[1::3]:
            if op == 10:
                live -= 1
                if live == cutoff:
                    active = False
            elif op == 11:
                live += 1
                if schedule and not active and live == 3:
                    active = True
                    visits += live
                elif active:
                    visits += 1
            else:
                assert op in (1, 3)
                visits += active
            if not active:
                searches += 1
                visits += live
        assert live == high and active == schedule
        assert (walks, reads) == (searches, visits), (case, layout, phase, counts, searches, visits)
    if not schedule:
        assert not any(heap)
        return 0, 0
    return heap_bytes(*heap)


def measure(vn2, directory, result, transitions=False):
    workload = swing if transitions else study
    program = HERE / ("swing.rails" if transitions else "heads.rails")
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
    for case in workload.CASES:
        script = workload.prepare(directory, *case)
        for phase in ("work", "full"):
            for layout, name in enumerate(workload.LAYOUTS):
                cmd = (directory / "count", str(layout), phase, script.file, "1")
                output = subprocess.run(cmd, text=True, capture_output=True, check=True)
                counts, output.stdout = output.stdout.split("\n", 1)
                validate(output, script.result, 1, False, phase)
                values = tuple(map(int, counts.split(",")))
                assert len(values) == 9 and min(values) >= 0
                if transitions:
                    traffic = transition(case, name, phase, values)
                    extra = (values[7], values[8] * 8)
                else:
                    builds = int(name == "indexed" and phase == "full")
                    assert values[7:] == (builds, 3 * case[0] * builds)
                    traffic = writes(case, name, phase, values[:7])
                    extra = ()
                records.append((*case, name, phase, *values[:7], *traffic, *extra))
    fields = ("peak_tubes", "live", "mode", "layout", "phase", "walks", "reads",
              *HEAP, "entry_bytes", "position_bytes")
    if transitions:
        fields += ("builds", "initial_position_bytes")
    study.write(result, fields, records)
    print(len(records), "logical movement profiles")


if __name__ == "__main__":
    parser = ArgumentParser(description=__doc__)
    parser.add_argument("vn2", type=Path)
    parser.add_argument("output", type=Path)
    parser.add_argument("--swing", action="store_true")
    args = parser.parse_args()
    with tempfile.TemporaryDirectory(prefix="tube-heads-") as work:
        measure(args.vn2.resolve(), Path(work), args.output, args.swing)
