#!/usr/bin/env bash
# A native-width consumer of the public Rails transport.
set -euo pipefail
host=$(cd "$(dirname "$0")" && pwd)
source="$host/../../loopback_http.rails"
vn2=${1:-vn2}
cc=${CC:-clang}
bits=$(getconf LONG_BIT)
tmp=$(mktemp -d)
trap 'rm -rf "$tmp"' EXIT

"$vn2" format "$source" "$host/ownership.rails" "$host/accept_smoke.rails" "$host/receive_cases.rails" "$host/delivery_cases.rails" "$host/emergency_cases.rails" "$host/stopped.rails" --check
"$vn2" test "$host/ownership.rails" "$host/accept_smoke.rails" "$host/receive_cases.rails" "$host/delivery_cases.rails" "$host/emergency_cases.rails" "$host/stopped.rails"
"$vn2" check "$source" "$host/accept_smoke.rails" "$host/receive_cases.rails" "$host/delivery_cases.rails" "$host/emergency_cases.rails" "$host/stopped.rails" --certificates > "$tmp/certificates"
"$vn2" validate "$tmp/certificates"
# The refusal and the stuck run name the second consumption of the same handle.
mkdir -p "$tmp/host/loopback"
cp "$source" "$tmp/loopback_http.rails"
sed '/^│ loopback.release(▾listener)$/p' "$host/ownership.rails" > "$tmp/host/loopback/repeated.rails"
if "$vn2" test "$tmp/host/loopback/repeated.rails" > "$tmp/repeated.log"; then exit 1; fi
grep -F '[O2]' "$tmp/repeated.log"
grep -F 'stuck X2 E-Var' "$tmp/repeated.log"
cargo fmt --manifest-path "$host/Cargo.toml" --check
cargo clippy --locked --manifest-path "$host/Cargo.toml" --target-dir "$tmp/target" --all-targets -- -D warnings
cargo build --locked --release --manifest-path "$host/Cargo.toml" --target-dir "$tmp/target"
libs=(-lpthread -lm)
if [[ $(uname -s) == Linux ]]; then libs+=(-ldl -lrt -lutil); fi
flags=()
if [[ ${SANITIZE:-0} == 1 ]]; then
    flags+=(-g -fsanitize=address -fno-omit-frame-pointer)
fi
native() {
    local module=$1 driver=$2
    shift 2
    "$vn2" emit-c "$module" --usize "$bits" > "$tmp/loopback.h"
    "$vn2" emit-llvm "$module" --usize "$bits" > "$tmp/loopback.ll"
    if [[ ${SANITIZE:-0} == 1 ]]; then
        sed '/^define /s/ {$/ sanitize_address {/' "$tmp/loopback.ll" > "$tmp/checked.ll"
        mv "$tmp/checked.ll" "$tmp/loopback.ll"
    fi
    for opt in 0 2; do
        "$cc" "-O$opt" "${flags[@]}" -c "$tmp/loopback.ll" -o "$tmp/loopback.o"
        "$cc" "-O$opt" "${flags[@]}" -std=c11 -Wall -Wextra -Werror -I "$tmp" "$host/adapter.c" \
            "$host/signals.c" "$@" "$driver" "$tmp/loopback.o" "$tmp/target/release/libvillanelle_loopback_host.a" \
            "${libs[@]}" -o "$tmp/consumer"
        "$tmp/consumer"
    done
}
transport=("$host/wait.c" "$host/delivery.c" "$host/receive.c")
native "$source" "$host/smoke.c" "${transport[@]}"
native "$host/accept_smoke.rails" "$host/accept_smoke.c" "${transport[@]}"
native "$source" "$host/receive_smoke.c" "${transport[@]}"
native "$source" "$host/delivery_smoke.c" "${transport[@]}"
native "$host/emergency_cases.rails" "$host/emergency_smoke.c" "${transport[@]}"
native "$host/stopped.rails" "$host/stopped.c" "$host/receive.c"
native "$host/accept_smoke.rails" "$host/signal_smoke.c" "$host/receive.c" "$host/delivery.c"
