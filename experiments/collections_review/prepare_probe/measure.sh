set -eu -o pipefail
compiler=$1
ordering=$2
{ rustc -Vv;clang --version;lscpu | head -n 25; } > environment.txt
cat "$ordering" consumer.rails > measured.rails
"$compiler" check measured.rails --certificates > certificates.txt
"$compiler" validate certificates.txt
"$compiler" emit-llvm measured.rails > module.ll
"$compiler" emit-c measured.rails > module.h
python3 - <<'PY'
from pathlib import Path
src=Path('module.ll').read_text()
for key in ['malloc','realloc','free']:
 src=src.replace('@'+key+'(', '@unexpected_'+key+'(')
Path('counted.ll').write_text(src)
PY
rustc --edition 2021 -D warnings -C opt-level=3 -C target-cpu=native --crate-type staticlib model.rs -o model.a
clang -march=native -O3 -Wno-override-module -c counted.ll -o counted.o
clang -std=c11 -O3 -march=native -Wall -Wextra -Werror driver.c counted.o model.a -ldl -lpthread -lm -o measure
cpu=$(python3 -c 'import os;print(min(os.sched_getaffinity(0)))')
taskset -c "$cpu" ./measure > trials.csv
objdump -dr counted.o > rails.asm
rustc --edition 2021 -D warnings -C opt-level=3 -C target-cpu=native --crate-type staticlib --emit=obj model.rs -o model.o
objdump -dr model.o > rust.asm
python3 - <<'PYCODE'
from pathlib import Path
import re
s=Path('counted.ll').read_text()
compare=re.search(r'define i32 @vn2_call_comparator_[^\n]+_compare\([^}]+?call fastcc i32 (@vn2_ctrl_\d+)',s).group(1)
s,count=re.subn(r'(define internal fastcc i32 '+compare+r'[^\n]+\nentry:\n)',r'\1  call void @record_compare()\n',s)
assert count == 1
s,count=re.subn(r'^(swap_items_\d+:)$',r'\1\n  call void @record_exchange()',s,flags=re.M)
assert count == 2
Path('traffic.ll').write_text(s+'\ndeclare void @record_compare()\ndeclare void @record_exchange()\n')
PYCODE
rustc --edition 2021 -D warnings -C opt-level=3 -C target-cpu=native --cfg count_moves --crate-type staticlib model.rs -o count-model.a
clang -march=native -O3 -Wno-override-module -c traffic.ll -o traffic.o
clang -std=c11 -O3 -march=native -Wall -Wextra -Werror -DCOUNT_TRAFFIC driver.c traffic.o count-model.a -Wl,--wrap=malloc,--wrap=realloc,--wrap=free -ldl -lpthread -lm -o trace
./trace > traffic.csv
python3 - <<'PYCODE'
import csv
rows=list(csv.DictReader(open('traffic.csv')))
assert len(rows)==72
for a,b in zip(rows[::2],rows[1::2]):
    assert all(a[k]==b[k] for k in a if k!='implementation'),(a,b)
PYCODE
