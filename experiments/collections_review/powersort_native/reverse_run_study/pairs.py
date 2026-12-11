"""Measure the two independent full-sort changes on the exact frozen row."""
from pathlib import Path
import re

base = Path("ordinary.ll").read_text()
early = Path("initial.ll").read_text()
pattern = r"^define internal fastcc i32 @vn2_ctrl_10\([^\n]*\) nounwind \{\n[\s\S]*?^\}\n"
original = re.search(pattern, base, re.M)[0]
assert original.count("swap_items_2:") == 1
assert re.search(pattern, early, re.M)[0] == original
# Keep the C wrapper's old control for calls outside the declared range.
# Under the Rails contract, each pair is distinct and the 32-byte rows
# contain all their ownership fields. memcpy through stack storage also
# carries any inter-field padding. The loop never observes that padding.
loop = """
entry:
  %len.ptr = getelementptr %vn2.vec, ptr %p0, i32 0, i32 1
  %len = load i64, ptr %len.ptr
  %ordered = icmp ule i64 %p1, %p2
  %within = icmp ule i64 %p2, %len
  %bounded = and i1 %ordered, %within
  br i1 %bounded, label %begin, label %fallback
fallback:
  %old = call fastcc i32 @previous_reverse(ptr %p0, i64 %p1, i64 %p2)
  ret i32 %old
begin:
  %size = sub i64 %p2, %p1
  %pairs = lshr i64 %size, 1
  %none = icmp eq i64 %pairs, 0
  br i1 %none, label %done, label %setup
setup:
  %save = alloca %vn2.struct.1, align 8
  %data = load ptr, ptr %p0
  %last = sub i64 %p2, 1
  %stride = getelementptr %vn2.struct.1, ptr null, i64 1
  %bytes = ptrtoint ptr %stride to i64
  br label %reverse
reverse:
  %offset = phi i64 [0, %setup], [%next, %reverse]
  %low = add i64 %p1, %offset
  %high = sub i64 %last, %offset
  %left = getelementptr %vn2.struct.1, ptr %data, i64 %low
  %right = getelementptr %vn2.struct.1, ptr %data, i64 %high
  call void @llvm.memcpy.p0.p0.i64(ptr %save, ptr %left, i64 %bytes, i1 false)
  call void @llvm.memcpy.p0.p0.i64(ptr %left, ptr %right, i64 %bytes, i1 false)
  call void @llvm.memcpy.p0.p0.i64(ptr %right, ptr %save, i64 %bytes, i1 false)
  %next = add nuw i64 %offset, 1
  %more = icmp ult i64 %next, %pairs
  br i1 %more, label %reverse, label %done
done:
  ret i32 0
}
"""
fallback = original.replace("@vn2_ctrl_10(", "@previous_reverse(", 1)
replacement = original.partition("\n")[0] + loop + fallback
for name, source in [("pairs", base), ("both", early)]:
    Path(name + ".ll").write_text(source.replace(original, replacement))
driver = Path("driver.c").read_text()
start = driver.index("#ifdef LAYOUT")
end = driver.index("#elif defined(SWAP_CONTROLS)", start)
driver = driver[:start] + """#if defined(PAIR_PROFILE)
extern int32_t initial_vn2_call_arrange(const vn2_vec *, const Direction *, vn2_vec *);
extern int32_t pairs_vn2_call_arrange(const vn2_vec *, const Direction *, vn2_vec *);
extern int32_t both_vn2_call_arrange(const vn2_vec *, const Direction *, vn2_vec *);
extern int32_t scan_powersort(const vn2_vec *, const Direction *, vn2_vec *);
static Sort const sorts[] = {vn2_call_arrange, initial_vn2_call_arrange, pairs_vn2_call_arrange,
                             both_vn2_call_arrange, rust_powersort, scan_powersort};
static const char *names[] = {"normal", "initial_exit", "pairs", "both", "rust_original", "rust_matched"};
""" + driver[end:]
harness = Path(__file__).with_name("run_cases.c").read_text()
a = harness.index("        expected_down")
b = harness.index("\n    }\n    return", a)
harness = harness[:a] + """        for (int m = 0; m < 6; ++m)
            trial(n, pattern, down, 0, m);
        for (int round = 0; round < 36; ++round) {
            for (int slot = 0; slot < 6; ++slot) {
                int m = (sequence[slot] + round) % 6;
                trial(n, pattern, down, round+1, m);
            }
        }""" + harness[b:]
Path("pairs_driver.c").write_text(driver[:driver.index("    const size_t ns[]", driver.index("int main("))] + harness)
