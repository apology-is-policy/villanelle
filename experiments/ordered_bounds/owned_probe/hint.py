# Mark just the three exported hot-loop base selects, after Clang optimization.
# The same IR passes through the same compiler again unmodified as a control.
import re
from pathlib import Path
src=Path("exit_first.opt.ll").read_text()
hot=False
locations=0
lines=[]
for line in src.splitlines():
    if line.startswith("define "):
        hot=bool(re.search(r'@vn2_call_(?:first|lower|upper)\(', line))
    if hot and re.search(r' = select i1 .*?, i64 %.*?, i64 %', line):
        line += ", !unpredictable !9000"
        locations+=1
    lines.append(line)
assert locations == 3, locations
assert "!9000 =" not in src
Path("hint.ll").write_text("\n".join(lines)+"\n!9000 = !{}\n")
