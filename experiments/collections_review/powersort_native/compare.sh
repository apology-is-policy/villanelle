#!/usr/bin/env bash
set -euo pipefail
compiler=$(realpath "$1")
bash measure.sh "$compiler"
python3 variants.py
for variant in direction normalize fixed; do
    "$compiler" test "$variant.rails" | tee "$variant-oracle.txt"
    "$compiler" check "$variant.rails" --certificates > "$variant-certificates.txt"
    "$compiler" validate "$variant-certificates.txt" | tee "$variant-validate.txt"
    "$compiler" emit-llvm "$variant.rails" > "$variant.ll"
    grep -c '^merge.reserve:' "$variant.ll" > "$variant-guards.txt"
    expected=1; if [ "$variant" = fixed ]; then expected=2; fi
    test "$(cat "$variant-guards.txt")" -eq "$expected"
    clang -O3 -march=native -Wno-override-module -c "$variant.ll" -o "$variant.o"
    nm -g --defined-only "$variant.o" | awk -v p="$variant" '{print $NF" "p"_"$NF}' > symbols
    objcopy --redefine-syms=symbols "$variant.o" "$variant.link.o"
    objdump -dr "$variant.link.o" > "$variant.asm"
done
rustc --edition 2024 -D warnings --cfg equality_first -C panic=abort -C opt-level=3 -C target-cpu=native --crate-name eq_model --crate-type lib --emit=obj rust.rs -o eq.o
objcopy --redefine-sym=rust_powersort=eq_powersort --redefine-sym=rust_standard=eq_standard eq.o eq.link.o
clang -DVARIANTS -std=c11 -O3 -march=native -Wall -Wextra -Werror driver.c time.o fixed.link.o direction.link.o normalize.link.o eq.link.o time.a -lpthread -ldl -lm -o variants.exe
cpu=$(python3 -c 'import os; print(min(os.sched_getaffinity(0)))')
taskset -c "$cpu" ./variants.exe > variants.csv
python3 - <<'PY'
import csv,statistics
from collections import defaultdict
groups=defaultdict(lambda:defaultdict(list))
for r in csv.DictReader(open("variants.csv")):
    if int(r["round"])==0:continue
    key=(r["n"],r["pattern"],r["descending"])
    groups[key][r["implementation"]].append(int(r["ns"])/int(r["batch"]))
with open("variant-medians.csv","w") as f:
    writer=csv.writer(f)
    names=["rails","direction_first","normalize_keys","fixed_direction","rust_equality_first","rust_powersort","rust_std"]
    writer.writerow(["n","pattern","descending",*names])
    for key,methods in groups.items():
        assert all(len(trials)==11 for trials in methods.values())
        writer.writerow([*key,*(statistics.median(methods[n]) for n in names)])
PY
