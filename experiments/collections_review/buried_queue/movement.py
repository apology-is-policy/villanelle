"""Count bytes in the Rails compiler's explicit block transfers, before LLVM."""
import csv
from pathlib import Path
import platform
import re
import subprocess
import sys
import tempfile

HERE = Path(__file__).resolve().parent
sys.path.insert(0, str(HERE.parent.parent))
import v2_measure
from measure import CASES, arguments, check

vn2 = Path(sys.argv[1]).resolve()
result = Path(sys.argv[2]).resolve()
result.mkdir(parents=True, exist_ok=True)
program = HERE / "buried.rails"
ir, _ = v2_measure.declared(v2_measure.run(str(vn2), "emit-llvm", str(program)).stdout)
for fn in ("memcpy", "memmove"):
    assert f"call ptr @{fn}(" in ir
    ir = ir.replace(f"@{fn}(", f"@counted_{fn}(")
# A vector slide uses the LLVM intrinsic. Count it separately from
# the map's calls into libc without changing the slide itself.
pattern = r"  call void @llvm\.memmove\.p0\.p0\.i64\(ptr [^,]+, ptr [^,]+, i64 ([^,]+), i1 false\)"
ir, count = re.subn(pattern, r"  call void @meter_slide(i64 \1)\n\g<0>", ir)
assert count == 4 and ir.count("call void @llvm.memmove") == count
ir += "\ndeclare void @meter_slide(i64)\n"
with tempfile.TemporaryDirectory() as tmp:
    root = Path(tmp)
    (root / "module.ll").write_text(ir)
    (root / "module.h").write_text(v2_measure.run(str(vn2), "emit-c", str(program)).stdout)
    driver = (HERE / "driver.c").read_text()
    driver = driver.replace("int main(", """
static uint64_t copied, moved, slides;
void meter_slide(uint64_t n) {
    if (counting) slides += n;
}
void *counted_memcpy(void *dst, const void *src, size_t n) {
    if (counting) copied += n;
    return memcpy(dst, src, n);
}
void *counted_memmove(void *dst, const void *src, size_t n) {
    if (counting) moved += n;
    return memmove(dst, src, n);
}
int main(""").replace("    counting = 0;", """
    fprintf(stderr, "%llu,%llu,%llu\\n", (unsigned long long)copied, (unsigned long long)moved, (unsigned long long)slides);
    counting = 0;""")
    (root / "driver.c").write_text(driver)
    linker = ["-fuse-ld=lld"] if platform.system() == "Linux" else []
    v2_measure.run("clang", "-O3", "-flto", "-Wall", "-Wextra", "-Werror",
                   "-Wno-override-module", *linker, "module.ll", "driver.c", "-o", "move", cwd=root)
    with (result / "movement.csv").open("w") as out:
        writer = csv.writer(out, lineterminator="\n")
        writer.writerow(["case", "memcpy_bytes", "memmove_bytes", "slide_bytes"])
        for case in CASES:
            p = subprocess.run([root / "move", *arguments(case, 1)],
                               capture_output=True, text=True, check=True)
            check(case, 1, p.stdout.strip().split(",")[-3:])
            copied, moved, slides = map(int, p.stderr.strip().split(","))
            writer.writerow([case, copied, moved, slides])
