#!/bin/sh
# Compile the complete reader for both index widths, then compare the
# recovered state with the pinned writer on its own files.
set -eu
if [ "$#" -ne 2 ] && [ "$#" -ne 3 ]; then
    echo "usage: $0 VN2 UPSTREAM [V1.4.6]" >&2
    exit 2
fi
src=$(cd "$(dirname "$0")" && pwd)
host="$src/../host"
fixture="$src/../../../tests/beanstalkd/log_restart.rails"
work=$(mktemp -d "${TMPDIR:-/tmp}/vn2-log-tubes.XXXXXXXX")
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
            -I"$work" -I"$host" "$src/log_tubes.c" "$work/module.ll" \
            "$host/directory.c" "$host/scan.c" -o "$work/read-$width-$level"
    done
done
rustc --edition 2024 -D warnings "$src/log_tubes.rs" -o "$work/verify"
TMPDIR=$work "$work/verify" "$2" "$work"/read-??-? "$work"/read-??-san
if [ "$#" -eq 3 ]; then
    TMPDIR=$work "$work/verify" "$2" --legacy "$3" "$work"/read-??-? "$work"/read-??-san
fi
