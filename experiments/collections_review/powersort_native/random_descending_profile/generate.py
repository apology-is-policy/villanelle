"""Generate private stage controls from the frozen Rails and Rust implementations."""
import re
import subprocess
import sys
from pathlib import Path

here = Path(__file__).resolve().parent
bench = here.parent
movement = bench / "insertion_movement"
subprocess.run([sys.executable, movement / "generate.py"], check=True)
ordinary = Path("ordinary.ll").read_text()
# Reuse the published, tested movement and direction changes exactly.
context = {}
exec((movement / "direction.py").read_text().split('old = Path("block.placed.ll")')[0], context)
Path("directed.ll").write_text(context["directed"](Path("block.ll").read_text()))


def once(source, old, new):
    assert source.count(old) == 1, old
    return source.replace(old, new)


trace = ordinary
scheduling = ordinary
for result, first, out, rule in [
    ("%r11", "0", "%tmp9", "%r10"),
    ("%r137", "%r135", "%tmp134", "%r136"),
]:
    call = f"  {result} = call fastcc i32 @vn2_ctrl_6(ptr %slot_2, i64 {first}, ptr {rule}, ptr {out})"
    trace = once(trace, call, call + f"\n  call void @record_prepare(ptr %slot_2, i64 {first}, ptr {out}, i32 {result})")
    scheduling = once(scheduling, call, f"  {result}.end = call i64 @schedule_next(i64 {first})\n  store i64 {result}.end, ptr {out}\n  {result} = add i32 0, 0")

merge_call = "  %r21 = call fastcc i32 @vn2_ctrl_12(ptr %r18, ptr %r19, i64 %r15, i64 %r16, i64 %r17, ptr %r20)"
trace = once(trace, merge_call, "  call void @record_merge(ptr %r18, i64 %r15, i64 %r16, i64 %r17)\n" + merge_call)
scheduling = once(scheduling, merge_call, "  call void @schedule_merge(i64 %r15, i64 %r16, i64 %r17)\n  %r21 = add i32 0, 0")
Path("trace.ll").write_text(trace + "\ndeclare void @record_prepare(ptr, i64, ptr, i32)\ndeclare void @record_merge(ptr, i64, i64, i64)\n")
Path("scheduler.ll").write_text(scheduling + "\ndeclare i64 @schedule_next(i64)\ndeclare void @schedule_merge(i64, i64, i64)\n")

Path("frozen-block.rs").write_text(Path("block.rs").read_text())
for filename, prefix, source in [
    ("original.rs", "rust", (bench / "rust.rs").read_text()),
    ("block.rs", "block", Path("block.rs").read_text()),
]:
    source = source.replace("rust_powersort(", prefix + "_stages_full(").replace("rust_standard(", prefix + "_stages_std(")
    powersort = source[source.index("fn powersort("):source.index("unsafe fn run(")]
    powersort = powersort.replace("fn powersort(", "fn schedule_only(")
    powersort = once(powersort, "    let mut scratch = Vec::new();\n", "")
    powersort = re.sub(r"prepare\(rows, (first|end), down\)", r"unsafe { schedule_next(\1) }", powersort)
    powersort = once(powersort, "merge(rows, &mut scratch, left, first, end, down);", "unsafe { schedule_merge(left, first, end) };")
    powersort = once(powersort, "rows: &mut [Row], down: bool", "rows: &mut [Row]")
    adapters = (here / "stages.rs").read_text().replace("study_", prefix + "_")
    Path(filename).write_text(source + powersort + adapters)

driver = (bench / "driver.c").read_text()
driver = once(driver, "#ifdef LAYOUT", "#ifdef RANDOM_PROFILE\n" + (here / "stages.c").read_text() + "\n#elif defined(LAYOUT)")
driver = once(driver, "    uint32_t *keys = calloc", "    if (method == 16 || check_schedule) batch = 1;\n    uint32_t *keys = calloc")
driver = once(driver, "    uint64_t start = now();", """    for (size_t k = 0; k < batch; ++k)
        setup(method, &samples[k].input, &rule);
    uint64_t start = now();""")
driver = once(driver, "    uint64_t elapsed = now() - start;", """    uint64_t elapsed = now() - start;
    for (size_t k = 0; k < batch; ++k)
        finish(method, &samples[k].result, &rule);""")
main = driver.index("    const size_t ns[]", driver.index("int main("))
Path("driver.c").write_text("#define RANDOM_PROFILE 1\n" + driver[:main] + (here / "run_cases.c").read_text())
