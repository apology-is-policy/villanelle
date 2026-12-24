#!/bin/sh
set -eu
if [ "$#" -ne 2 ]; then
    echo "usage: $0 VN2 OUTPUT" >&2
    exit 2
fi
compiler=$1
output=$2
host=$(CDPATH= cd -- "$(dirname -- "$0")" && pwd)
source_file=$host/../server.rails
build=$(mktemp -d "${TMPDIR:-/tmp}/vn2-queue.XXXXXXXX")
trap 'rm -rf "$build"' EXIT
"$compiler" format "$source_file" --check
"$compiler" check "$source_file"
"$compiler" emit-c "$source_file" > "$build/module.h"
"$compiler" emit-llvm "$source_file" > "$build/module.ll"
clang -std=gnu11 -Wall -Wextra -Werror -Wno-override-module -O2 -pthread \
    -I "$build" "$build/module.ll" "$host/../../settings/host/loopback/signals.c" \
    "$host/main.c" "$host/connection.c" "$host/listener.c" "$host/incoming.c" \
    "$host/read.c" "$host/write.c" "$host/events.c" "$host/wait.c" "$host/clock.c" "$host/process.c" "$host/drain.c" "$host/alarm.c" "$host/hangup.c" "$host/heap.c" \
    "$host/directory.c" "$host/writer.c" "$host/append.c" "$host/sync.c" \
    "$host/scan.c" "$host/segment.c" "$host/retire.c" \
    -o "$output"
