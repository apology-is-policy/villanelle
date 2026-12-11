#!/usr/bin/env bash
# The second comparison changes only inlining of the private insertion body.
set -euo pipefail
study=$(cd "$(dirname "$0")" && pwd)
bench=$(dirname "$study")
python3 "$study/generate.py" --template
python3 "$study/outline.py"
bash build.sh "$bench/placement_balance"
cpu=$(python3 -c 'import os; print(min(os.sched_getaffinity(0)))')
{ clang --version; rustc -Vv; lscpu; uname -sm; } > environment.txt
if [[ $# == 0 ]]; then set -- a b; fi
for layout in "$@"; do taskset -c "$cpu" "./replay-$layout" < schedule.txt > "measure-$layout.csv"; done
python3 check.py timings-x86 measure-a.csv measure-b.csv > summary.csv
for file in ordinary early limited; do objdump -dr "$file.o" > "$file.asm"; size -A "$file.o"; done > sections.txt
rustc --edition 2024 -D warnings -C opt-level=3 -C target-cpu=native -C panic=abort --crate-type lib --emit=asm=rust-block.asm,llvm-ir=rust-block.ll block.rs
clang -O3 -march=native -Wno-override-module -S -emit-llvm block.placed.ll -o outlined-optimized.ll
sha256sum ordinary.ll block.ll ordinary.placed.ll block.placed.ll early.placed.ll rust.rs block.rs replay-a replay-b schedule.txt measure-a.csv measure-b.csv summary.csv > sha256.txt
