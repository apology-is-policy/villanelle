"""Which shape of the select's condition keeps `!unpredictable` through
LLVM's -O3 (review finding RB31, oracle section 16.206).

Restores the owning-row probe of oracle section 16.81 (commit PROBE) into a
scratch directory beside a copy of `v2/library`, emits its module with VN2,
and writes two variants of the instance of `bound`, by text, at the select
`‽ advance → middle │ base`:

- `tag`: `advance` computed after the decision by selects on the decided
  tag, where the emitted code stores it in each arm;
- `barrier`: `advance` passed through an empty inline assembly.

Each module goes through `opt -O3` and `llc -O3` for x86-64, and the script
prints, for the search loop of `lower` in each, its conditional moves and
jumps, and how many selects keep the mark.

Usage (from the repository root, LLVM's tools in LLVM):
    python3 -B experiments/ordered_bounds/rb31_shapes.py VN2 LLVM [PROBE]
"""
import re
import subprocess
import sys
import tempfile
from pathlib import Path

vn2, llvm = sys.argv[1], Path(sys.argv[2])
probe = sys.argv[3] if len(sys.argv) > 3 else "e574f7ba"
root = Path.cwd()


def run(*command, **options):
    return subprocess.run(command, check=True, capture_output=True, text=True, **options).stdout


with tempfile.TemporaryDirectory() as scratch:
    scratch = Path(scratch)
    subprocess.run(f"git archive {probe} experiments/ordered_bounds/owned_probe | tar -x -C {scratch}",
                   shell=True, check=True)
    subprocess.run(["cp", "-R", str(root / "v2/library"), str(scratch / "v2_library")], check=True)
    (scratch / "v2").mkdir()
    (scratch / "v2_library").rename(scratch / "v2" / "library")
    module = run(vn2, "emit-llvm", str(scratch / "experiments/ordered_bounds/owned_probe/probe.rails"))
    marked = re.search(r"  (%r\d+) = select i1 (%r\d+), i64 (%r\d+), i64 (%r\d+), !unpredictable !\{\}\n",
                       module)
    assert marked, "no marked select"
    condition = marked.group(2)
    load = re.search(rf"  {condition} = load i1, ptr (%slot_\d+)\n", module)
    # Since the fix of RB31 the compiler reads the condition through the tag
    # itself; then only the emitted module is measured.
    slot = load.group(1) if load else None
    # The decision before it: the switch on its tag, and the arms' stores to the slot.
    head = module[:load.start()] if load else ""
    variants = {"emitted": module}
    switches = list(re.finditer(r"  switch i32 (%r\d+), label", head))
    switch = switches[-1] if load else None
    tag = switch.group(1) if load else None
    stores = re.findall(rf"  store i1 (true|false|%r\d+), ptr {slot}\n", head[switch.end():]) \
        if load else ["true", "true", "true"]
    assert len(stores) == 3, stores
    loads = dict(re.findall(r"  (%r\d+) = load i1, ptr (%slot_\d+)\n", head[switch.end():])) \
        if load else {}
    values = [loads.get(value, value) for value in stores]
    picked = []
    for index, value in enumerate(values):
        if value.startswith("%slot_"):
            picked.append(f"  %rb31_v{index} = load i1, ptr {value}\n")
            values[index] = f"%rb31_v{index}"
    tag_shape = (
        "".join(picked)
        + f"  %rb31_e0 = icmp eq i32 {tag}, 0\n"
        + f"  %rb31_e1 = icmp eq i32 {tag}, 1\n"
        + f"  %rb31_s = select i1 %rb31_e1, i1 {values[1]}, i1 {values[2]}\n"
        + f"  {condition} = select i1 %rb31_e0, i1 {values[0]}, i1 %rb31_s\n"
    )
    barrier_shape = (
        f"  %rb31_l = load i1, ptr {slot}\n"
        + "  %rb31_z = zext i1 %rb31_l to i8\n"
        + '  %rb31_b = call i8 asm "", "=r,0"(i8 %rb31_z)\n'
        + f"  {condition} = trunc i8 %rb31_b to i1\n"
    )
    if load:
        variants["tag"] = module.replace(load.group(0), tag_shape, 1)
        variants["barrier"] = module.replace(load.group(0), barrier_shape, 1)
    print("| Shape | Marked selects after -O3 | cmov in `lower` | Jumps in `lower` |")
    print("| --- | ---: | ---: | ---: |")
    for name, text in variants.items():
        source = scratch / f"{name}.ll"
        source.write_text(text)
        optimized = scratch / f"{name}.O3.ll"
        run(str(llvm / "opt"), "-O3", "-S", str(source), "-o", str(optimized))
        marks = sum("!unpredictable" in line and " select " in line
                    for line in optimized.read_text().splitlines())
        assembly = run(str(llvm / "llc"), "-O3", "-mtriple=x86_64-unknown-linux-gnu",
                       str(optimized), "-o", "-")
        body = assembly.split("vn2_call_lower:", 1)[1]
        body = re.split(r"\n[A-Za-z_][A-Za-z0-9_]*:", body, maxsplit=1)[0]
        cmov = len(re.findall(r"\tcmov", body))
        jumps = len(re.findall(r"\tj[a-z]+\t", body))
        print(f"| {name} | {marks} | {cmov} | {jumps} |")
