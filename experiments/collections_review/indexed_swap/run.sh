#!/usr/bin/env bash
# Run from this directory. The output directory holds all generated files.
set -euo pipefail
compiler=$(realpath "$1")
out=$(realpath -m "$2")
mkdir -p "$out"
"$compiler" format exchange.rails --check
"$compiler" check --certificates exchange.rails > "$out/certificates.txt"
"$compiler" validate "$out/certificates.txt"
"$compiler" emit-llvm exchange.rails --usize 64 > "$out/exchange.ll"
"$compiler" emit-c exchange.rails --usize 64 > "$out/exchange.h"
rustc --edition 2024 -D warnings -C opt-level=3 -C target-cpu=native \
    --crate-type=staticlib baseline.rs -o "$out/baseline.a"
clang -O3 -march=native -Wno-override-module -c "$out/exchange.ll" -o "$out/exchange.o"
clang -std=c11 -O3 -march=native -Wall -Wextra -Werror -I "$out" measure.c \
    "$out/exchange.o" "$out/baseline.a" -lm -ldl -lpthread \
    -Wl,--wrap=malloc,--wrap=calloc,--wrap=realloc,--wrap=free -o "$out/compare"
{
    uname -sm
    lscpu | awk -F: '/^Model name:/{print $2}'
    clang --version | head -1
    rustc --version --verbose
} > "$out/toolchain.txt"
objdump -d --disassemble=vn2_call_exchange "$out/compare" > "$out/rails-wrapper.asm"
objdump -d --disassemble=rust_checked_swap "$out/compare" > "$out/rust.asm"
objdump -d --disassemble=vn2_exchange "$out/compare" > "$out/rails-body.asm"
cpu=$(awk '/^Cpus_allowed_list:/{print $2}' /proc/self/status | cut -d, -f1 | cut -d- -f1)
taskset -c "$cpu" "$out/compare" > "$out/timings.csv"
python3 - "$out/timings.csv" > "$out/summary.csv" <<'PY'
import csv, statistics, sys
from collections import defaultdict
groups = defaultdict(lambda: defaultdict(list))
with open(sys.argv[1]) as f:
    for row in csv.DictReader(f):
        key = (int(row['rows']), row['pattern'])
        assert all(int(row[c]) == 0 for c in ('allocations', 'requested_bytes', 'frees'))
        groups[key][row['implementation']].append(int(row['elapsed_ns']) / int(row['calls']))
assert len(groups) == 15
print('rows,pattern,rails_ns,rust_ns,rails_over_rust')
for (size, pattern), values in groups.items():
    assert len(values['rails']) == len(values['rust']) == 11
    rails, rust = (statistics.median(values[name]) for name in ('rails', 'rust'))
    print(f'{size},{pattern},{rails:.3f},{rust:.3f},{rails/rust:.3f}')
PY
cat "$out/summary.csv"
