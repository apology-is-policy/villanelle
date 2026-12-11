#!/usr/bin/env bash
set -euo pipefail

study=$(cd "$(dirname "$0")" && pwd)
compiler=$(command -v "${CLANG:-clang}")
cpu=$(python3 -c 'import os; print(min(os.sched_getaffinity(0)))')
{
    "$compiler" --version
    rustc -Vv
    uname -sm
    lscpu
    echo "Pinned logical CPU: $cpu"
} > environment.txt

sha256sum ordinary.ll module.h > frozen-inputs.sha256
cp "$study/../rust.rs" rust.rs
python3 "$study/generate.py"
extra=()
if [[ ${MERGE_RULE_PROBE:-0} == 1 ]]; then
    PYTHONDONTWRITEBYTECODE=1 python3 "$study/rule_probe.py"
    extra=(ordinaryrule directedrule auditordinary auditdirected)
fi
extra_objects=()
for variant in "${extra[@]}"; do extra_objects+=("$variant.o"); done
sha256sum --check frozen-inputs.sha256
(
    cd "$study"
    sha256sum generate.py run.sh stages.rs stages.c run_cases.c
) > sha256.txt
sha256sum ordinary.ll module.h directed.ll trace.ll scheduler.ll original.rs block.rs rust.rs frozen-block.rs driver.c >> sha256.txt

rust_flags=(--edition 2024 -D warnings -C opt-level=3 -C target-cpu=native -C panic=abort)
rustc "${rust_flags[@]}" --crate-type staticlib rust.rs -o rust.a
rustc "${rust_flags[@]}" --crate-name rust_scan --crate-type lib --emit=obj frozen-block.rs -o frozen-block.raw.o
objcopy --redefine-sym=rust_powersort=block_powersort --redefine-sym=rust_standard=block_standard frozen-block.raw.o frozen-block.o
rustc "${rust_flags[@]}" --crate-name sort_original --crate-type lib --emit=obj original.rs -o stages.o
rustc "${rust_flags[@]}" --crate-name sort_block --crate-type lib --emit=obj block.rs -o block.o

native_flags=(-O3 -march=native -Wno-override-module)
"$compiler" "${native_flags[@]}" -c ordinary.ll -o ordinary.o
for variant in directed trace scheduler "${extra[@]}"; do
    "$compiler" "${native_flags[@]}" -c "$variant.ll" -o "$variant.raw.o"
    # Rename definitions only. The driver supplies the external trace callbacks.
    nm --extern-only --defined-only --format=posix "$variant.raw.o" |
        awk -v prefix="$variant" '{print $1, prefix "_" $1}' > "$variant.exports"
    test -s "$variant.exports"
    objcopy --redefine-syms="$variant.exports" "$variant.raw.o" "$variant.o"
done
"$compiler" -std=c11 -O3 -march=native -Wall -Wextra -Werror -I. -c driver.c -o driver.o

objects=(ordinary.o directed.o trace.o scheduler.o "${extra_objects[@]}" block.o stages.o frozen-block.o driver.o)
size -A "${objects[@]}" > sizes.txt
wc -c "${objects[@]}" rust.a >> sizes.txt
sha256sum "${objects[@]}" rust.a >> sha256.txt
for object in "${objects[@]}"; do
    nm -nS "$object" > "${object%.o}.symbols"
done
for variant in ordinary directed frozen-block stages "${extra[@]}"; do
    objdump -drwC "$variant.o" > "$variant.asm"
done

for layout in a b; do
    if [[ $layout == a ]]; then
        linked=(ordinary.o directed.o trace.o scheduler.o "${extra_objects[@]}" block.o stages.o frozen-block.o rust.a)
    else
        linked=(rust.a frozen-block.o stages.o block.o "${extra_objects[@]}" scheduler.o trace.o directed.o ordinary.o)
    fi
    # Rescan the Rust archive for references from block.o in the reverse layout.
    "$compiler" -O3 -march=native driver.o -Wl,--start-group "${linked[@]}" -Wl,--end-group \
        -ldl -lpthread -lm -o profile
    nm -nS --defined-only profile > "layout-$layout.symbols"
    size profile >> sizes.txt
    taskset -c "$cpu" ./profile > "layout-$layout.csv" 2> "layout-$layout.trace"
    sha256sum "layout-$layout.csv" "layout-$layout.trace" >> sha256.txt
done
