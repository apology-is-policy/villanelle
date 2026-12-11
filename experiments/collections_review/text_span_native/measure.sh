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
clang -std=c11 -O3 -march=native -Wall -Wextra -Werror -I"$out" "$probe/driver.c" \
    "$out/module.o" "$out/matched.o" -Wl,--wrap=malloc,--wrap=realloc,--wrap=free -o "$out/probe"
"$out/probe" > "$out/raw.csv"
objdump -dr "$out/probe" > "$out/disassembly.txt"
