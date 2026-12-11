"""Cross-check the product delta and create separate off-timer coverage modules."""
import hashlib
from pathlib import Path
import sys

out = Path(sys.argv[1])
before = (out / "before.ll").read_text()
after = (out / "after.ll").read_text()
assert hashlib.sha256(before.encode()).hexdigest() == "8106f93571dbc1b3ceabc8189d6ea9861b41865730c26ce07d0bad089e3fe18b"
start = "text_step_0.second:\n"
past = "  %text_step_0.next = add"
assert before.split(start)[0] == after.split(start)[0]
assert before.split(past)[1] == after.split(past)[1]
for raw in [before, after]:
    for level in ["first", "second.byte", "third.byte", "fourth.byte"]:
        assert raw.count(f"%text_step_0.{level} = load i8") == 1
    assert raw.count("br i1 %text_step_0.three, label %text_step_0.third,") == 1
    assert raw.count("br i1 %text_step_0.four, label %text_step_0.fourth,") == 1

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
