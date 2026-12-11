#!/usr/bin/env bash
# Run the settings client's opt-in connection and timer adapters.
set -euo pipefail
host=$(cd "$(dirname "$0")" && pwd)
loopback="$host/../loopback"
vn2=${1:-vn2}
cc=${CC:-clang}
bits=$(getconf LONG_BIT)
tmp=$(mktemp -d)
trap 'rm -rf "$tmp"' EXIT
source="$host/operations.rails"
"$vn2" format "$source" --check
"$vn2" test "$source"
"$vn2" check "$source" --certificates > "$tmp/lifecycle.cert"
"$vn2" validate "$tmp/lifecycle.cert"
"$vn2" emit-c "$source" --usize "$bits" > "$tmp/client.h"
"$vn2" emit-llvm "$source" --usize "$bits" > "$tmp/client.ll"
# The consumer must implement the exact extern request slots of the paper client.
paper="$host/../../../../../docs/v2/corpus/programs/retry_client.txt"
"$vn2" emit-c "$paper" --usize "$bits" > "$tmp/paper.h"
for op in connect close sleep; do
    for header in paper client; do
        sed -n "/^struct vn2_wait_${op} {/,/^int32_t vn2_complete_${op}(/p" \
            "$tmp/$header.h" > "$tmp/$header.$op"
        test -s "$tmp/$header.$op"
    done
    diff -u "$tmp/paper.$op" "$tmp/client.$op"
done
cargo fmt --manifest-path "$loopback/Cargo.toml" --check
cargo_opts=(--locked --manifest-path "$loopback/Cargo.toml" --features client --target-dir "$tmp/target")
cargo clippy "${cargo_opts[@]}" --all-targets -- -D warnings
cargo build "${cargo_opts[@]}" --release
flags=(-g)
if [[ ${SANITIZE:-0} == 1 ]]; then
    flags+=(-fsanitize=address -fno-omit-frame-pointer)
    sed '/^define /s/ {$/ sanitize_address {/' "$tmp/client.ll" > "$tmp/asan.ll"
    mv "$tmp/asan.ll" "$tmp/client.ll"
fi
libs=(-lpthread -lm)
if [[ $(uname -s) == Linux ]]; then libs+=(-ldl -lrt -lutil -Wl,--gc-sections); else libs+=(-Wl,-dead_strip); fi
for opt in 0 2; do
    "$cc" "-O$opt" "${flags[@]}" -c "$tmp/client.ll" -o "$tmp/lifecycle.o"
    "$cc" "-O$opt" "${flags[@]}" -std=c11 -Wall -Wextra -Werror -I "$tmp" \
        -Dsettings_client_open_socket=settings_client_open_socket_real \
        -c "$host/adapter.c" -o "$tmp/adapter.o"
    "$cc" "-O$opt" "${flags[@]}" -std=c11 -Wall -Wextra -Werror -I "$tmp" "$tmp/adapter.o" \
        "$loopback/signals.c" "$host/lifecycle.c" "$tmp/lifecycle.o" \
        "$tmp/target/release/libvillanelle_loopback_host.a" "${libs[@]}" -o "$tmp/consumer"
    "$tmp/consumer"
done
