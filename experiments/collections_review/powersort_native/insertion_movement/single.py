"""Bypass the variable-size library move for exactly one preceding row."""
from pathlib import Path
import re


def single(source):
    start = "  %extent = getelementptr %vn2.struct.1, ptr null, i64 %count"
    restore = "  store %vn2.struct.1 %owner, ptr %first"
    assert source.count(start) == source.count(restore) == 1
    source = source.replace(start, """  %adjacent = icmp eq i64 %count, 1
  br i1 %adjacent, label %one.step, label %many.steps
one.step:
  %predecessor = load %vn2.struct.1, ptr %first
  store %vn2.struct.1 %predecessor, ptr %next
  br label %restore
many.steps:
""" + start)
    return source.replace(restore, "  br label %restore\nrestore:\n" + restore)


directional = Path("block.placed.ll").read_text()
Path("ordinary.placed.ll").write_text(directional)
Path("block.placed.ll").write_text(single(directional))
for name in ("module.ll", "counts.ll", "asan.ll", "counts.rs"):
    candidate = Path("candidate") / name
    data = candidate.read_text()
    (Path("original") / name).write_text(data)
    if name.endswith(".ll"):
        candidate.write_text(single(data))
for filename in ("prepare.py", "check.py"):
    p = Path(filename)
    names = {'"block"': '"directed"', '"directed"': '"single"'}
    p.write_text(re.sub('|'.join(map(re.escape,names)),lambda m:names[m[0]],p.read_text()))
