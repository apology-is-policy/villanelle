"""Private control for the frozen owning-row comparator and an independent rule."""

import hashlib
from pathlib import Path
import re


COMPARATOR = "fef1b4f52a4cb5b56a4827fd13410b29a6ea4339588bb9921f97edd6b7e974f1"
MERGE = "0c7c9163374db05683b40ba6fcbde726537d662a0cbef44653b2e858b978d88d"


def definition(module, number):
    pattern = rf"^define internal fastcc i32 @vn2_ctrl_{number}\([^\n]*\n[\s\S]*?^}}\n"
    matches = re.findall(pattern, module, re.MULTILINE)
    if len(matches) != 1:
        raise ValueError(f"expected exactly one definition for vn2_ctrl_{number}")
    return matches[0]


def check_body(body, expected, description):
    normalized = body.replace(" nounwind sanitize_address {", " nounwind {")
    if hashlib.sha256(normalized.encode()).hexdigest() != expected:
        raise ValueError(f"{description} differs from the frozen study module")


def split_loop(body, cursor, successor):
    branch = f"  br label %{cursor}.loop\n"
    loop_label = f"{cursor}.loop:\n"
    before, rest = body.split(branch + loop_label, 1)
    loop_body, after = rest.split("\n" + successor + ":\n", 1)
    # The split is after the scratch copy. Both copies retain the same incoming
    # predecessor, data pointers, operand order, status returns and restore path.
    switch = (f"  %{cursor}.descending = load i1, ptr %rule\n"
              f"  br i1 %{cursor}.descending, label %{cursor}.down.loop, label %{cursor}.up.loop\n")
    copies = []
    for tag in ("down", "up"):
        copied = (loop_label + loop_body).replace(cursor + ".", cursor + "." + tag + ".")
        copied = copied.replace(f"%{cursor}.{tag}.start", f"%{cursor}.start")
        dynamic = "@vn2_ctrl_4(ptr %rule,"
        if copied.count(dynamic) != 1:
            raise ValueError(f"expected exactly one comparison in the {cursor} loop")
        copies.append(copied.replace(dynamic, f"@vn2_ctrl_4(ptr @merge.rule.{tag},"))
    return before + switch + "\n".join(copies) + "\n" + successor + ":\n" + after


def transform(module):
    """Split the two merge loops, retaining the actual comparator and its observations."""
    if module.count("%vn2.struct.2 = type { i1 }\n") != 1 or "@merge.rule." in module:
        raise ValueError("unexpected direction type or previously transformed module")
    comparator = definition(module, 4)
    # The timing companion may record the compared row pair at entry. It does
    # not receive the rule and must only observe the rows. Keep this call in the
    # real comparator so every invocation remains visible in a counted run.
    entry_probe = r"(\nentry:\n)  call void @[\w.]+\((?:ptr %p1, ptr %p2)?\)\n"
    check_body(re.sub(entry_probe, r"\1", comparator, count=1), COMPARATOR, "comparator")
    original = definition(module, 12)
    counted = r"^  call void @bench_(?:rows|scratch)\(i64 (?:1|%[\w.]+)\)\n"
    check_body(re.sub(counted, "", original, flags=re.MULTILINE), MERGE, "merge")
    transformed = split_loop(original, "front", "back.start")
    transformed = split_loop(transformed, "back", "merged")
    globals_ = ("\n@merge.rule.up = private constant %vn2.struct.2 { i1 false }\n"
                "@merge.rule.down = private constant %vn2.struct.2 { i1 true }\n")
    return module.replace(original, transformed) + globals_


if __name__ == "__main__":
    for name in ("ordinary", "directed"):
        Path(name + "-rule.ll").write_text(transform(Path(name + ".ll").read_text()))
