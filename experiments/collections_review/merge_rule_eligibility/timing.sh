#!/usr/bin/env bash
set -euo pipefail

study=$(cd "$(dirname "$0")" && pwd)
bench=$1
compiler=${CLANG:-clang}
cpu=$(python3 -c 'import os; print(min(os.sched_getaffinity(0)))')
{ "$compiler" --version; rustc -Vv; lscpu; echo "Pinned logical CPU: $cpu"; } > environment.txt
python3 "$study/timing.py" "$bench"
cmp base-profile-64.ll original-profile-64.ll
cp profile-64.h module.h
rustc --edition 2024 -D warnings -C opt-level=3 -C target-cpu=native -C panic=abort \
    --crate-name rust --crate-type staticlib "$bench/rust.rs" -o rust.a
for mode in original copy split; do
    "$compiler" -O3 -march=native -Wno-override-module -c "$mode-profile-64.ll" -o "$mode.raw.o"
    if [[ $mode == original ]]; then
        cp "$mode.raw.o" "$mode.o"
    else
        nm --extern-only --defined-only --format=posix "$mode.raw.o" |
            awk -v mode="$mode" '{print $1, mode "_" $1}' > symbols.lst
        objcopy --redefine-syms=symbols.lst "$mode.raw.o" "$mode.o"
    fi
    objdump -drwC "$mode.o" > "$mode.asm"
    nm -nS "$mode.o" > "$mode.symbols"
done
"$compiler" -std=c11 -O3 -march=native -Wall -Wextra -Werror -I. -c timing.c -o timing.o
sha256sum *-profile-64.ll *-64.h timing.c original.o copy.o split.o "$bench/rust.rs" > timing.sha256
for layout in a b; do
    if [[ $layout == a ]]; then objects=(original.o copy.o split.o); else objects=(split.o copy.o original.o); fi
    "$compiler" -O3 -march=native timing.o "${objects[@]}" rust.a -lpthread -ldl -lm -o profile
    nm -nS profile | awk '$NF ~ /(vn2_call_arrange|rust_powersort|rust_standard|main)$/' > "$layout.addresses"
    taskset -c "$cpu" ./profile > "$layout.csv"
    sha256sum "$layout.csv" >> timing.sha256
done
