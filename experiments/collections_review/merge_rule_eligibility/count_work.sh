#!/usr/bin/env bash
set -euo pipefail
study=$(cd "$(dirname "$0")" && pwd)
bench=$1
compiler=${CLANG:-clang}
python3 "$study/count_work.py" "$bench"
cp profile-64.h module.h
rustc --edition 2024 -D warnings -C opt-level=3 -C target-cpu=native -C panic=abort \
    --cfg traffic --crate-name sort_counted --crate-type staticlib counted.rs -o counted.a
for mode in original copy split; do
    "$compiler" -O3 -march=native -Wno-override-module -c "count-$mode.ll" -o "$mode.raw.o"
    if [[ $mode == original ]]; then
        cp original.raw.o original.o
    else
        nm --extern-only --defined-only --format=posix "$mode.raw.o" |
            awk -v mode="$mode" '{print $1, mode "_" $1}' > symbols.lst
        objcopy --redefine-syms=symbols.lst "$mode.raw.o" "$mode.o"
    fi
done
"$compiler" -DCOUNTS -std=c11 -O3 -march=native -Wall -Wextra -Werror -I. count_driver.c \
    original.o copy.o split.o counted.a -Wl,--wrap=malloc,--wrap=calloc,--wrap=realloc,--wrap=free,--wrap=aligned_alloc,--wrap=posix_memalign -lpthread -ldl -lm -o counted
./counted > counts.csv
python3 "$study/count_work.py" --validate > counted-summary.txt
sha256sum counts.csv counted.rs count_driver.c count-*.ll >> counted.sha256
