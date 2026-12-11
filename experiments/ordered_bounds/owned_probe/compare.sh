#!/usr/bin/env bash
set -euo pipefail
vn2=${1:-vn2}
# The two files are snapshots with the exact contents of the published candidates.
mkdir -p variants/early
cp ../../../v2/library/ordering.rails variants/early/ordering.rails
cp alternate.rails variants/early/ordered_search.rails
sed 's@../../../v2/library/@variants/early/@g' probe.rails > exit_first.rails
"$vn2" test probe.rails exit_first.rails | tee oracle.txt
"$vn2" check probe.rails exit_first.rails --certificates > cert.txt
"$vn2" validate cert.txt | tee validated.txt
"$vn2" emit-c probe.rails > module.h
"$vn2" emit-llvm probe.rails > module.ll
"$vn2" emit-llvm exit_first.rails > exit_first.ll
{ rustc -Vv;clang --version;lscpu; } > environment.txt
rustc --edition 2024 -D warnings -C opt-level=3 -C target-cpu=native -C panic=abort --crate-type staticlib baseline.rs -o models.a
for name in module exit_first; do
    clang -O3 -march=native -Wno-override-module -c "$name.ll" -o "$name.o"
    clang -O3 -march=native -Wno-override-module -S -emit-llvm "$name.ll" -o "$name.opt.ll"
    objdump -d -M intel --no-show-raw-insn "$name.o" > "$name.asm"
done
nm -g --defined-only exit_first.o | awk '{print $NF" alt_"$NF}' > symbols
objcopy --redefine-syms=symbols exit_first.o alternate.o
flags=(-O3 -march=native -std=c11 -Wall -Wextra -Werror)
clang "${flags[@]}" -c control.c -o control.o
objdump -d -M intel --no-show-raw-insn control.o > control.asm
clang "${flags[@]}" -DCOMPARE_LAYOUTS measure.c module.o alternate.o control.o models.a -lpthread -ldl -lm -o measure
for entry in rust_lower rust_upper rust_first; do
    objdump -d -M intel --no-show-raw-insn --disassemble="$entry" measure
done > baseline.asm
clang "${flags[@]}" -DCOMPARE_LAYOUTS -DCOUNT measure.c module.o alternate.o control.o models.a -Wl,--wrap=malloc,--wrap=realloc,--wrap=calloc,--wrap=aligned_alloc,--wrap=posix_memalign -lpthread -ldl -lm -o count
cpu=$(python3 -c 'import os; print(min(os.sched_getaffinity(0)))')
taskset -c "$cpu" ./measure > timings.csv
taskset -c "$cpu" ./count > allocations.csv
python3 summarize.py > summary.csv
cat summary.csv
