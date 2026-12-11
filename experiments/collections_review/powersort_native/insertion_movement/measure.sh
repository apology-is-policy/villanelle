#!/usr/bin/env bash
# Run from a disposable directory containing the four original, hash-pinned inputs.
set -euo pipefail
study=$(cd "$(dirname "$0")" && pwd)
bench=$(dirname "$study")
replay=$bench/placement_balance
python3 "$study/generate.py" --template
probe=movement
if [[ ${1:-} == --direction || ${1:-} == --single ]]; then
    probe=${1#--}
    shift
    python3 "$study/direction.py"
    if [[ $probe == single ]]; then python3 "$study/single.py"; fi
fi
bash build.sh "$replay"
cpu=$(python3 -c 'import os; print(min(os.sched_getaffinity(0)))')
{ clang --version; rustc -Vv; lscpu; uname -sm; } > environment.txt
if [[ $# == 0 ]]; then set -- a b; fi
for layout in "$@"; do
    taskset -c "$cpu" "./replay-$layout" < schedule.txt > "measure-$layout.csv"
done
python3 check.py timings-x86 measure-a.csv measure-b.csv > summary.csv
flags=(--edition 2024 -D warnings -C opt-level=3 -C target-cpu=native -C panic=abort)
link=(-Wl,--wrap=malloc,--wrap=calloc,--wrap=realloc,--wrap=free,--wrap=aligned_alloc,--wrap=posix_memalign)
for mode in original candidate; do
    (
        cd "$mode"
        rustc "${flags[@]}" --crate-type staticlib --cfg traffic counts.rs -o counted.a
        clang -O3 -march=native -Wno-override-module -c counts.ll -o counted.o
        clang -O3 -march=native -std=c11 -Wall -Wextra -Werror -I.. -DCOUNTS ../counts_driver.c counted.o counted.a "${link[@]}" -ldl -lpthread -lm -o counted
        ./counted > counts.csv
        clang -O2 -g -Wno-override-module -fsanitize=address -c asan.ll -o asan.o
        clang -O2 -g -DQUICK -fsanitize=address,undefined -fno-sanitize-recover=all -std=c11 -I.. "$bench/driver.c" asan.o ../rust.a -ldl -lpthread -lm -o sanity
        ASAN_OPTIONS=detect_leaks=1 ./sanity > sanitizer.csv
        ASAN_OPTIONS=detect_leaks=1 ./sanity 4096 3 0 0 >> sanitizer.csv
        ASAN_OPTIONS=detect_leaks=1 ./sanity 4096 4 1 0 >> sanitizer.csv
    )
done
for obj in ordinary early limited; do objdump -dr "$obj.o" > "$obj.asm"; size -A "$obj.o"; done > sections.txt
python3 "$study/phase.py"
python3 "$study/verify.py" "$probe"
sha256sum ordinary.ll early.ll limited.ll block.ll module.h block.rs replay-a replay-b schedule.txt measure-a.csv measure-b.csv original/counts.csv candidate/counts.csv > sha256.txt
