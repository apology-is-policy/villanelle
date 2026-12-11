"""Count dynamic entries into the insertion control on the eight timing misses."""
from pathlib import Path
import re
import subprocess as sp
import sys
bench = Path(sys.argv[1]).resolve()
driver = (bench / "driver.c").read_text().replace("int main(int argc, char **argv)", "int original_main(int argc, char **argv)")
assert driver.endswith("}\n")
driver = driver[:-2] + "    return 0;\n}\n"
driver += r"""
static unsigned long insertions;
void counted_insert(void) { ++insertions; }
int main(void) {
    const size_t cases[][3] = {{31, 1, 0}, {32, 1, 1}, {33, 1, 1}, {64, 1, 0},
        {4096, 1, 1}, {4096, 4, 1}, {4096, 3, 0}};
    for (size_t i = 0; i < sizeof(cases) / sizeof(*cases); ++i) {
        insertions = 0;
        trial(cases[i][0], (int)cases[i][1], (int)cases[i][2], 0, 0);
        printf("entries,%zu,%s,%zu,%lu\n", cases[i][0], patterns[cases[i][1]], cases[i][2], insertions);
    }
    return 0;
}
"""
Path("entries.c").write_text(driver)
sp.run(["rustc", "--edition", "2024", "-D", "warnings", "-C", "opt-level=3", "-C", "target-cpu=native", "-C", "panic=abort", "--crate-type", "staticlib", str(bench/"rust.rs"), "-o", "rust.a"], check=True)
observations = None
for name, path in [("ordinary", "ordinary.ll"), ("block", "original/module.ll"), ("directed", "candidate/module.ll")]:
    module = Path(path).read_text()
    pattern = r"(^define internal fastcc i32 @vn2_ctrl_11\([^\n]*?\) nounwind \{\n[^\n]*?:\n)"
    module, changes = re.subn(pattern, r"\g<1>  call void @counted_insert()\n", module, flags=re.M)
    assert changes == 1
    Path("entries.ll").write_text(module+"\ndeclare void @counted_insert()\n")
    sp.run(["clang", "-O3", "-march=native", "-Wno-override-module", "-c", "entries.ll", "-o", "entries.o"], check=True)
    sp.run(["clang", "-O3", "-march=native", "-std=c11", "-DQUICK", "-Wall", "-Wextra", "-Werror", "-I.", "entries.c", "entries.o", "rust.a", "-lpthread", "-ldl", "-lm", "-o", "entries"], check=True)
    result = sp.check_output(["./entries"], text=True)
    Path(name+"-entries.txt").write_text(result)
    rows = [r for r in result.splitlines() if r.startswith("entries,")]
    assert len(rows)==7 and any(int(r.rsplit(",",1)[1])>0 for r in rows)
    if observations is not None: assert rows == observations
    observations = rows
    print(name, *rows, sep="\n")
