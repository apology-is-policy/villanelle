"""Cross-check the product delta and create separate off-timer coverage modules."""
import hashlib
from pathlib import Path
import sys

out = Path(sys.argv[1])
before = (out / "before.ll").read_text()
after = (out / "after.ll").read_text()
assert hashlib.sha256(before.encode()).hexdigest() == "23b4618526cf59ccd524cd3dcb8de6d63fd21c2e0b3ff4dda7f15fd8d43b8b39"
first = before.index("  %text_step_0.long.width = ")
past = before.index("text_step_0.second:\n", first)
assert before[first:past].count("\n") == 5
assert before[:first] + "  br label %text_step_0.second\n" + before[past:] == after

for variant, raw in (("before", before), ("after", after)):
    entry = "@vn2_call_digest"
    assert raw.count(entry) == 1
    (out / f"{variant}-linked.ll").write_text(raw.replace(entry, f"@walk_{variant}"))
    counted = raw.replace(entry, f"@counted_{variant}")
    labels = ["read", "second", "third", "fourth", "found", "finished"]
    for index, suffix in enumerate(labels):
        label = f"text_step_0.{suffix}:"
        lines = counted.splitlines(keepends=True)
        insertion = lines.index(label+"\n")+1
        while " = phi " in lines[insertion]:
            insertion += 1
        counter = f"@counters_{variant}"
        lines[insertion:insertion] = [
            f"  %cp_{suffix} = getelementptr [6 x i64], ptr {counter}, i32 0, i32 {index}\n",
            f"  %co_{suffix} = load i64, ptr %cp_{suffix}\n",
            f"  %cn_{suffix} = add i64 %co_{suffix}, 1\n",
            f"  store i64 %cn_{suffix}, ptr %cp_{suffix}\n",
        ]
        counted = "".join(lines)
    counted += f"\n@counters_{variant} = global [6 x i64] zeroinitializer\n"
    (out / f"{variant}-counted.ll").write_text(counted)
