#!/usr/bin/env bash
# Build the real storage module with a native host and run it in a fresh directory.
set -euo pipefail
host=$(cd "$(dirname "$0")" && pwd)
vn2=${1:-vn2}
cc=${CC:-clang}
bits=$(getconf LONG_BIT)
tmp=$(mktemp -d)
trap 'rm -rf "$tmp"' EXIT

"$vn2" format "$host/smoke.rails" --check
"$vn2" emit-c "$host/smoke.rails" --usize "$bits" > "$tmp/settings.h"
"$vn2" emit-llvm "$host/smoke.rails" --usize "$bits" > "$tmp/storage.ll"
flags=(-O2)
case ${SANITIZE:-0} in
    0) ;;
    1)
        flags+=(-g -fsanitize=address -fno-omit-frame-pointer)
        sed '/^define /s/ {$/ sanitize_address {/' "$tmp/storage.ll" > "$tmp/asan.ll"
        mv "$tmp/asan.ll" "$tmp/storage.ll"
        ;;
    *) echo 'SANITIZE must be 0 or 1' >&2; exit 2 ;;
esac
cargo build --manifest-path "$host/Cargo.toml" --locked --release --target-dir "$tmp/target"
libs=(-lpthread -lm)
if [[ $(uname -s) == Linux ]]; then libs+=(-ldl -lrt -lutil); fi
"$cc" "${flags[@]}" -c "$tmp/storage.ll" -o "$tmp/storage.o"
"$cc" "${flags[@]}" -std=c11 -Wall -Wextra -Werror -I "$tmp" "$host/adapter.c" "$host/smoke.c" \
    "$tmp/storage.o" "$tmp/target/release/libvillanelle_settings_host.a" "${libs[@]}" -o "$tmp/smoke"
mkdir "$tmp/data"
(cd "$tmp/data" && "$tmp/smoke")
