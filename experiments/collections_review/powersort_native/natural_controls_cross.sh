#!/usr/bin/env bash
set -euo pipefail
variants=(scan stop scan_stop prior direct prior_stop direct_stop scan_carry scan_carry_stop)
if [[ "$1" == emit ]]; then
    c=$(realpath "$2")
    lib=../../../v2/library
    cp "$lib/ordering.rails" natural_controls_original.rails
    trap 'cp natural_controls_original.rails "$lib/ordering.rails"' EXIT
    mkdir ir
    "$c" emit-c consumer.rails > ir/module.h
    "$c" emit-llvm consumer.rails > ir/base.ll
    for v in "${variants[@]}"; do
        cp "$lib/natural_controls_$v.rails" "$lib/ordering.rails"
        "$c" test consumer.rails | tee "ir/$v-oracle.txt"
        if ! "$c" check consumer.rails --certificates > "ir/$v-certificates.txt"; then tail -4 "ir/$v-certificates.txt"; exit 1; fi
        "$c" validate "ir/$v-certificates.txt" | tee "ir/$v-validate.txt"
        "$c" emit-llvm consumer.rails > "ir/$v.ll"
        grep -Fxq 'merge.reserve:' "ir/$v.ll"
    done
    sha256sum ir/*.ll > ir/sha256.txt
    exit 0
fi
cc=$2
{ rustc -Vv; "$cc" --version; lscpu; uname -sm; git rev-parse HEAD; } > environment.txt
sha256sum --check ir/sha256.txt
cp ir/module.h module.h
python3 natural_controls_rust.py
rustc --edition 2024 -D warnings -C opt-level=3 -C target-cpu=native -C panic=abort --crate-type staticlib rust.rs -o rust.a
rustc --edition 2024 -D warnings -C opt-level=3 -C target-cpu=native -C panic=abort --crate-name rust_scan --crate-type lib --emit=obj rust_scan.rs -o rust_scan.o
objcopy --redefine-sym=rust_powersort=scan_powersort --redefine-sym=rust_standard=scan_standard rust_scan.o matched-rust.link.o
objects=(base.o)
"$cc" -O3 -march=native -Wno-override-module -c ir/base.ll -o base.o
for v in "${variants[@]}"; do
    "$cc" -O3 -march=native -Wno-override-module -c "ir/$v.ll" -o "$v.o"
    nm -g --defined-only "$v.o" | awk -v p="$v" '{print $NF" "p"_"$NF}' > symbols
    objcopy --redefine-syms=symbols "$v.o" "$v.link.o"
    objects+=("$v.link.o")
done
cpu=$(python3 -c 'import os; print(min(os.sched_getaffinity(0)))')
for order in forward reverse; do
    if [[ "$order" == reverse ]]; then
        reversed=()
        for ((i=${#objects[@]}-1;i>=0;i--)); do reversed+=("${objects[i]}"); done
        objects=("${reversed[@]}")
    fi
    "$cc" -DCROSS_SCAN -std=c11 -O3 -march=native -Wall -Wextra -Werror driver.c "${objects[@]}" matched-rust.link.o rust.a -ldl -lpthread -lm -o scan-compare.exe
    taskset -c "$cpu" ./scan-compare.exe > "$order.csv"
    python3 summarize.py "$order.csv" "$order-medians.csv" rails rust_powersort rust_std rust_matched "${variants[@]}"
done
