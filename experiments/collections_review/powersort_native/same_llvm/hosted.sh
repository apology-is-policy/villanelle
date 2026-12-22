#!/usr/bin/env bash
# Time the library's stable sort against the same sort in Rust with one LLVM on
# both sides: the module that vn2 emits is made machine code by the `opt` and
# `llc` of the Rust toolchain, at the four places modulo 64 bytes that a linker
# can give it, beside the same module through the machine's Clang. Linux only.
# Needs `rustup component add llvm-tools`. Usage: hosted.sh OUT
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
# The same module without the wish of its loops, as it was before RB37.
sed -E 's/, !llvm\.loop ![0-9]+$//; /^![0-9]+ = /d' module.ll > without.ll
if grep -q 'llvm.loop' without.ll; then exit 1; fi
triple=$(rustc -vV | sed -n 's/^host: //p')
tools=$(rustc --print sysroot)/lib/rustlib/$triple/bin
{ rustc -vV; clang --version | head -1; "$tools/llc" --version | sed -n 2p; lscpu | grep -m1 'Model name'; sha256sum module.ll without.ll; } | tee environment.txt
clang -O3 -march=native -Wno-override-module -c module.ll -o clang.o
same() { "$tools/opt" -mtriple="$triple" -mcpu=native -passes='default<O3>' "$1.ll" -o "$1.bc"; "$tools/llc" -mtriple="$triple" -mcpu=native -O3 -relocation-model=pic -filetype=obj "$1.bc" -o "$1.o"; }
same module
same without
for pair in module:block_move without:published; do
    file=${pair%%:*} prefix=${pair##*:}
    nm -g --defined-only "$file.o" | awk -v p="$prefix" '{print $NF" "p"_"$NF}' > symbols
    objcopy --redefine-syms=symbols "$file.o" "$file.link.o"
done
rust() { rustc --edition 2024 -D warnings -C opt-level=3 -C target-cpu=native -C panic=abort "$@"; }
rust --crate-type staticlib "$study/rust.rs" -o rust.a
rust --crate-name rust_scan --crate-type lib --emit=obj block.rs -o scan.o
objcopy --redefine-sym=rust_powersort=scan_powersort --redefine-sym=rust_standard=scan_standard scan.o scan.link.o
size clang.o module.o without.o | tee -a environment.txt
for o in clang module without scan; do objdump -drwC "$o.o" > "$o.asm"; done
cpu=$(python3 -c 'import os; print(min(os.sched_getaffinity(0)))')
for shift in 0 16 32 48; do
    # Behind this object the next one begins at SHIFT modulo 64.
    printf '.text\n.balign 64\n.skip %d\n.section .note.GNU-stack,"",@progbits\n' "$shift" | clang -c -x assembler - -o pad.o
    clang -DLAYOUT -std=c11 -O3 -march=native -Wall -Wextra -I. "$study/driver.c" \
        pad.o clang.o pad.o module.link.o pad.o without.link.o pad.o scan.link.o rust.a \
        -ldl -lpthread -lm -o "compare-$shift"
    nm -n "compare-$shift" | grep -E ' ((block_move_|published_)?vn2_ctrl_0|(block_move_|published_)?vn2_call_arrange|scan_powersort)$' \
        | tee "$shift-addresses.txt"
    STEADY=1 taskset -c "$cpu" "./compare-$shift" > "$shift.csv"
done
python3 "$here/summarize.py" "$out"
