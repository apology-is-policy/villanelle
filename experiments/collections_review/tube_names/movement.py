"""Count string comparisons and explicit bulk copies in the Rails operations."""
import csv
from pathlib import Path
import platform
import sys
import tempfile

from measure import CASES, HERE, arguments, check, v2_measure

COUNTERS = r"""
static uint64_t comparisons, compared, copied, shifted;
void comparison(void) { comparisons++; }
int tracked_memcmp(const void *p, const void *q, size_t n) {
    compared += n;
    return memcmp(p, q, n);
}
void *tracked_memcpy(void *p, const void *q, size_t n) {
    copied += n;
    return memcpy(p, q, n);
}
void *tracked_memmove(void *p, const void *q, size_t n) {
    shifted += n;
    return memmove(p, q, n);
}
"""


def measure(vn, result):
    program = HERE / "names.rails"
    run = v2_measure.run
    ir, _ = v2_measure.declared(run(vn, "emit-llvm", str(program)).stdout)
    for symbol in ("memcmp", "memcpy", "memmove"):
        assert f"@{symbol}(" in ir
        ir = ir.replace(f"@{symbol}(", f"@tracked_{symbol}(")
    for signature in ("i1 @vn2_str_eq", "i32 @vn2_str_cmp"):
        head = f"define internal fastcc {signature}(ptr %a, ptr %b) nounwind {{\nentry:\n"
        assert ir.count(head) == 1
        ir = ir.replace(head, head + "  call void @comparison()\n")
    ir += "\ndeclare void @comparison()\n"
    driver = (HERE / "driver.c").read_text()
    driver = driver.replace("int main(", COUNTERS + "\nint main(")
    driver = driver.replace("    int32_t tag = call", """
    comparisons = compared = copied = shifted = 0;
    int32_t tag = call""").replace("    if (live != base", r"""
    fprintf(stderr, "%llu,%llu,%llu,%llu\n",
            (unsigned long long)comparisons, (unsigned long long)compared,
            (unsigned long long)copied, (unsigned long long)shifted);
    if (live != base""")
    with tempfile.TemporaryDirectory() as tmp:
        base = Path(tmp)
        (base / "module.ll").write_text(ir)
        (base / "module.h").write_text(run(vn, "emit-c", str(program)).stdout)
        (base / "driver.c").write_text(driver)
        linker = ["-fuse-ld=lld"] if platform.system() == "Linux" else []
        run("clang", "-O3", "-flto", "-Wall", "-Wextra", "-Werror",
            "-Wno-override-module", *linker, "module.ll", "driver.c", "-o", "count", cwd=base)
        result.mkdir(parents=True, exist_ok=True)
        with (result / "movement.csv").open("w") as f:
            writer = csv.writer(f, lineterminator="\n")
            writer.writerow(("case", "string_comparisons", "memcmp_requested_bytes",
                             "memcpy_bytes", "memmove_bytes"))
            for case, (layout, n, mode) in CASES.items():
                trial = run(str(base / "count"), *arguments(case, 1))
                check(case, 1, trial.stdout.split(",")[4:])
                count, compared, copied, shifted = map(int, trial.stderr.split(","))
                if layout == "build":
                    payload = sum(200 if mode == 2 else 6 + i % 5 for i in range(n))
                    assert copied >= payload
                else:
                    assert count >= 2048 and copied == shifted == 0
                    if layout == "scan":
                        assert count <= n * 2048
                if mode == 2:
                    assert compared == count * 200
                writer.writerow((case, count, compared, copied, shifted))


if __name__ == "__main__":
    measure(str(Path(sys.argv[1]).resolve()), Path(sys.argv[2]))
