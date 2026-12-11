#!/usr/bin/env bash
set -euo pipefail
study=$(cd "$(dirname "$0")" && pwd)
bench=$(dirname "$study")
cp "$bench/driver.c" "$bench/rust.rs" .
python3 "$bench/insertion_movement/generate.py" --template
python3 "$bench/insertion_movement/direction.py"
python3 "$study/source_driver.py"
sha256sum ordinary.ll source.ll directed.ll source_directed.ll block.rs rust.rs source_driver.c > sha256.txt
{ rustc -Vv; clang --version; lscpu; uname -sm; } > environment.txt
rflags=(--edition 2024 -D warnings -C opt-level=3 -C target-cpu=native -C panic=abort)
rustc "${rflags[@]}" --crate-type staticlib rust.rs -o rust.a
rustc "${rflags[@]}" --crate-name rs_profile --crate-type lib --emit=obj block.rs -o block.o
objcopy --redefine-sym=rust_powersort=scan_powersort --redefine-sym=rust_standard=scan_standard block.o block.link.o
for file in ordinary source directed source_directed; do
    clang -O3 -march=native -Wno-override-module -c "$file.ll" -o "$file.o"
    objdump -drwC "$file.o" > "$file.asm"
    if [[ $file != ordinary ]]; then
        nm -g --defined-only "$file.o" | awk -v pre="$file" 'NF==3 { print $3, pre "_" $3 }' > names.txt
        objcopy --redefine-syms=names.txt "$file.o" "$file.link.o"
    fi
done
cpu=$(python3 -c 'import os; print(min(os.sched_getaffinity(0)))')
for order in normal_first candidate_first; do
    objects=(ordinary.o source.link.o directed.link.o source_directed.link.o)
    if [[ $order == candidate_first ]]; then objects=(source_directed.link.o directed.link.o source.link.o ordinary.o); fi
    clang -DSOURCE_PROFILE -std=c11 -O3 -march=native -Wall -Wextra -Werror source_driver.c \
        "${objects[@]}" block.link.o rust.a -ldl -lpthread -lm -o profile
    nm -nS profile | grep vn2_call_arrange > "$order-addresses.txt"
    taskset -c "$cpu" ./profile > "$order.csv"
done
