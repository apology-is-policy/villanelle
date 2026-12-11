"""Compare the actual compiled source change with both frozen insertion paths."""
from pathlib import Path
import re

here = Path(__file__).resolve().parent
ordinary = Path("ordinary.ll").read_text()
compiled = Path("source.ll").read_text()
directed = Path("candidate/module.ll").read_text()
# Only the insertion definition and its private helpers change in directed.
# Carry over the complete sealed source sort control to that same module.
def body(text):
    return re.search(r"^define internal fastcc i32 @vn2_ctrl_5\([^\n]*\) nounwind \{\n[\s\S]*?^\}\n", text, re.M)[0]
assert body(ordinary) == body(directed)
assert body(ordinary) != body(compiled)
assert ordinary.replace(body(ordinary), body(compiled)) == compiled
Path("source_directed.ll").write_text(directed.replace(body(directed), body(compiled)))
Path("directed.ll").write_text(directed)

driver = Path("driver.c").read_text()
start = driver.index("#ifdef LAYOUT")
end = driver.index("#elif defined(SWAP_CONTROLS)", start)
driver = driver[:start] + """#if defined(SOURCE_PROFILE)
extern int32_t source_vn2_call_arrange(const vn2_vec *, const Direction *, vn2_vec *);
extern int32_t directed_vn2_call_arrange(const vn2_vec *, const Direction *, vn2_vec *);
extern int32_t source_directed_vn2_call_arrange(const vn2_vec *, const Direction *, vn2_vec *);
extern int32_t scan_powersort(const vn2_vec *, const Direction *, vn2_vec *);
static Sort const sorts[] = {vn2_call_arrange, source_vn2_call_arrange, directed_vn2_call_arrange,
                             source_directed_vn2_call_arrange, rust_powersort, scan_powersort};
static const char *names[] = {"normal", "source", "directed", "source_directed", "rust_original", "rust_matched"};
""" + driver[end:]
cases = (here / "run_cases.c").read_text()
a = cases.index("        expected_down")
b = cases.index("\n    }\n    return", a)
cases = cases[:a] + """        for (int m = 0; m < 6; ++m)
            trial(n, pattern, down, 0, m);
        for (int round = 0; round < 36; ++round) {
            for (int slot = 0; slot < 6; ++slot) {
                int m = (sequence[slot] + round) % 6;
                trial(n, pattern, down, round+1, m);
            }
        }""" + cases[b:]
Path("source_driver.c").write_text(driver[:driver.index("    const size_t ns[]", driver.index("int main("))] + cases)
