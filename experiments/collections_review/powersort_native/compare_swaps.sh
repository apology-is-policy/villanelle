#!/usr/bin/env bash
set -euo pipefail
compiler=$(realpath "$1")
bash measure.sh "$compiler"
python3 variants.py
"$compiler" test fixed.rails | tee fixed-oracle.txt
"$compiler" check fixed.rails --certificates > fixed-certificates.txt
"$compiler" validate fixed-certificates.txt | tee fixed-validate.txt
"$compiler" emit-llvm fixed.rails > fixed.ll
objects=(time.o)
for variant in split alias bytes bytes_split fixed_plain fixed_split fixed_alias fixed_moves fixed_bytes; do
    case "$variant" in
        fixed_plain) cp fixed.ll "$variant.ll";;
        fixed_split) python3 swap_controls.py fixed.ll split "$variant.ll" 5;;
        fixed_alias) python3 swap_controls.py fixed.ll alias "$variant.ll" 5;;
        fixed_moves) python3 swap_controls.py fixed.ll bytes "$variant.ll" 5;;
        fixed_bytes) python3 swap_controls.py fixed.ll bytes_split "$variant.ll" 5;;
        *) python3 swap_controls.py module.ll "$variant" "$variant.ll" 4;;
    esac
    clang -O3 -march=native -Wno-override-module -c "$variant.ll" -o "$variant.o"
    nm -g --defined-only "$variant.o" | awk -v p="$variant" '{print $NF" "p"_"$NF}' > symbols
    objcopy --redefine-syms=symbols "$variant.o" "$variant.link.o"
    objdump -dr "$variant.link.o" > "$variant.asm"
    objects+=("$variant.link.o")
done
objects+=(time.a)
clang -DSWAP_CONTROLS -std=c11 -O3 -march=native -Wall -Wextra -Werror driver.c "${objects[@]}" -lpthread -ldl -lm -o swaps.exe
cpu=$(python3 -c 'import os; print(min(os.sched_getaffinity(0)))')
taskset -c "$cpu" ./swaps.exe > swaps.csv
python3 - <<'PY'
import csv,statistics
from collections import defaultdict
groups=defaultdict(lambda:defaultdict(list))
for r in csv.DictReader(open("swaps.csv")):
    if int(r["round"])==0:continue
    key=(r["n"],r["pattern"],r["descending"])
    groups[key][r["implementation"]].append(int(r["ns"])/int(r["batch"]))
with open("swap-medians.csv","w") as f:
    writer=csv.writer(f)
    names=["rails","bounds_first","bounds_alias","bytes","bounds_bytes","fixed_bounds_bytes","fixed_plain","fixed_bounds_first","fixed_bounds_alias","fixed_bytes_only","rust_powersort","rust_std"]
    writer.writerow(["n","pattern","descending",*names])
    for key,methods in groups.items():
        assert all(len(trials)==11 for trials in methods.values())
        writer.writerow([*key,*(statistics.median(methods[n]) for n in names)])
PY
