"""Generate movement diagnostics from an exact, public complete-sort module."""
import hashlib
from pathlib import Path
import re
import sys

REFERENCE = "202ac422d4eea42b1015b057a6832645fa3b68e9660ca973cb49c340e2aa712d"
ROW = "%vn2.struct.1"

def distance_test(module):
    start = module.index("define internal fastcc i32 @vn2_ctrl_10(")
    end = module.index("\n}\n", start)
    body = module[start:end]
    assert body.count("  %r9 = sub i64 %r7, %r8\n  %r10 = icmp ult i64 %r9, 2") == 1
    assert "  %r7 = load i64, ptr %slot_5\n  %r8 = load i64, ptr %slot_4" in body
    assert "  %r13 = sub i64 %r12, 1\n  store i64 %r13, ptr %slot_6" in body
    # In this dominator region, %r14 is lo and %r15 is hi-1. Modular
    # subtraction makes the following predicates identical at every width.
    old = "  %r23 = icmp ne i64 %r14, %r15"
    assert body.count(old) == 1
    new = body.replace(old, "  %r23 = icmp ne i64 %r9, 1")
    return module[:start] + new + module[end:]

def swap_body(module, kind, record=ROW, occurrences=4):
    ty = re.escape(record)
    # This block follows the checks that both indices are valid and distinct.
    pat = re.compile(rf"  (%r\d+) = load {ty}, ptr (%r\d+)\n"
                     rf"  (%r\d+) = load {ty}, ptr (%r\d+)\n"
                     rf"  store {ty} \3, ptr \2\n"
                     rf"  store {ty} \1, ptr \4\n"
                     r"(?=  br label %swap_done_)")
    module, changes = pat.subn(lambda m: f"  call fastcc void @study_move(ptr {m[2]}, ptr {m[4]})\n",module)
    assert changes == occurrences
    prefix = "\ndefine internal fastcc void @study_move(ptr noalias %a, ptr noalias %b) alwaysinline nounwind {\nentry:\n"
    if kind == "typed":
        moves = f"  %x = load {record}, ptr %a\n  %y = load {record}, ptr %b\n  store {record} %y, ptr %a\n  store {record} %x, ptr %b\n"
    else:
        stride = f"i64 ptrtoint (ptr getelementptr ({record}, ptr null, i32 1) to i64)"
        def copy(dst, src):
            return f"  call void @llvm.memcpy.p0.p0.i64(ptr {dst}, ptr {src}, {stride}, i1 false)\n"
        moves = f"  %tmp = alloca {record}\n" + copy("%tmp", "%a") + copy("%a", "%b") + copy("%b", "%tmp")
    return module + prefix + moves + "  ret void\n}\n"

def main(directory):
    base = (directory/"original-profile-64.ll").read_bytes()
    assert hashlib.sha256(base).hexdigest() == REFERENCE
    base = base.decode()
    distance = distance_test(base)
    variants = {"ordinary": base, "distance": distance, "scoped": swap_body(base, "typed"),
                "copied": swap_body(base, "copied"), "both": swap_body(distance, "copied")}
    for name, program in variants.items():
        Path(name + ".ll").write_text(program)
    count = 0
    for width in [4, 8, 10]:
        limit = (1 << width) - 1
        for lo in range(limit + 1):
            for hi in range(limit + 1):
                assert (lo != ((hi - 1) & limit)) == (((hi - lo) & limit) != 1)
                count += 1
    print(f"qualified five modules and {count} arithmetic pairs")

if __name__ == "__main__":
    main(Path(sys.argv[1]))
