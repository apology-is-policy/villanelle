#!/usr/bin/env bash
# Time the library's stable sort at the four places modulo 64 bytes that a
# linker can give it: as it is, with loops aligned to 32 and to 64 bytes, and
# the matched Rust sort. Linux on x86-64 only. Usage: hosted.sh OUT
set -euo pipefail
here=$(cd "$(dirname "$0")" && pwd)
root=$(cd "$here/../../../.." && pwd)
study=$here/../block_move
out=$1
mkdir -p "$out"
cd "$out"
cargo build --release --locked --manifest-path "$root/v2/Cargo.toml" --bin vn2 --target-dir "$out/target"
vn2=$out/target/release/vn2
"$vn2" test "$study/consumer.rails"
"$vn2" emit-c "$study/consumer.rails" > module.h
"$vn2" emit-llvm "$study/consumer.rails" > module.ll
python3 "$study/block.py" "$study/rust.rs" block.rs
sha256sum module.ll
clang --version | head -1
grep -m1 'model name' /proc/cpuinfo
build() { clang -O3 -march=native -Wno-override-module "$@"; }
build -c module.ll -o plain.o
build -falign-loops=32 -c module.ll -o loops32.o
build -falign-loops=64 -c module.ll -o loops64.o
for pair in loops32:block_move loops64:published; do
    file=${pair%%:*} prefix=${pair##*:}
    nm -g --defined-only "$file.o" | awk -v p="$prefix" '{print $NF" "p"_"$NF}' > symbols
    objcopy --redefine-syms=symbols "$file.o" "$file.link.o"
done
cp plain.o plain.link.o
rust() { rustc --edition 2024 -D warnings -C opt-level=3 -C target-cpu=native -C panic=abort "$@"; }
rust --crate-type staticlib "$study/rust.rs" -o rust.a
rust --crate-name rust_scan --crate-type lib --emit=obj block.rs -o scan.o
objcopy --redefine-sym=rust_powersort=scan_powersort --redefine-sym=rust_standard=scan_standard scan.o scan.link.o
size plain.o loops32.o loops64.o
for o in plain loops32 loops64 scan; do objdump -drwC "$o.o" > "$o.asm"; done
cpu=$(python3 -c 'import os; print(min(os.sched_getaffinity(0)))')
for shift in 0 16 32 48; do
    # Behind this object the next one begins at SHIFT modulo 64.
    printf '.text\n.balign 64\n.skip %d\n.section .note.GNU-stack,"",@progbits\n' "$shift" | clang -c -x assembler - -o "pad.o"
    clang -DLAYOUT -std=c11 -O3 -march=native -Wall -Wextra -I. "$study/driver.c" \
        pad.o plain.link.o pad.o loops32.link.o pad.o loops64.link.o pad.o scan.link.o rust.a \
        -ldl -lpthread -lm -o "compare-$shift"
    nm -n "compare-$shift" | grep -E ' ((block_move_|published_)?vn2_ctrl_0|(block_move_|published_)?vn2_call_arrange|scan_powersort)$' \
        | tee "$shift-addresses.txt"
    STEADY=1 taskset -c "$cpu" "./compare-$shift" > "$shift.csv"
done
python3 "$here/summarize.py" "$out"
