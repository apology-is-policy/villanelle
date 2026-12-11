#!/usr/bin/env bash
# The working directory holds ordinary.ll and module.h from loop-emitted.
set -euo pipefail
study=$(cd "$(dirname "$0")" && pwd)
bench=$(dirname "$study")
cp "$bench/driver.c" "$bench/rust.rs" .
python3 "$bench/insertion_movement/generate.py"
python3 "$study/prepare.py" .
sha256sum ordinary.ll initial.ll module.h rust.rs block.rs sections.rs profile_driver.c > sha256.txt
{ rustc -Vv; clang --version; lscpu; uname -sm; } > environment.txt
rflags=(--edition 2024 -D warnings -C opt-level=3 -C target-cpu=native -C panic=abort)
rustc "${rflags[@]}" --crate-type staticlib rust.rs -o rust.a
rustc "${rflags[@]}" --crate-name rs_profile --crate-type lib --emit=obj sections.rs -o sections.o
objcopy --redefine-sym=rust_powersort=scan_powersort --redefine-sym=rust_standard=scan_standard sections.o sections.link.o
objdump -drwC sections.link.o > rust.asm
for kind in ordinary initial; do
    clang -O3 -march=native -Wno-override-module -c "$kind.ll" -o "$kind.o"
    objdump -drwC "$kind.o" > "$kind.asm"
done
nm -g --defined-only initial.o | awk 'NF==3 { print $3, "candidate_" $3 }' > names.txt
objcopy --redefine-syms=names.txt initial.o candidate.o
cpu=$(python3 -c 'import os; print(min(os.sched_getaffinity(0)))')
for order in normal_first candidate_first; do
    objects=(ordinary.o candidate.o)
    if [[ $order == candidate_first ]]; then objects=(candidate.o ordinary.o); fi
    clang -DSECTION_PROFILE -std=c11 -O3 -march=native -Wall -Wextra -Werror profile_driver.c \
        "${objects[@]}" sections.link.o rust.a -ldl -lpthread -lm -o profile
    nm -nS profile | grep -E 'vn2_call_arrange|[[:space:]](rust|scan)_powersort|[[:space:]](vn|rs)_(prepare|scan|reverse)$' > "$order-addresses.txt"
    taskset -c "$cpu" ./profile > "$order.csv"
done
python3 - <<'PY'
from collections import Counter
import csv
for name in ("normal_first","candidate_first"):
    rows = list(csv.DictReader(open(name+".csv")))
    cases = Counter((r["n"],r["pattern"],r["descending"],r["implementation"]) for r in rows)
    assert len(cases) == (9+6)*6, (name,len(cases))
    assert set(cases.values()) == {37}
    assert all(int(r["ns"]) > 0 and int(r["batch"]) > 0 for r in rows)
    print(name,len(rows),"checked trials")
PY
