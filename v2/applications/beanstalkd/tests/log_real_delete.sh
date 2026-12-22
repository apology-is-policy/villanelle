#!/bin/sh
# Check a deletion after a restart with the pinned server.
set -eu
if [ "$#" -ne 2 ]; then
    echo "usage: $0 VN2 UPSTREAM" >&2
    exit 2
fi
src=$(cd "$(dirname "$0")" && pwd)
host="$src/../host"
fixture="$src/../../../tests/beanstalkd"
work=$(mktemp -d "${TMPDIR:-/tmp}/vn2-first-delete.XXXXXXXX")
trap 'rm -rf "$work"' EXIT
rustc --edition 2024 -D warnings "$src/log_real_delete.rs" -o "$work/verify"
for width in 32 64; do
    "$1" emit-c "$fixture/log_real_delete.rails" --usize "$width" > "$work/module.h"
    "$1" emit-llvm "$fixture/log_real_delete.rails" --usize "$width" > "$work/module.ll"
    for level in 0 2 san; do
        flags="-O$level"
        if [ "$level" = san ]; then
            flags="-O1 -fsanitize=address,undefined -fno-sanitize-recover=all -fno-omit-frame-pointer"
        fi
        "${CLANG:-clang}" -std=gnu11 -Wall -Wextra -Werror -Wno-override-module $flags \
            -I"$work" -I"$host" -I"$fixture/host" "$src/log_real_delete.c" "$work/module.ll" \
            "$host/directory.c" "$host/writer.c" "$host/scan.c" "$host/segment.c" \
            "$host/clock.c" -o "$work/write-$width-$level"
    done
done
"$work/verify" "$2" "$work" "$work"/write-??-? "$work"/write-??-san
