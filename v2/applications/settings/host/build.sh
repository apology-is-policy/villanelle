#!/usr/bin/env bash
# Build the native CLI, or its storage-level smoke, at the current machine width.
set -euo pipefail
host=$(cd "$(dirname "$0")" && pwd)
module="$host/../main.rails"
driver="$host/launcher.c"
case ${1:-} in
    --entry-source)
        [[ $# == 4 ]] || { echo 'usage: build.sh --entry-source MAIN.rails VN2 OUTPUT' >&2; exit 2; }
        module=$2
        shift 2
        ;;
    --storage-smoke) module="$host/smoke.rails"; driver="$host/smoke.c"; shift ;;
    --http-smoke) module="$host/../http.rails"; driver="$host/http_smoke.c"; shift ;;
esac
if [[ $# != 2 ]]; then
    echo 'usage: build.sh [--storage-smoke|--http-smoke|--entry-source MAIN.rails] VN2 OUTPUT' >&2
    exit 2
fi
vn2=$1
output=$2
cc=${CC:-clang}
bits=$(getconf LONG_BIT)
tmp=$(mktemp -d)
trap 'rm -rf "$tmp"' EXIT

"$vn2" format "$module" --check
"$vn2" emit-c "$module" --usize "$bits" > "$tmp/settings.h"
"$vn2" emit-llvm "$module" --usize "$bits" > "$tmp/storage.ll"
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
"$cc" "${flags[@]}" -std=c11 -Wall -Wextra -Werror -I "$tmp" "$host/adapter.c" "$driver" \
    "$tmp/storage.o" "$tmp/target/release/libvillanelle_settings_host.a" "${libs[@]}" -o "$output"
