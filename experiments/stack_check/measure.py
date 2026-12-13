"""The cost of the stack check of RB30 on recursion that fits the stack.

Usage, from the repository root on a machine with clang and rustc:
    python3 -B experiments/stack_check/measure.py VN2

`kernels.core` holds a linear recursion (`down`, 10,001 calls deep, 2,000
times) and a tree recursion (`fib(27)`, 635,621 calls, 50 times). The module
that `vn2 emit-llvm` writes is compiled as it is ("checked") and with the
check, the entry that records the limit and the argument that carries it
deleted ("without"), so the two differ in the check alone. `fib.rs` is the
same recursion in Rust. `bench.c` times the calls and prints nanoseconds a
call and a checksum, which must agree. Eleven trials alternate their order;
the medians are printed.
"""
import pathlib
import re
import statistics
import subprocess
import sys
import tempfile

HERE = pathlib.Path(__file__).resolve().parent


def main(vn2):
    work = pathlib.Path(tempfile.mkdtemp(prefix="stack_check_"))
    kernels = str(HERE / "kernels.core")
    checked = subprocess.run([vn2, "emit-llvm", kernels], check=True,
                             capture_output=True, text=True).stdout
    header = subprocess.run([vn2, "emit-c", kernels], check=True,
                            capture_output=True, text=True).stdout
    without = "\n".join(
        line for line in checked.splitlines()
        if not line.strip().startswith(("call fastcc void @vn2_stack_check",
                                        "call void @vn2_stack_enter()",
                                        "%vn2_limit = load")))
    without = re.sub(r", i64 %vn2_limit", "", without) + "\n"
    (work / "module.h").write_text(header)
    binaries = {}
    for level in ("-O0", "-O2"):
        for name, text in (("checked", checked), ("without", without)):
            (work / f"{name}.ll").write_text(text)
            out = work / f"{name}{level}"
            subprocess.run(["clang", level, "-Wno-override-module", f"{name}.ll",
                            str(HERE / "bench.c"), "-I.", "-o", str(out)],
                           check=True, cwd=work)
            binaries[(level, name)] = str(out)
    rust = work / "rust"
    subprocess.run(["rustc", "-C", "opt-level=3", str(HERE / "fib.rs"), "-o", str(rust)],
                   check=True)
    binaries[("-O3", "rust")] = str(rust)
    results = {}
    for trial in range(11):
        order = list(binaries.items())
        if trial % 2:
            order.reverse()
        for kernel in ("down", "fib"):
            for key, binary in order:
                ns, checksum = subprocess.run([binary, kernel], check=True, capture_output=True,
                                              text=True).stdout.split()
                results.setdefault((kernel, key), []).append(float(ns))
                results.setdefault((kernel, "sum"), set()).add(checksum)
    for kernel in ("down", "fib"):
        assert len(results[(kernel, "sum")]) == 1, results[(kernel, "sum")]
        for key in binaries:
            print(kernel, *key, f"{statistics.median(results[(kernel, key)]):.4f} ns")


if __name__ == "__main__":
    main(sys.argv[1])
