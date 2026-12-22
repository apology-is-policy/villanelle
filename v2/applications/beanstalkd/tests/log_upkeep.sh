#!/bin/sh
# Compare the files of a running server with those of the pinned server.
set -eu
if [ "$#" -lt 2 ] || [ "$#" -gt 3 ]; then
    echo "usage: $0 VN2 UPSTREAM [RUNS]" >&2
    exit 2
fi
src=$(CDPATH= cd -- "$(dirname -- "$0")" && pwd)
work=$(mktemp -d "${TMPDIR:-/tmp}/vn2-upkeep.XXXXXXXX")
trap 'rm -rf "$work"' EXIT
sh "$src/../host/build.sh" "$1" "$work/queue"
rustc --edition 2024 -D warnings -O "$src/log_upkeep.rs" -o "$work/compare"
"$work/compare" "$work/queue" "$2" "$work" ${3:+"$3"}
