#!/usr/bin/env bash
set -euo pipefail
vn2=${1:-vn2}
"${vn2}" test probe.rails | tee oracle.txt
"${vn2}" check probe.rails --certificates > cert.txt
"${vn2}" validate cert.txt | tee validated.txt
"${vn2}" emit-c probe.rails > module.h
"${vn2}" emit-llvm probe.rails > module.ll
{ rustc -Vv; clang --version; lscpu; } > environment.txt
rustc --edition 2024 -D warnings -C opt-level=3 -C target-cpu=native -C panic=abort --crate-type staticlib baseline.rs -o models.a
clang -O3 -march=native -Wno-override-module -c module.ll -o module.o
flags=(-O3 -march=native -std=c11 -Wall -Wextra -Werror)
clang "${flags[@]}" measure.c module.o models.a -lpthread -ldl -lm -o measure
clang "${flags[@]}" -DCOUNT measure.c module.o models.a -Wl,--wrap=malloc,--wrap=realloc,--wrap=calloc,--wrap=aligned_alloc,--wrap=posix_memalign -lpthread -ldl -lm -o count
cpu=$(python3 -c 'import os; print(min(os.sched_getaffinity(0)))')
taskset -c "$cpu" ./measure > timings.csv
taskset -c "$cpu" ./count > allocations.csv
python3 summarize.py > summary.csv
cat summary.csv
