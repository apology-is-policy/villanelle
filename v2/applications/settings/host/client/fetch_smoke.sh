#!/usr/bin/env bash
# Link the unchanged retry program to the settings GET transport.
set -euo pipefail
host=$(cd "$(dirname "$0")" && pwd)
loopback="$host/../loopback"
paper="$host/../../../../../docs/v2/corpus/programs/retry_client.txt"
vn2=$1
server=$2
bits=$(getconf LONG_BIT)
cc=${CC:-clang}
tmp=$(mktemp -d)
trap 'rm -rf "$tmp"' EXIT
"$vn2" check "$paper" --certificates > "$tmp/fetch.cert"
"$vn2" validate "$tmp/fetch.cert"
"$vn2" emit-c "$paper" --usize "$bits" > "$tmp/client.h"
"$vn2" emit-llvm "$paper" --usize "$bits" > "$tmp/fetch.ll"
rust=(--locked --manifest-path "$loopback/Cargo.toml" --features client --target-dir "$tmp/target")
cargo fmt --manifest-path "$loopback/Cargo.toml" --check
cargo clippy "${rust[@]}" --all-targets -- -D warnings
cargo test "${rust[@]}" --lib
cargo build "${rust[@]}" --release
flags=()
if [[ ${SANITIZE:-0} == 1 ]]; then
    flags+=(-g -fsanitize=address -fno-omit-frame-pointer)
    sed '/^define /s/ {$/ sanitize_address {/' "$tmp/fetch.ll" > "$tmp/checked.ll"
    mv "$tmp/checked.ll" "$tmp/fetch.ll"
fi
libs=(-lpthread -lm)
if [[ $(uname -s) == Linux ]]; then libs+=(-ldl -lrt -lutil -Wl,--gc-sections); else libs+=(-Wl,-dead_strip); fi
for opt in 0 2; do
    cflags=("-O$opt" "${flags[@]}" -std=c11 -Wall -Wextra -Werror -I "$tmp")
    "$cc" "-O$opt" "${flags[@]}" -c "$tmp/fetch.ll" -o "$tmp/fetch.o"
    "$cc" "${cflags[@]}" -Dvn2_start_sleep=observed_start_sleep \
        -Dvn2_complete_connect=observed_complete_connect -Dvn2_complete_close=observed_complete_close \
        -c "$host/adapter.c" -o "$tmp/adapter.o"
    "$cc" "${cflags[@]}" "$host/exchange.c" "$host/fetch_settings.c" "$loopback/signals.c" \
        "$tmp/fetch.o" "$tmp/adapter.o" "$tmp/target/release/libvillanelle_loopback_host.a" \
        "${libs[@]}" -o "$tmp/client"
    python3 "$host/test_fetch_settings.py" "$server" "$tmp/client"
done
