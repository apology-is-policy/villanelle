#!/bin/sh
# From the repository root, sh v2/tests/modules/fieldless.sh path/to/vn2
set -eu
vn=${1:?pass the vn2 binary}
src=$(dirname "$0")
tmp=$(mktemp -d)
trap 'rm -rf "$tmp"' EXIT

# Use the very same calls with the library text in the entry file.
cat "$src/lib/lamps.rails" > "$tmp/local.rails"
sed '1d; s/mail\.//g' "$src/shadow.rails" >> "$tmp/local.rails"

cat > "$tmp/test.c" <<'DRIVER'
#include <inttypes.h>
#include <stdlib.h>
#include <stdio.h>
#include "module.h"

uint8_t vn2_should_cancel_root(uint64_t turn) { (void)turn; return 0; }
uint64_t vn2_pick_turn(uint64_t n) { if (n != 1) abort(); return 0; }

#ifdef FIELDLESS
int main(void) {
    int32_t a = 0;
    uint64_t b = 0;
    if (vn2_call_local() != VN2_LOCAL_VACANT) abort();
    if (vn2_call_imported() != VN2_IMPORTED_VACANT) abort();
    if (vn2_call_lent() != VN2_LENT_LEFT) abort();
    if (vn2_call_selected() != VN2_SELECTED_RIGHT) abort();
    if (vn2_call_own() != VN2_OWN_ON) abort();
    if (vn2_call_bound(1) != VN2_BOUND_ON) abort();
    if (vn2_call_bound(0) != VN2_BOUND_OFF) abort();
    if (vn2_call_limits(&a, &b) != VN2_LIMITS_ENDS ||
        a != INT32_MIN || b != UINT64_MAX) abort();
    puts("8 fieldless and limit results");
    return 0;
}
#else
int main(void) {
    for (uint8_t set = 0; set <= 1; ++set) {
        for (uint8_t direct = 0; direct <= 1; ++direct)
            if (vn2_call_try_parameter(direct, set) !=
                (set ? VN2_TRY_PARAMETER_ON : VN2_TRY_PARAMETER_OFF)) abort();
        if (vn2_call_try_local(set) !=
            (set ? VN2_TRY_LOCAL_ON : VN2_TRY_LOCAL_OFF)) abort();
        if (vn2_call_try_nested(set) !=
            (set ? VN2_TRY_NESTED_ON : VN2_TRY_NESTED_OFF)) abort();
        if (vn2_call_try_looped(set) !=
            (set ? VN2_TRY_LOOPED_ON : VN2_TRY_LOOPED_OFF)) abort();
        if (vn2_call_try_exported(set) !=
            (set ? VN2_TRY_EXPORTED_ON : VN2_TRY_EXPORTED_OFF)) abort();
        if (vn2_call_try_decision(set) !=
            (set ? VN2_TRY_DECISION_ON : VN2_TRY_DECISION_OFF)) abort();
        if (vn2_call_try_unpack(set) !=
            (set ? VN2_TRY_UNPACK_ON : VN2_TRY_UNPACK_OFF)) abort();
        if (vn2_call_try_walk(set) !=
            (set ? VN2_TRY_WALK_ON : VN2_TRY_WALK_OFF)) abort();
        if (vn2_call_try_sensed(set) !=
            (set ? VN2_TRY_SENSED_ON : VN2_TRY_SENSED_OFF)) abort();
    }
    puts("20 field results");
    return 0;
}
#endif
DRIVER

for input in "$src/fieldless.rails" "$src/shadow.rails" "$tmp/local.rails"; do
    flag=
    if [ "$input" = "$src/fieldless.rails" ]; then flag=-DFIELDLESS; fi
    for width in 32 64; do
        "$vn" emit-c "$input" --usize "$width" > "$tmp/module.h"
        "$vn" emit-llvm "$input" --usize "$width" > "$tmp/module.ll"
        for mode in 0 2 san; do
            case "$mode" in
                san) set -- -O1 -fsanitize=address,undefined -fno-sanitize-recover=all -fno-omit-frame-pointer ;;
                *) set -- "-O$mode" ;;
            esac
            clang -std=gnu11 -Wno-override-module $flag "$@" "$tmp/test.c" "$tmp/module.ll" -o "$tmp/run"
            printf '%s %s %s ' "${input##*/}" "$width" "$mode"
            "$tmp/run"
        done
    done
done
