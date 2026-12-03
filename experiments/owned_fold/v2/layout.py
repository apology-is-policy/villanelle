"""Where the gap of the fold that ends at its first reading comes from: one
driver, one interface, four callees.

`measure.py` times the compiled kernel through `driver.c` and Rust's fold
through `fold.rs`'s own loop. Here every binary but the last is `driver.c`
linked with a different `vn2_call_fold`, all behind the C interface of
`vn2 emit-c` (the vector by reference, the total through the slot of the
end), so that only the callee differs:

- `villanelle`: the module that `vn2 emit-llvm` gives, at -O3 -flto;
- `villanelle-unrotated`: the same module with LLVM's loop rotation held off
  (`-rotation-max-header-size=0`, at compile and at link time);
- `c`: `c_fold.c`, the fold written in C, at -O3 -flto;
- `rust-behind-c`: `rust_fold.rs`, Rust's fold, exported under that name and
  interface, a static library at -C opt-level=3;
- `rust`: `fold.rs` with its own loop, as `measure.py` runs it.

Rounds alternate the order of the binaries; each prints ns per fold, and the
script prints medians and the ratio of each to `rust`, and checks that every
binary gives every case the same end, total and sum as the others.

Usage (from the repository root):
    python3 -B experiments/owned_fold/v2/layout.py VN2 [ROUNDS]
"""
import os
from pathlib import Path
import statistics
import sys
import tempfile

HERE = Path(__file__).resolve().parent
sys.path.insert(0, str(HERE.parent.parent))
import v2_measure  # noqa: E402

run = v2_measure.run
CASES = {
    "empty": ("0", "0", "0", "0", "1"),
    "target-first/256": ("256", "0", "0", "256", "1"),
    "target-last/256": ("256", "0", "0", "256", "256"),
    "random/256": ("256", "0", "0", "256", "random"),
    "exhausted/4096": ("4096", "0", "0", "4096", "4097"),
}
REPETITIONS = "200000"
UNROTATED = ["-mllvm", "-rotation-max-header-size=0", "-Wl,-mllvm,-rotation-max-header-size=0"]
BINARIES = ("villanelle", "villanelle-unrotated", "c", "rust-behind-c", "rust")


def build(vn2, into):
    program = HERE / "fold.rails"
    module, _ = v2_measure.declared(run(str(vn2), "emit-llvm", str(program)).stdout)
    (into / "module.ll").write_text(module)
    (into / "module.h").write_text(run(str(vn2), "emit-c", str(program)).stdout)
    for name in ("driver.c", "c_fold.c"):
        (into / name).write_text((HERE / name).read_text())
    clang = ["clang", "-O3", "-flto", "-Wall", "-Wextra", "-Werror", "-Wno-override-module"]
    run(*clang, "module.ll", "driver.c", "-o", "villanelle", cwd=into)
    run(*clang, *UNROTATED, "module.ll", "driver.c", "-o", "villanelle-unrotated", cwd=into)
    run(*clang, "c_fold.c", "driver.c", "-o", "c", cwd=into)
    run("rustc", "--edition", "2021", "--crate-type=staticlib", "-C", "opt-level=3",
        "-C", "panic=abort", str(HERE / "rust_fold.rs"), "-o", str(into / "librust_fold.a"))
    run("clang", "-O3", "-Wall", "-Wextra", "-Werror", "driver.c", "librust_fold.a",
        "-o", "rust-behind-c", cwd=into)
    run("rustc", "--edition", "2021", "-C", "opt-level=3", str(HERE / "fold.rs"),
        "-o", str(into / "rust"))


def main():
    vn2 = Path(sys.argv[1]).resolve()
    rounds = int(sys.argv[2]) if len(sys.argv) > 2 else 11
    with tempfile.TemporaryDirectory() as directory:
        into = Path(directory)
        build(vn2, into)
        times = {(case, b): [] for case in CASES for b in BINARIES}
        results = {}
        for r in range(rounds):
            order = BINARIES if r % 2 == 0 else tuple(reversed(BINARIES))
            for case, arguments in CASES.items():
                for b in order:
                    fields = run(str(into / b), *arguments, REPETITIONS).stdout.strip().split(",")
                    times[(case, b)].append(float(fields[0]))
                    got = tuple(fields[4:])
                    assert results.setdefault(case, got) == got, (case, b, got, results[case])
    print("load", tuple(round(x, 2) for x in os.getloadavg()))
    print("case," + ",".join(f"{b} ns,{b} ratio" for b in BINARIES))
    for case in CASES:
        m = {b: statistics.median(times[(case, b)]) for b in BINARIES}
        print(case + "," + ",".join(f"{m[b]:.3f},{m[b] / m['rust']:.3f}" for b in BINARIES))


main()
