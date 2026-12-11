#!/usr/bin/env bash
set -euo pipefail
bash measure.sh "$1"
objects=(time.o)
variants=(dereference alias internal wrapper full row_alias split split_full split_internal)
for variant in "${variants[@]}"; do
    ir=module.ll
    if [[ "$variant" = split* ]]; then
        python3 swap_controls.py module.ll split probe-swap.ll 4
        ir=probe-swap.ll
    fi
    python3 borrow_controls.py "$ir" "$variant" "$variant.ll"
    clang -O3 -march=native -Wno-override-module -c "$variant.ll" -o "$variant.o"
    nm -g --defined-only "$variant.o" | awk -v p="$variant" '{print $NF" "p"_"$NF}' > symbols
    objcopy --redefine-syms=symbols "$variant.o" "$variant.link.o"
    objdump -dr "$variant.link.o" > "$variant.asm"
    objects+=("$variant.link.o")
done
clang -DBORROW_CONTROLS -std=c11 -O3 -march=native -Wall -Wextra -Werror driver.c "${objects[@]}" time.a -lpthread -ldl -lm -o borrower
cpu=$(python3 -c 'import os; print(min(os.sched_getaffinity(0)))')
taskset -c "$cpu" ./borrower > borrow.csv
python3 summarize.py borrow.csv borrow-medians.csv rails rust_powersort rust_std "${variants[@]}"
