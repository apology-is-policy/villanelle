#!/usr/bin/env bash
set -euo pipefail

compiler=$(realpath "${1:?pass the vn2 release binary}")
src=$(cd "$(dirname "$0")" && pwd)
mkdir -p "${2:?pass a results directory}"
cd "$2"
{ rustc -Vv; clang --version; lscpu | sed -n '1,25p'; } > environment.txt
"$compiler" format "$src/consumer.rails" --check
"$compiler" check "$src/consumer.rails" --certificates > certificates.txt
"$compiler" validate certificates.txt > validated.txt
"$compiler" emit-c "$src/consumer.rails" > module.h
"$compiler" emit-llvm "$src/consumer.rails" > module.ll
python3 "$src/instrument.py"
cpu=$(python3 -c 'import os; print(min(os.sched_getaffinity(0)))')
for mode in time counts; do
    ir=module.ll
    rustflags=()
    cflags=()
    if test "$mode" = counts; then
        ir=counts.ll
        rustflags=(--cfg measure_counts)
        cflags=(-DCOUNTS -Wl,--wrap=malloc,--wrap=realloc,--wrap=free)
    fi
    rustc --edition 2024 -D warnings -C opt-level=3 -C target-cpu=native -C panic=abort \
        --crate-type staticlib "${rustflags[@]}" "$src/model.rs" -o "$mode.a"
    clang -O3 -march=native -Wno-override-module -c "$ir" -o "$mode.o"
    clang -O3 -march=native -std=c11 -Wall -Wextra -Werror -I. "$src/driver.c" \
        "$mode.o" "$mode.a" "${cflags[@]}" -ldl -lpthread -lm -o "$mode.exe"
    taskset -c "$cpu" "./$mode.exe" > "$mode.csv"
done
objdump -dr time.o > rails.asm
rustc --edition 2024 -C opt-level=3 -C target-cpu=native --crate-type lib --emit=asm "$src/model.rs" -o rust.asm
clang -O2 -g -Wno-override-module -fsanitize=address -c asan.ll -o asan.o
nm -u asan.o > asan-symbols.txt
grep -E '__asan_report_(load|store)' asan-symbols.txt > /dev/null
clang -O2 -g -DQUICK -fsanitize=address,undefined -fno-sanitize-recover=all -I. \
    "$src/driver.c" asan.o time.a -ldl -lpthread -lm -o sanity
ASAN_OPTIONS=detect_leaks=1 ./sanity > sanitizer.csv
python3 "$src/summarize.py"
