#!/usr/bin/env bash
set -euo pipefail
compiler=$(realpath "$1")
{ rustc -Vv; clang --version; lscpu; uname -sm; git rev-parse HEAD; sha256sum "$compiler"; } > environment.txt
"$compiler" test consumer.rails | tee oracle.txt
"$compiler" check consumer.rails --certificates > certificates.txt
"$compiler" validate certificates.txt | tee validate.txt
"$compiler" emit-c consumer.rails > module.h
"$compiler" emit-llvm consumer.rails > module.ll
python3 instrument.py
cpu=$(python3 -c 'import os; print(min(os.sched_getaffinity(0)))')
for mode in time counts; do
    ir=module.ll; rustflags=(); cflags=()
    if [ "$mode" = counts ]; then
        ir=counts.ll; rustflags=(--cfg traffic)
        cflags=(-DCOUNTS -Wl,--wrap=malloc,--wrap=calloc,--wrap=realloc,--wrap=free,--wrap=aligned_alloc,--wrap=posix_memalign)
    fi
    rustc --edition 2024 -D warnings -C opt-level=3 -C target-cpu=native -C panic=abort --crate-type staticlib "${rustflags[@]}" rust.rs -o "$mode.a"
    clang -O3 -march=native -Wno-override-module -c "$ir" -o "$mode.o"
    clang -O3 -march=native -std=c11 -Wall -Wextra -Werror driver.c "$mode.o" "$mode.a" "${cflags[@]}" -ldl -lpthread -lm -o "$mode.exe"
    taskset -c "$cpu" "./$mode.exe" > "$mode.csv"
done
objdump -dr time.o > rails.asm
rustc --edition 2024 -C opt-level=3 -C target-cpu=native --crate-type lib --emit=asm rust.rs -o rust.asm
clang -O2 -g -Wno-override-module -fsanitize=address -c asan.ll -o asan.o
nm -u asan.o > asan-symbols.txt
grep -E '__asan_report_(load|store)' asan-symbols.txt > /dev/null
clang -O2 -g -DQUICK -fsanitize=address,undefined -fno-sanitize-recover=all -std=c11 driver.c asan.o time.a -ldl -lpthread -lm -o sanity
ASAN_OPTIONS=detect_leaks=1 ./sanity > sanitizer.csv
python3 summarize.py
