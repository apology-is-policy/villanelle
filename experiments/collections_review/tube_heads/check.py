"""Run all Villanelle head scripts through both measured executables."""
from collections import Counter
import json
from pathlib import Path
import platform
import subprocess
import sys
import tempfile

HERE = Path(__file__).resolve().parent
DRIVER = HERE.parent / "tube_names"
# The driver imports a helper from the experiments root. Restore
# the search path so measure and compare refer to this study.
original = sys.path.copy()
try:
    sys.path.insert(0, str(DRIVER))
    from churn_check import CASES, encode, validate, v2_measure
    from churn_bulk import change, instrument, PROBE
finally:
    sys.path[:] = original


def examples(swing=False):
    source = (HERE / ("swing.rails" if swing else "heads.rails")).read_text()
    cases = CASES.findall(source)
    assert len(cases) == source.count("//! run ") == (183 if swing else 124)
    for layout, peak, stride, names, words, first, last in cases:
        yield (int(layout), int(peak), int(stride), json.loads(names), json.loads(words),
               (int(first), int(last)) if first else None)


def check(directory, binary, swing=False):
    totals = Counter()
    path = directory / "commands.bin"
    for layout, peak, stride, names, words, expected in examples(swing):
        encode(path, peak, stride, names, words)
        for phase in ("work", "full"):
            cmd = (directory / binary, str(layout), phase, path, "3")
            result = subprocess.run(cmd, text=True, capture_output=True, timeout=15)
            validate(result, expected, 3, binary.endswith("-counted"), phase)
            totals["refused" if expected is None else "accepted"] += 1
    want = {"accepted": 156, "refused": 210} if swing else {"accepted": 144, "refused": 104}
    assert totals == want, totals
    print(binary, totals["accepted"], "accepted", totals["refused"], "refused")


def build(vn2, directory, swing=False):
    program = HERE / ("swing.rails" if swing else "heads.rails")
    extra = ["--cfg", "swing"] if swing else []
    build_pair(vn2, directory, program, extra, lambda path, name: check(path, name, swing))


def build_pair(vn2, directory, program, extra, verify, *, clock=None):
    module, _ = v2_measure.declared(v2_measure.run(vn2, "emit-llvm", program).stdout)
    header = v2_measure.run(vn2, "emit-c", program).stdout
    (directory / "module.h").write_text(header)
    linker = ["-fuse-ld=lld"] if platform.system() == "Linux" else []
    if clock is not None:
        linker.append(f"-DTUBE_CLOCK={clock}")
    for name, ir in [("villanelle", module), ("villanelle-counted", v2_measure.counted(module))]:
        (directory / "module.ll").write_text(ir)
        subprocess.run(["clang", "-O3", "-flto", "-c", "module.ll", "-o", "module.o"],
                       check=True, cwd=directory)
        subprocess.run(["clang", "-O3", "-flto", "-Wall", "-Wextra", "-Werror", *linker,
                        "-I.", "module.o", DRIVER / "churn.c", "-o", name], check=True, cwd=directory)
        verify(directory, name)
    for name, flags in [("rust", []), ("rust-counted", ["--cfg", "allocation_counts"])]:
        subprocess.run(["rustc", "--edition=2021", "-D", "warnings", "-C", "opt-level=3",
                        *extra, *flags, HERE / "heads.rs", "-o", directory / name], check=True)
        verify(directory, name)


if __name__ == "__main__":
    with tempfile.TemporaryDirectory(prefix="tube-heads-") as work:
        assert sys.argv[2:] in ([], ["--swing"])
        build(Path(sys.argv[1]).resolve(), Path(work), "--swing" in sys.argv)
