"""Split only the stable insertion scan after its first move demands the rule."""
from pathlib import Path
import re

start = "  br label %scan\nscan:\n"
end = "selected:\n  %count = sub i64 %p2, %position"
loops = []
for name in ("descending", "ascending"):
    loops.append(f"""
{name}.loop:
  %{name}.position = phi i64 [ %previous, %direction ], [ %{name}.prior, %{name}.compare ]
  %{name}.first = icmp eq i64 %{name}.position, %p1
  br i1 %{name}.first, label %selected, label %{name}.compare
{name}.compare:
  %{name}.prior = sub i64 %{name}.position, 1
  %{name}.other = getelementptr %vn2.struct.1, ptr %data, i64 %{name}.prior
  %{name}.relation = call fastcc i32 @vn2_ctrl_4(ptr @insertion.{name}, ptr %key, ptr %{name}.other)
  %{name}.less = icmp eq i32 %{name}.relation, 0
  br i1 %{name}.less, label %{name}.loop, label %selected""")
replacement = """  %at.first = icmp eq i64 %p2, %p1
  br i1 %at.first, label %done, label %first.pair
first.pair:
  %previous = sub i64 %p2, 1
  %other = getelementptr %vn2.struct.1, ptr %data, i64 %previous
  %first.relation = call fastcc i32 @vn2_ctrl_4(ptr %p3, ptr %key, ptr %other)
  %moves = icmp eq i32 %first.relation, 0
  br i1 %moves, label %direction, label %done
direction:
  %down = load i1, ptr %p3
  br i1 %down, label %descending.loop, label %ascending.loop
""" + "\n".join(loops) + """
selected:
  %position = phi i64 [ %ascending.position, %ascending.loop ], [ %ascending.position, %ascending.compare ],
                      [ %descending.position, %descending.loop ], [ %descending.position, %descending.compare ]
  %count = sub i64 %p2, %position"""


def directed(source):
    assert source.count(start) == source.count(end) == 1
    before, rest = source.split(start)
    _, after = rest.split(end)
    return before + replacement + after + """
@insertion.ascending = private constant %vn2.struct.2 { i1 false }
@insertion.descending = private constant %vn2.struct.2 { i1 true }
"""


old = Path("block.placed.ll").read_text()
ordinary = Path("ordinary.placed.ll").read_text()
Path("ordinary.placed.ll").write_text(old)
Path("block.placed.ll").write_text(directed(old))
Path("early.placed.ll").write_text(ordinary)
# Keep the already instrumented actual comparator, not a counted approximation.
for name in ("module.ll", "counts.ll", "asan.ll", "counts.rs"):
    candidate = Path("candidate") / name
    plain = candidate.read_text()
    (Path("original") / name).write_text(plain)
    if name.endswith(".ll"):
        candidate.write_text(directed(plain))
roles = {'"ordinary"': '"block"', '"block"': '"directed"', '"early_copy"': '"ordinary_source"'}
for name in ("prepare.py", "check.py"):
    p = Path(name)
    p.write_text(re.sub('|'.join(map(re.escape, roles)), lambda m: roles[m[0]], p.read_text()))
