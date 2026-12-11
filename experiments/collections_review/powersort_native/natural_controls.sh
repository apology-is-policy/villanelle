#!/usr/bin/env bash
set -euo pipefail
compiler=$(realpath "$1")
bash measure.sh "$compiler"
lib=../../../v2/library
cp "$lib/ordering.rails" natural_controls_original.rails
trap 'cp natural_controls_original.rails "$lib/ordering.rails"' EXIT
objects=(time.o)
variants=(fast scan stop fast_scan fast_stop scan_stop all)
for variant in "${variants[@]}"; do
    cp "$lib/natural_controls_$variant.rails" "$lib/ordering.rails"
    "$compiler" test consumer.rails | tee "$variant-oracle.txt"
    if ! "$compiler" check consumer.rails --certificates > "$variant-certificates.txt"; then tail -4 "$variant-certificates.txt"; exit 1; fi
    "$compiler" validate "$variant-certificates.txt" | tee "$variant-validate.txt"
    "$compiler" emit-llvm consumer.rails > "$variant.ll"
    grep -Fxq 'merge.reserve:' "$variant.ll"
    clang -O3 -march=native -Wno-override-module -c "$variant.ll" -o "$variant.o"
    nm -g --defined-only "$variant.o" | awk -v p="$variant" '{print $NF" "p"_"$NF}' > symbols
    objcopy --redefine-syms=symbols "$variant.o" "$variant.link.o"
    objdump -dr "$variant.link.o" > "$variant.asm"
    objects+=("$variant.link.o")
done
clang -DNATURAL_CONTROLS -std=c11 -O3 -march=native -Wall -Wextra -Werror driver.c "${objects[@]}" time.a -lpthread -ldl -lm -o natural
cpu=$(python3 -c 'import os; print(min(os.sched_getaffinity(0)))')
taskset -c "$cpu" ./natural > natural.csv
python3 summarize.py natural.csv natural-medians.csv rails rust_powersort rust_std "${variants[@]}"
