#!/usr/bin/env bash
set -euo pipefail
cc=$1
gzip -dc natural_controls_old.ll.gz > old.ll
gzip -dc natural_controls_new.ll.gz > selected.ll
sha256sum --check <<'HASHES'
47f594a15e0cbd35860622079f8100a88e3cbb4d9f1ffebba85bc6e29fb0b530  old.ll
4c318e7cd7bfe44625cc3e9f38c5c2f31ac4fae22c8426f798b597bdb5e58cf2  selected.ll
HASHES
python3 natural_controls_proof.py old.ll old_thread.ll
python3 natural_controls_proof.py selected.ll selected_thread.ll
python3 natural_controls_rust.py
{ rustc -Vv; "$cc" --version; lscpu; uname -sm; git rev-parse HEAD; } > environment.txt
rustc --edition 2024 -D warnings -C opt-level=3 -C target-cpu=native -C panic=abort --crate-type staticlib rust.rs -o rust.a
rustc --edition 2024 -D warnings -C opt-level=3 -C target-cpu=native -C panic=abort --crate-name rust_scan --crate-type lib --emit=obj rust_scan.rs -o rust_scan.o
objcopy --redefine-sym=rust_powersort=scan_powersort --redefine-sym=rust_standard=scan_standard rust_scan.o matched-rust.link.o
objects=(selected.o)
"$cc" -O3 -march=native -Wno-override-module -c selected.ll -o selected.o
for v in old old_thread selected_thread; do
    "$cc" -O3 -march=native -Wno-override-module -c "$v.ll" -o "$v.o"
    nm -g --defined-only "$v.o" | awk -v p="$v" '{print $NF" "p"_"$NF}' > symbols
    objcopy --redefine-syms=symbols "$v.o" "$v.link.o"
    objects+=("$v.link.o")
done
cpu=$(python3 -c 'import os; print(min(os.sched_getaffinity(0)))')
for order in forward reverse; do
    if [[ "$order" == reverse ]]; then
        objects=(selected_thread.link.o old_thread.link.o old.link.o selected.o)
    fi
    "$cc" -DPROOF_MISS -std=c11 -O3 -march=native -Wall -Wextra -Werror driver.c "${objects[@]}" matched-rust.link.o rust.a -ldl -lpthread -lm -o compare
    taskset -c "$cpu" ./compare > "$order.csv"
    python3 summarize.py "$order.csv" "$order-medians.csv" selected old old_thread selected_thread rust_powersort rust_std rust_matched
done
