#!/usr/bin/env bash
set -euo pipefail
new=$(realpath "$1")
old=$(realpath "$2")
bash measure.sh "$new"
sha256sum "$new" "$old" > compiler-hashes.txt
lib=../../../v2/library
cp "$lib/ordering.rails" natural_controls_original.rails
trap 'cp natural_controls_original.rails "$lib/ordering.rails"' EXIT
objects=(time.o)
variants=(old old_scan_stop old_all new_scan new_fast_scan new_scan_stop new_all)
for variant in "${variants[@]}"; do
    case "$variant" in
      old) c="$old"; source=natural_controls_original.rails;;
      old_*) c="$old"; source="$lib/natural_controls_${variant#old_}.rails";;
      new_*) c="$new"; source="$lib/natural_controls_${variant#new_}.rails";;
    esac
    cp "$source" "$lib/ordering.rails"
    "$c" test consumer.rails | tee "$variant-oracle.txt"
    if ! "$c" check consumer.rails --certificates > "$variant-certificates.txt"; then tail -4 "$variant-certificates.txt"; exit 1; fi
    "$c" validate "$variant-certificates.txt" | tee "$variant-validate.txt"
    "$c" emit-llvm consumer.rails > "$variant.ll"
    grep -Fxq 'merge.reserve:' "$variant.ll"
    clang -O3 -march=native -Wno-override-module -c "$variant.ll" -o "$variant.o"
    nm -g --defined-only "$variant.o" | awk -v p="$variant" '{print $NF" "p"_"$NF}' > symbols
    objcopy --redefine-syms=symbols "$variant.o" "$variant.link.o"
    objdump -dr "$variant.link.o" > "$variant.asm"
    objects+=("$variant.link.o")
done
python3 natural_controls_rust.py
for variant in rust_scan rust_fastscan; do
    rustc --edition 2024 -D warnings -C panic=abort -C opt-level=3 -C target-cpu=native --crate-name "$variant" --crate-type lib --emit=obj "$variant.rs" -o "$variant.o"
    objcopy "--redefine-sym=rust_powersort=${variant}_vn2_call_arrange" "--redefine-sym=rust_standard=${variant}_standard" "$variant.o" "$variant.link.o"
    objects+=("$variant.link.o")
done
clang -DJOIN_PREP -std=c11 -O3 -march=native -Wall -Wextra -Werror driver.c "${objects[@]}" time.a -lpthread -ldl -lm -o natural
cpu=$(python3 -c 'import os; print(min(os.sched_getaffinity(0)))')
taskset -c "$cpu" ./natural > joined.csv
python3 summarize.py joined.csv joined-medians.csv rails rust_powersort rust_std "${variants[@]}" rust_scan rust_fastscan
