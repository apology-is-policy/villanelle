#!/usr/bin/env bash
set -euo pipefail
# Simulated retired instructions are collected only during the named public
# sort. Compile both languages for AVX2, which Callgrind can execute.
valgrind --version > profile-environment.txt
clang -O3 -march=x86-64-v3 -g -Wno-override-module -c module.ll -o profile.o
rustc --edition 2024 -D warnings -C opt-level=3 -C target-cpu=x86-64-v3 -C panic=abort -g --crate-type staticlib rust.rs -o profile.a
clang -O3 -march=x86-64-v3 -std=c11 -g -DQUICK driver.c profile.o profile.a -lpthread -ldl -lm -o profile.exe
for group in 32:3:1 257:4:0 4096:0:0 4096:3:0; do
    IFS=: read -r n pattern down <<< "$group"
    for method in 0 1 2; do
        names=(vn2_call_arrange rust_powersort rust_standard)
        tag="$n-$pattern-$down-$method"
        valgrind --tool=callgrind --collect-atstart=no --toggle-collect="${names[$method]}" --callgrind-out-file="callgrind.$tag" ./profile.exe "$n" "$pattern" "$down" "$method" > "profile-$tag.txt" 2>&1
        callgrind_annotate --auto=no --inclusive=no --threshold=99 "callgrind.$tag" > "attribution-$tag.txt"
        grep -E '^summary:' "callgrind.$tag" | tee -a profile-totals.txt
    done
done
