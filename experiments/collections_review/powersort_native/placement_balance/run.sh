#!/usr/bin/env bash
set -euo pipefail
study=$(cd "$(dirname "$0")" && pwd)
cpu=$(python3 -c 'import os; print(min(os.sched_getaffinity(0)))')
{ clang --version; rustc -Vv; lscpu; uname -sm; } > environment.txt
# Alternate binary order on the two identical runner labels, leaving the full
# event schedule inside each process fixed.
for layout in "$@"; do
    taskset -c "$cpu" "./replay-$layout" < schedule.txt > "measure-$layout.csv"
done
python3 "$study/check.py" timings-x86 measure-a.csv measure-b.csv > summary.csv
sha256sum ordinary.ll early.ll limited.ll module.h replay-a replay-b schedule.txt measure-a.csv measure-b.csv > sha256.txt
for f in layout-{a,b}.nm; do
    awk '$NF ~ /^(vn2_call_arrange|early_vn2_call_arrange|late_vn2_call_arrange|vn2_ctrl_6|main|rust_powersort|scan_powersort|rust_standard)$/' "$f" > "$f.selected"
done
