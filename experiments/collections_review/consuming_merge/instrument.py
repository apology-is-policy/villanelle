"""Count writes at the guarded merge and the ordinary vector append in a separate build."""
from pathlib import Path
import re

source = Path("module.ll").read_text()
assert "define i32 @vn2_call_combine(" in source
assert source.count("merge.reserve:") == 1
text = source

def once(marker, replacement):
    global text
    assert text.count(marker) == 1, marker
    text = text.replace(marker, replacement)

for direction, side in (("front", "left"), ("back", "right")):
    for label, amount in (("start", "%" + side), ("move", "1")):
        marker = f"{direction}.{label}:\n"
        once(marker, marker + f"  call void @rows_moved(i64 {amount})\n")
    marker = f"{direction}.compare:\n"
    once(marker, marker + "  call void @compared()\n")
    marker = f"  %{direction}.restore.bytes ="
    once(marker, f"  call void @rows_moved(i64 %{direction}.held)\n" + marker)

# Each append's put block copies its source into the joined buffer. The
# empty-left transfer and empty-right paths skip this block entirely.
def count_copy(match):
    block = match[0]
    copy = re.search(r"^  call ptr @memcpy\(ptr [^,]+, ptr [^,]+, i64 ([^\)]+)\)$", block, re.M)
    assert copy, block
    return block[:copy.start()] + f"  call void @joined_bytes(i64 {copy[1]})\n" + block[copy.start():]

text, count = re.subn(r"^append_put_\d+:\n(?:  [^\n]*\n)+", count_copy, text, flags=re.M)
assert count == 2, count
Path("counts.ll").write_text(text + "\ndeclare void @joined_bytes(i64)\ndeclare void @rows_moved(i64)\ndeclare void @compared()\n")

asan, changed = re.subn(r"^(define [^\n]+) \{$", r"\1 sanitize_address {", source, flags=re.M)
assert changed > 0
Path("asan.ll").write_text(asan)
