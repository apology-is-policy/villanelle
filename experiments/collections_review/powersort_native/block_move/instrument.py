"""Add untimed observations to a copy of an emitted sort module.

Usage: instrument.py MODULE.ll COUNTS.ll [ASAN.ll]
A comparison, the depth of the pending stack, the rows written by an
exchange, by a block move and by the guarded merge, and the rows of the
workspace are reported to the C driver.
"""
import re
import sys
from pathlib import Path

source = Path(sys.argv[1]).read_text()
assert source.count("merge.reserve:") == 1, "the native standard merge was not selected"
instrumented = source


def ctrl_of(suffix):
    wrappers = re.findall(r"^define i32 @(vn2_call_[^ (]+)\([^\n]*\n([\s\S]*?)^}", source, re.M)
    found = [body for name, body in wrappers if name.endswith(suffix)]
    assert len(found) == 1, (suffix, [name for name, _ in wrappers])
    return re.search(r"call fastcc i32 @(vn2_ctrl_\d+)\(", found[0]).group(1)


def at_entry(name, code):
    global instrumented
    pattern = rf"(^define internal fastcc i32 @{name}\([^\n]*\nentry:\n)"
    instrumented, n = re.subn(pattern, lambda m: m[1] + code, instrumented, flags=re.M)
    assert n == 1, name


def once(original, replacement):
    global instrumented
    assert instrumented.count(original) == 1, original
    instrumented = instrumented.replace(original, replacement)


at_entry(ctrl_of("compare"), "  call void @bench_compared()\n")
at_entry(ctrl_of("schedule_step"),
         "  %bench.stack.ptr = getelementptr %vn2.vec, ptr %p0, i32 0, i32 1\n"
         "  %bench.depth = load i64, ptr %bench.stack.ptr\n"
         "  call void @bench_stack(i64 %bench.depth)\n")
instrumented, swaps = re.subn(r"^(swap_items_\d+:)$", r"\1\n  call void @bench_rows(i64 2)",
                              instrumented, flags=re.M)
assert swaps >= 2, swaps
# A block move writes the rows between its two indices and the row moved.
moves = 0


def count_block(match):
    global moves
    moves += 1
    return (f"{match[1]}  %bench.block.{moves} = add i64 {match[2]}, 1\n"
            f"  call void @bench_rows(i64 %bench.block.{moves})\n")


instrumented = re.sub(
    r"^(slide_(?:down|up)_\d+:\n  %r\d+ = getelementptr [^\n]+\n  (%r\d+) = sub i64 [^\n]+\n)",
    count_block, instrumented, flags=re.M)
assert moves == 2 * len(re.findall(r"^slide_items_\d+:$", source, re.M)), moves
for direction, side in (("front", "left"), ("back", "right")):
    for label, amount in (("start", "%" + side), ("move", "1")):
        old = f"{direction}.{label}:\n"
        once(old, old + f"  call void @bench_rows(i64 {amount})\n")
    old = f"  %{direction}.restore.bytes ="
    once(old, f"  call void @bench_rows(i64 %{direction}.held)\n" + old)
for path in ("scratch.new", "scratch.grow"):
    old = f"{path}:\n"
    once(old, old + "  call void @bench_scratch(i64 %half)\n")
Path(sys.argv[2]).write_text(
    instrumented + "\ndeclare void @bench_rows(i64)\n"
    "declare void @bench_compared()\ndeclare void @bench_stack(i64)\n"
    "declare void @bench_scratch(i64)\n")
print(sys.argv[1], "exchanges", swaps, "block moves", moves // 2)
if len(sys.argv) > 3:
    asan, n = re.subn(r"^(define [^\n]+) \{$", r"\1 sanitize_address {", source, flags=re.M)
    assert n > 10, n
    Path(sys.argv[3]).write_text(asan)
