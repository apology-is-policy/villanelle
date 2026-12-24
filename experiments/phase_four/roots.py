"""Where the root of a large map makes its scan slow (review finding RB39).

    python3 -B experiments/phase_four/roots.py [NAME=]VN2... [-- ENTRIES...]

Builds the scan of `ordered_maps/v2/maps_u32.rails` with each compiler and runs it on one map whose
root node is copied to every eighth byte of a page (`roots.c`). A position is slow where its scan
takes three times the median of all of them. An allocator gives multiples of 16 only, so a slow
position that is not one of those is met by no program.
"""
import mmap
from pathlib import Path
import statistics
import sys
import tempfile

EXPERIMENTS = Path(__file__).resolve().parent.parent
sys.path.insert(0, str(EXPERIMENTS))
import v2_measure  # noqa: E402


def main():
    cut = sys.argv.index("--") if "--" in sys.argv else len(sys.argv)
    sizes = [int(entries) for entries in sys.argv[cut + 1:]] or [16384, 32768, 65536]
    kernel = EXPERIMENTS / "ordered_maps" / "v2" / "maps_u32.rails"
    print("| Compiler | Entries | Positions | Median, ns an entry | Slow, and its ns an entry | Of these multiples of 16 |")
    print("| --- | ---: | ---: | ---: | --- | ---: |")
    for given in sys.argv[1:cut]:
        name, _, vn2 = given.rpartition("=")
        with tempfile.TemporaryDirectory(prefix="vn2-roots-") as scratch:
            into = Path(scratch)
            module, _ = v2_measure.declared(v2_measure.run(vn2, "emit-llvm", str(kernel)).stdout)
            (into / "module.ll").write_text(module)
            (into / "module.h").write_text(v2_measure.run(vn2, "emit-c", str(kernel)).stdout)
            v2_measure.run("clang", "-O3", "-I", str(EXPERIMENTS), "-I", scratch, "-Wall", "-Wextra",
                           "-Werror", "-Wno-override-module", "module.ll",
                           str(EXPERIMENTS / "phase_four" / "roots.c"), "-o", "roots", cwd=into)
            for entries in sizes:
                lines = v2_measure.run(str(into / "roots"), str(entries), str(mmap.PAGESIZE)).stdout.split()
                times = {int(at): float(ns) for at, ns in (line.split(",") for line in lines)}
                median = statistics.median(times.values())
                slow = {at: ns for at, ns in times.items() if ns > 3 * median}
                told = ", ".join(f"{at:#x}: {ns:.1f}" for at, ns in list(slow.items())[:8]) or "none"
                print(f"| {name or vn2} | {entries} | {len(times)} | {median:.2f} | {told} "
                      f"| {sum(at % 16 == 0 for at in slow)} |", flush=True)


if __name__ == "__main__":
    main()
