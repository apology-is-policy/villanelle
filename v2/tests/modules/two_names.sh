#!/bin/sh
# From the repository root, sh v2/tests/modules/two_names.sh path/to/vn2
set -eu
vn=${1:?pass the vn2 binary}
src=$(dirname "$0")
tmp=$(mktemp -d)
trap 'rm -rf "$tmp"' EXIT

cat "$src/lib/declarations.rails" > "$tmp/local.rails"
sed '1d; s/mail\.//g' "$src/two_names.rails" >> "$tmp/local.rails"

cat > "$tmp/test.c" <<'DRIVER'
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include "module.h"

uint8_t vn2_should_cancel_root(uint64_t turn) { (void)turn; return 0; }
uint64_t vn2_pick_turn(uint64_t n) { if (n != 1) abort(); return 0; }

int main(void) {
    const uint32_t values[] = {0, 7, UINT32_C(2147483648), UINT32_MAX};
    for (size_t i = 0; i < sizeof values / sizeof values[0]; ++i) {
        uint32_t n = values[i], result = ~n;
        if (vn2_call_parcel_number(n, &result) != VN2_PARCEL_NUMBER_ANSWER ||
            result != n) abort();
        if (vn2_call_delivery(n, 0, &result) != VN2_DELIVERY_ANSWER ||
            result != 33) abort();
        if (vn2_call_delivery(n, 1, &result) != VN2_DELIVERY_ANSWER ||
            result != n) abort();
    }
    puts("12 results from two pairs of templates");
    return 0;
}
DRIVER

for input in "$src/two_names.rails" "$tmp/local.rails"; do
    "$vn" test "$input"
    "$vn" check "$input"
    for width in 32 64; do
        "$vn" emit-c "$input" --usize "$width" > "$tmp/module.h"
        "$vn" emit-llvm "$input" --usize "$width" > "$tmp/module.ll"
        for mode in 0 2 san; do
            case "$mode" in
                san) set -- -O1 -fsanitize=address,undefined -fno-sanitize-recover=all -fno-omit-frame-pointer ;;
                *) set -- "-O$mode" ;;
            esac
            clang -std=gnu11 -Wno-override-module "$@" "$tmp/test.c" "$tmp/module.ll" -o "$tmp/run"
            printf '%s %s %s ' "${input##*/}" "$width" "$mode"
            "$tmp/run"
        done
    done
done
