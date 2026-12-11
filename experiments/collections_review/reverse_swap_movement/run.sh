#!/usr/bin/env bash
set -euo pipefail
study=$(cd "$(dirname "$0")" && pwd)
qual=$1
sources=$2
ranges=$3
cc=${CLANG:-clang}
cpu=$(python3 -c 'import os; print(min(os.sched_getaffinity(0)))')
{ "$cc" --version; rustc -Vv; lscpu; echo "Pinned logical CPU: $cpu"; } > environment.txt
python3 "$study/generate.py" "$qual" > algebra.txt
python3 "$study/driver.py" "$sources"
cp "$qual/profile-64.h" module.h
rustc --edition 2024 -D warnings -C opt-level=3 -C target-cpu=native -C panic=abort \
    --crate-name sort_bench --crate-type staticlib rust.rs -o rust.a
for name in ordinary distance scoped copied both; do
    "$cc" -O3 -march=native -Wno-override-module -c "$name.ll" -o "$name.raw.o"
    if [[ $name == ordinary ]]; then
        cp "$name.raw.o" "$name.o"
    else
        nm --extern-only --defined-only --format=posix "$name.raw.o" |
            awk -v mode="$name" '{print $1, mode "_" $1}' > names.txt
        objcopy --redefine-syms=names.txt "$name.raw.o" "$name.o"
    fi
    objdump -drwC "$name.o" > "$name.asm"
    nm -nS "$name.o" > "$name.symbols"
    sed "s/pairs_vn2_call/${name}_vn2_call/g" "$ranges" > ranges.c
    if [[ $name == ordinary ]]; then sed -i 's/ordinary_vn2_call/vn2_call/g' ranges.c; fi
    "$cc" -O2 -Wall -Wextra -Werror -I. ranges.c "$name.o" -o ranges
    ./ranges
    echo "$name 47905 reversal intervals retained fields and owners" >> intervals.txt
done
for mode in whole stage; do
    "$cc" -O3 -march=native -std=c11 -Wall -Wextra -Werror -I. -c "$mode.c" -o "$mode-driver.o"
    for order in a b; do
        objects=(ordinary.o distance.o scoped.o copied.o both.o)
        if [[ $order == b ]]; then objects=(both.o copied.o scoped.o distance.o ordinary.o); fi
        "$cc" -O3 -march=native "$mode-driver.o" "${objects[@]}" rust.a -lpthread -ldl -lm -o profile
        nm -nS profile | awk '$NF ~ /(vn2_call_arrange|rust_powersort|rust_standard|rust_reverse|main)$/' > "$mode-$order.addresses"
        taskset -c "$cpu" ./profile > "$mode-$order.csv"
    done
done
sha256sum *.ll *.o *.c rust.rs *.csv > hashes.txt
