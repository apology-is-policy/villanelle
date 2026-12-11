"""Count the closed insertion loop's actual comparisons and shift distances."""
from pathlib import Path
import subprocess
import tempfile

bench = Path(__file__).resolve().parents[1]
source = Path("block.ll").read_text()
compare = "  %relation = call fastcc i32 @vn2_ctrl_4(ptr %p3, ptr %key, ptr %other)"
assert source.count(compare) == source.count("move.block:\n") == 1
source = source.replace(compare, "  call void @observe_comparison()\n" + compare)
source = source.replace("move.block:\n", "move.block:\n  call void @observe_shift(i64 %count)\n")
source += "\ndeclare void @observe_comparison()\ndeclare void @observe_shift(i64)\n"
driver = (bench / "driver.c").read_text().split("int main(int argc, char **argv)", 1)[0] + r'''
static size_t insertion_comparisons, shifted, blocks, longest, singles;
void observe_comparison(void) { ++insertion_comparisons; }
void observe_shift(size_t distance) {
    ++blocks;
    singles += distance == 1;
    shifted += distance;
    if (distance > longest) longest = distance;
}
int main(void) {
    for (int pattern = 3; pattern <= 4; ++pattern) {
        insertion_comparisons = shifted = blocks = longest = singles = 0;
        trial(4096, pattern, pattern == 4, 0, 0);
        printf("phase,%s,%zu,%zu,%zu,%zu,%zu\n", patterns[pattern],
               insertion_comparisons, shifted, blocks, longest, singles);
    }
}
'''
with tempfile.TemporaryDirectory() as tmp:
    folder = Path(tmp)
    (folder / "phase.ll").write_text(source)
    (folder / "phase.c").write_text(driver)
    (folder / "module.h").write_bytes(Path("module.h").read_bytes())
    subprocess.run(["rustc", "--edition", "2024", "-D", "warnings", "-C", "opt-level=3",
                    "-C", "target-cpu=native", "-C", "panic=abort", "--crate-type", "staticlib",
                    bench / "rust.rs", "-o", "rust.a"], cwd=folder, check=True)
    subprocess.run(["clang", "-O3", "-march=native", "-Wno-override-module", "-c", "phase.ll",
                    "-o", "phase.o"], cwd=folder, check=True)
    subprocess.run(["clang", "-O3", "-march=native", "-std=c11", "-Wall", "-Wextra", "-Werror",
                    "-DQUICK", "-I.", "-I"+str(bench), "phase.c", "phase.o", "rust.a", "-lpthread",
                    "-ldl", "-lm", "-o", "phase"], cwd=folder, check=True)
    subprocess.run([folder / "phase"], check=True)
