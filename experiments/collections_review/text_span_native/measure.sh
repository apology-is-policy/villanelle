#!/usr/bin/env bash
set -euo pipefail
probe=$(cd "$(dirname "$0")" && pwd)
repo=$(git -C "$probe" rev-parse --show-toplevel)
vn2=${1:?pass the vn2 binary}
out=${2:?pass a results directory}
mkdir -p "$out"
out=$(cd "$out" && pwd)
cd "$repo"
{
    git rev-parse HEAD
    clang --version
    rustc -vV
    lscpu | grep -E '^(Architecture|Model name):'
    uname -srm
} > "$out/environment.txt"
src=v2/tests/backend_text_views/ranges.rails
"$vn2" check "$src" > "$out/check.txt"
"$vn2" emit-llvm "$src" --usize 64 > "$out/module.ll"
"$vn2" emit-c "$src" --usize 64 > "$out/module.h"
rustc --edition 2024 --crate-type=lib --emit=obj -C opt-level=3 -C panic=abort -C target-cpu=native \
    "$probe/matched.rs" -o "$out/matched.o"
clang -O3 -march=native -Wno-override-module -c "$out/module.ll" -o "$out/module.o"
options=()
objects=("$out/module.o" "$out/matched.o")
if [[ -n ${3:-} ]]; then
    clang -O3 -march=native -Wno-override-module -c "$3" -o "$out/prior.o"
    nm -g --defined-only "$out/prior.o" | awk 'NF == 3 { print $3, "previous_" $3 }' > "$out/renames.txt"
    objcopy --redefine-syms="$out/renames.txt" "$out/prior.o" "$out/previous.o"
    options+=(-DCOMPARE_PREVIOUS)
    objects+=("$out/previous.o")
fi
run_probe() {
    local target=$1
    shift
    mkdir -p "$target"
    clang -std=c11 -O3 -march=native -Wall -Wextra -Werror -I"$out" "${options[@]}" "$probe/driver.c" \
        "$@" -Wl,--wrap=malloc,--wrap=realloc,--wrap=free -o "$target/probe"
    "$target/probe" > "$target/raw.csv"
    objdump -dr "$target/probe" > "$target/disassembly.txt"
}
run_probe "$out" "${objects[@]}"
if [[ -n ${3:-} ]]; then
    run_probe "$out/previous_first" "$out/previous.o" "$out/matched.o" "$out/module.o"
fi
