#!/bin/sh
# Compare the compiled planner with the files created by the original server.
set -eu
if [ "$#" -ne 2 ]; then
    echo "usage: $0 VN2 UPSTREAM" >&2
    exit 2
fi
src=$(cd "$(dirname "$0")" && pwd)
fixture="$src/../../../tests/beanstalkd/log_preallocate.rails"
work=$(mktemp -d "${TMPDIR:-/tmp}/vn2-log-reserve.XXXXXXXX")
trap 'rm -rf "$work"' EXIT
for width in 32 64; do
    "$1" emit-c "$fixture" --usize "$width" > "$work/module.h"
    "$1" emit-llvm "$fixture" --usize "$width" > "$work/module.ll"
    for level in 0 2 san; do
        flags="-O$level"
        if [ "$level" = san ]; then
            flags="-O1 -fsanitize=address,undefined -fno-sanitize-recover=all -fno-omit-frame-pointer"
        fi
        "${CLANG:-clang}" -std=gnu11 -Wall -Wextra -Werror -Wno-override-module $flags \
            -I"$work" "$src/log_preallocate.c" "$work/module.ll" -o "$work/read-$width-$level"
    done
done
rustc --edition 2024 -D warnings "$src/log_reserve.rs" -o "$work/verify"
TMPDIR=$work "$work/verify" "$2" "$work"/read-??-? "$work"/read-??-san
