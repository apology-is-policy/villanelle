set -eu -o pipefail
compiler=$1
{ rustc -Vv;clang --version;lscpu | head -n 25; } > environment.txt
"$compiler" check consumer.rails --certificates > certificates.txt
"$compiler" validate certificates.txt
"$compiler" emit-llvm consumer.rails > module.ll
"$compiler" emit-c consumer.rails > module.h
python3 - <<'PY'
from pathlib import Path
import re
s=Path("module.ll").read_text()
m=re.search(r"define i32 @(vn2_call_\w*merge_adjacent\w*)\([^\n]+",s)
assert m and "merge.reserve:" in s
Path("selected.h").write_text("#define RAILS_MERGE "+m[1]+"\n")
for d in ["front","back"]:
 s=s.replace(d+".start:\n",d+".start:\n  call void @rows_moved(i64 %"+("left" if d=="front" else "right")+")\n",1)
 s=s.replace(d+".compare:\n",d+".compare:\n  call void @compared()\n",1)
 s=s.replace(d+".move:\n",d+".move:\n  call void @rows_moved(i64 1)\n",1)
 s=s.replace("%"+d+".restore.bytes =", "call void @rows_moved(i64 %"+d+".held)\n  %"+d+".restore.bytes =",1)
Path("counts.ll").write_text(s+"\ndeclare void @rows_moved(i64)\ndeclare void @compared()\n")
PY
cpu=$(python3 -c 'import os;print(min(os.sched_getaffinity(0)))')
for mode in time counts; do
  ir=module.ll;extra=(); flags=()
  if test "$mode" = counts; then ir=counts.ll;extra=(--cfg measure_counts);flags=(-DCOUNT_TRAFFIC);fi
  rustc --edition 2024 -D warnings -C opt-level=3 -C target-cpu=native --crate-type staticlib "${extra[@]}" model.rs -o model.a
  clang -march=native -O3 -Wno-override-module -c "$ir" -o rails.o
  clang -std=c11 -O3 -march=native -Wall -Wextra -Werror "${flags[@]}" driver.c rails.o model.a -Wl,--wrap=malloc,--wrap=realloc,--wrap=free -ldl -lpthread -lm -o measure
  taskset -c "$cpu" ./measure > "$mode.csv"
  if test "$mode" = time;then objdump -dr rails.o > rails.asm;rustc --edition 2024 -C opt-level=3 -C target-cpu=native --crate-type staticlib --emit=obj model.rs -o model.o;objdump -dr model.o > rust.asm;fi
done
python3 - <<'PY'
import csv,statistics,collections
from pathlib import Path
w=collections.defaultdict(dict)
for line in csv.DictReader(open("counts.csv")):
 key=tuple(line[k] for k in ("n","left","pattern","descending","reused"));w[key][line["implementation"]]=tuple(line[k] for k in ("comparisons","rows_written","allocations","requested_bytes","frees"))
assert len(w)==128, len(w)
assert all(pair["rust"]==pair["rails"] for pair in w.values())
t=collections.defaultdict(lambda: collections.defaultdict(lambda: [[],[]]))
for line in csv.DictReader(open("time.csv")):
 if int(line["round"])<2:continue
 key=tuple(line[k] for k in ("n","left","pattern","descending","reused"));t[key][line["implementation"]][int(line["round"])%2].append(int(line["ns"])/int(line["batch"]))
with open("medians.csv","w") as out:
 writer=csv.writer(out);writer.writerow(("n","left","pattern","descending","reused","rails_ns","rust_ns","ratio"))
 for key,pair in t.items():
  a,b=(statistics.mean(statistics.median(group) for group in pair[k]) for k in ("rails","rust"));writer.writerow((*key,a,b,a/b))
PY
