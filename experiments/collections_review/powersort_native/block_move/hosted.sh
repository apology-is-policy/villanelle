#!/usr/bin/env bash
# Time and count the public stable sort as this checkout compiles it against
# the same program as two earlier commits compiled it, and against Rust with
# the same insertion. Linux only (taskset, objcopy). Usage, from any directory:
#   hosted.sh PUBLISHED_COMMIT BLOCK_MOVE_COMMIT
# `published` is the library that inserts by exchanges; `block_move` is the
# library of this checkout under the compiler before this checkout's.
# The results are written to $OUT (default: out/ beside this script).
set -euo pipefail
here=$(cd "$(dirname "$0")" && pwd)
root=$(cd "$here/../../../.." && pwd)
published_commit=$1
block_move_commit=$2
out=${OUT:-$here/out}
mkdir -p "$out"
cd "$out"
study=experiments/collections_review/powersort_native/block_move
earlier=(block_move published)

git -C "$root" worktree add --detach "$out/published" "$published_commit"
git -C "$root" worktree add --detach "$out/block_move" "$block_move_commit"
# One target directory for each copy of the crate: a shared one would reuse a build.
cargo build --release --locked --manifest-path "$root/v2/Cargo.toml" --bin vn2 --target-dir "$out/target-current"
current=$out/target-current/release/vn2
for which in "${earlier[@]}"; do
    cargo build --release --locked --manifest-path "$out/$which/v2/Cargo.toml" --bin vn2 \
        --target-dir "$out/target-$which"
    mkdir -p "$out/$which/$study"
    cp "$here/consumer.rails" "$out/$which/$study/consumer.rails"
done
{
    rustc -Vv
    clang --version
    lscpu
    uname -sm
    echo "current $(git -C "$root" rev-parse HEAD)"
    echo "block_move $block_move_commit"
    echo "published $published_commit"
} > environment.txt

"$current" test "$here/consumer.rails" | tee oracle.txt
"$current" check "$here/consumer.rails" --certificates > certificates.txt
"$current" validate certificates.txt | tee validate.txt
"$current" emit-c "$here/consumer.rails" > module.h
"$current" emit-llvm "$here/consumer.rails" > current.ll
python3 "$here/instrument.py" current.ll current.counts.ll asan.ll | tee instrumented.txt
for which in "${earlier[@]}"; do
    compiler=$out/target-$which/release/vn2
    "$compiler" test "$out/$which/$study/consumer.rails" | tee "$which-oracle.txt"
    "$compiler" emit-c "$out/$which/$study/consumer.rails" > "$which.h"
    "$compiler" emit-llvm "$out/$which/$study/consumer.rails" > "$which.ll"
    cmp module.h "$which.h"
    python3 "$here/instrument.py" "$which.ll" "$which.counts.ll" | tee -a instrumented.txt
done
python3 "$here/block.py" "$here/rust.rs" block.rs
sha256sum current.ll block_move.ll published.ll block.rs "$here/rust.rs" "$here/driver.c" > sha256.txt

wrap=-Wl,--wrap=malloc,--wrap=calloc,--wrap=realloc,--wrap=free,--wrap=aligned_alloc,--wrap=posix_memalign
for mode in time counts; do
    rustflags=()
    suffix=
    if [ "$mode" = counts ]; then
        rustflags=(--cfg traffic)
        suffix=.counts
    fi
    rustc --edition 2024 -D warnings -C opt-level=3 -C target-cpu=native -C panic=abort \
        --crate-type staticlib "${rustflags[@]}" "$here/rust.rs" -o "$mode-rust.a"
    rustc --edition 2024 -D warnings -C opt-level=3 -C target-cpu=native -C panic=abort \
        --crate-name rust_scan --crate-type lib --emit=obj "${rustflags[@]}" block.rs -o "$mode-scan.o"
    objcopy --redefine-sym=rust_powersort=scan_powersort --redefine-sym=rust_standard=scan_standard \
        "$mode-scan.o" "$mode-scan.link.o"
    clang -O3 -march=native -Wno-override-module -c "current$suffix.ll" -o "$mode-current.o"
    for which in "${earlier[@]}"; do
        clang -O3 -march=native -Wno-override-module -c "$which$suffix.ll" -o "$mode-$which.o"
        nm -g --defined-only "$mode-$which.o" |
            awk -v prefix="$which" '{print $NF" "prefix"_"$NF}' > symbols
        objcopy --redefine-syms=symbols "$mode-$which.o" "$mode-$which.link.o"
    done
done
for which in current "${earlier[@]}"; do
    objdump -drwC "time-$which.o" > "$which.asm"
done

cpu=$(python3 -c 'import os; print(min(os.sched_getaffinity(0)))')
for order in current_first published_first; do
    if [ "$order" = current_first ]; then
        objects=(time-current.o time-block_move.link.o time-published.link.o time-scan.link.o)
    else
        objects=(time-published.link.o time-block_move.link.o time-scan.link.o time-current.o)
    fi
    clang -DLAYOUT -std=c11 -O3 -march=native -Wall -Wextra -I. "$here/driver.c" \
        "${objects[@]}" time-rust.a -ldl -lpthread -lm -o "compare-$order"
    nm -n "compare-$order" |
        grep -E ' ((block_move_|published_)?vn2_call_arrange|rust_powersort|rust_standard|scan_powersort)$' \
            > "$order-addresses.txt"
    # Once with an allocator that keeps its pages, which the ratios are taken
    # from, and once with the allocator as it comes.
    STEADY=1 taskset -c "$cpu" "./compare-$order" > "$order.csv"
    taskset -c "$cpu" "./compare-$order" > "$order-default.csv"
done
clang -DLAYOUT -DCOUNTS -std=c11 -O3 -march=native -Wall -Wextra -I. "$here/driver.c" \
    counts-current.o counts-block_move.link.o counts-published.link.o counts-scan.link.o \
    counts-rust.a "$wrap" -ldl -lpthread -lm -o counts.exe
./counts.exe > counts.csv
python3 "$here/check.py" "$out" | tee checked.txt

clang -O2 -g -Wno-override-module -fsanitize=address -c asan.ll -o asan.o
nm -u asan.o > asan-symbols.txt
grep -E '__asan_report_(load|store)' asan-symbols.txt > /dev/null
clang -DLAYOUT -DQUICK -O2 -g -fsanitize=address,undefined -fno-sanitize-recover=all -std=c11 -I. \
    "$here/driver.c" asan.o time-block_move.link.o time-published.link.o time-scan.link.o \
    time-rust.a -ldl -lpthread -lm -o sanity
ASAN_OPTIONS=detect_leaks=1 ./sanity > sanitizer.csv
for which in "${earlier[@]}"; do
    git -C "$root" worktree remove --force "$out/$which"
done
