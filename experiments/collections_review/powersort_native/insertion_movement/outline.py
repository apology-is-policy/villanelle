"""Cross the same rotation inlined normally or kept as one private routine."""
from pathlib import Path
import re

baseline = Path("block.placed.ll").read_text()
ordinary = Path("ordinary.placed.ll").read_text()
outlined, n = re.subn(r'^(define internal fastcc i32 @vn2_ctrl_11\([^\n]*?\)) nounwind \{$',
                      r'\1 noinline nounwind {', baseline, flags=re.M)
assert n == 1
# build.sh hashes the original sources before choosing these placement copies.
# Its first two object slots exchange positions and its third stays fixed.
Path("ordinary.placed.ll").write_text(baseline)
Path("block.placed.ll").write_text(outlined)
Path("early.placed.ll").write_text(ordinary)
for path in map(Path, ("prepare.py", "check.py")):
    text = path.read_text()
    for old, new in (('"ordinary"', '"inlined"'), ('"block"', '"outlined"'),
                     ('"early_copy"', '"ordinary_source"')):
        assert old in text
        text = text.replace(old, new)
    path.write_text(text)
