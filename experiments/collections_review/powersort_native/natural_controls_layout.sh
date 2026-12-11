#!/usr/bin/env bash
set -euo pipefail
gzip -dc natural_controls_old.ll.gz > old.ll
gzip -dc natural_controls_new.ll.gz > current.ll
sha256sum --check <<'HASHES'
47f594a15e0cbd35860622079f8100a88e3cbb4d9f1ffebba85bc6e29fb0b530  old.ll
4c318e7cd7bfe44625cc3e9f38c5c2f31ac4fae22c8426f798b597bdb5e58cf2  current.ll
HASHES
python3 natural_controls_rust.py
{ rustc -Vv; clang --version; lscpu; uname -sm; git rev-parse HEAD; } > environment.txt
cpu=$(python3 -c 'import os; print(min(os.sched_getaffinity(0)))')
for pass in time profile; do
    if [[ "$pass" == profile ]]; then
        [[ "${PROFILE:-0}" == 1 ]] || break
        arch=(-march=x86-64-v3 -g)
        rarch=(-C target-cpu=x86-64-v3 -g)
        defs=(-DQUICK)
    else
        arch=(-march=native)
        rarch=(-C target-cpu=native)
        defs=()
    fi
    clang -O3 "${arch[@]}" -Wno-override-module -c current.ll -o current.o
    clang -O3 "${arch[@]}" -Wno-override-module -c old.ll -o old.o
    nm -g --defined-only old.o | awk '{print $NF" old_"$NF}' > symbols
    objcopy --redefine-syms=symbols old.o old.link.o
    rustc --edition 2024 -D warnings -C opt-level=3 "${rarch[@]}" -C panic=abort --crate-type staticlib rust.rs -o rust.a
    rustc --edition 2024 -D warnings -C opt-level=3 "${rarch[@]}" -C panic=abort --crate-name rust_scan --crate-type lib --emit=obj rust_scan.rs -o rust_scan.o
    objcopy --redefine-sym=rust_powersort=scan_powersort --redefine-sym=rust_standard=scan_standard rust_scan.o scan.link.o
    for order in current_first previous_first; do
        if [[ "$order" == current_first ]]; then
            objects=(current.o old.link.o scan.link.o)
        else
            objects=(old.link.o scan.link.o current.o)
        fi
        clang -DLAYOUT -std=c11 -O3 "${arch[@]}" "${defs[@]}" -Wall -Wextra -Werror driver.c "${objects[@]}" rust.a -ldl -lpthread -lm -o compare
        if [[ "$pass" == time ]]; then
            nm -n compare | grep -E ' (vn2_call_arrange|old_vn2_call_arrange|rust_powersort|rust_standard|scan_powersort)$' > "$order-addresses.txt"
            taskset -c "$cpu" ./compare > "$order.csv"
            python3 summarize.py "$order.csv" "$order-medians.csv" current previous rust_original rust_matched rust_std
        else
            for group in 32:0:0 32:4:1 63:1:1 65:5:1 4096:0:0 4096:3:0; do
                IFS=: read -r n pattern down <<< "$group"
                for method in 0 1 2 3 4; do
                    names=(vn2_call_arrange old_vn2_call_arrange rust_powersort scan_powersort rust_standard)
                    tag="$n-$pattern-$down-$method"
                    valgrind --tool=callgrind --collect-atstart=no --toggle-collect="${names[$method]}" --callgrind-out-file="callgrind.$tag" ./compare "$n" "$pattern" "$down" "$method" > "profile-$tag.txt" 2>&1
                    callgrind_annotate --auto=no --inclusive=no --threshold=99 "callgrind.$tag" > "attribution-$tag.txt"
                    printf '%s ' "$tag" >> profile-totals.txt
                    grep -E '^summary:' "callgrind.$tag" >> profile-totals.txt
                done
            done
            break
        fi
    done
done
