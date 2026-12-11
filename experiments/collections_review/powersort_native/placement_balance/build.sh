#!/usr/bin/env bash
# Run in a temporary directory containing the pinned LLVM modules and module.h.
set -euo pipefail
study=$(cd "$(dirname "$0")" && pwd)
bench=$(dirname "$study")
sha256sum --check <<'HASHES'
01bf59b72adc7b51c4205c7bf68135b5191726f2eba510bce07edb67052d3fa6  ordinary.ll
9a126854ac92ab8952688ec92a985becae81718e13c5082b3a294e1488298a78  early.ll
4e2f3eda2447dc1ae7eb83dc7342ee3e16daf66d292b04ea1d73d0539cbe1639  limited.ll
79bf64fd4ff678eff11144198975e4d6e4db10114189f5e229c6fb647309681d  module.h
HASHES
python3 "$study/prepare.py" "$bench/driver.c" recorded_driver.inc
python3 "$study/schedule.py" --x86 > schedule.txt
cp "$bench/rust.rs" rust.rs
python3 "$bench/natural_controls_rust.py"
rflags=(--edition 2024 -D warnings -C opt-level=3 -C target-cpu=native -C panic=abort)
rustc "${rflags[@]}" --crate-type staticlib rust.rs -o rust.a
rustc "${rflags[@]}" --crate-name rust_scan --crate-type lib --emit=obj rust_scan.rs -o scan.o
objcopy --redefine-sym=rust_powersort=scan_powersort --redefine-sym=rust_standard=scan_standard scan.o scan.link.o
for file in ordinary early limited; do
    clang -O3 -march=native -Wno-override-module -c "$file.ll" -o "$file.o"
    prefix=$file
    if [[ $file == ordinary ]]; then
        cp ordinary.o ordinary.names.o
    else
        if [[ $file == limited ]]; then prefix=late; fi
        nm -g --defined-only "$file.o" | awk -v pre="$prefix" '{print $NF" "pre"_"$NF}' > symbols
        objcopy --redefine-syms=symbols "$file.o" "$file.names.o"
    fi
done
# Slot origins and offsets are fixed across both ELFs. The two sorts exchange
# which slot they occupy; the complete driver, Rust, late and PLT stay in place.
cat > layout.ld <<'LINK'
SECTIONS {
  .slot_a (ALIGN(0x10000) + 0x100) : { *(.balance_a) }
  .cold_a (ALIGN(0x4000) + 0x100) : { *(.balance_cold_a) }
  .slot_b (ALIGN(0x10000) + 0x340) : { *(.balance_b) }
  .cold_b (ALIGN(0x4000) + 0x340) : { *(.balance_cold_b) }
  .slot_c (ALIGN(0x10000) + 0x200) : { *(.balance_c) }
  .cold_c (ALIGN(0x4000) + 0x200) : { *(.balance_cold_c) }
} INSERT AFTER .text;
LINK
for layout in a b; do
    for s in a b c; do
        file=limited
        if [[ $s != c ]]; then
            if [[ $s == "$layout" ]]; then file=early; else file=ordinary; fi
        fi
        objcopy --rename-section ".text=.balance_$s" --rename-section ".text.unlikely.=.balance_cold_$s" "$file.names.o" "$s.slot.o"
    done
    clang -DPLACEMENT -std=c11 -O3 -march=native -Wall -Wextra -Werror -I. "$study/replay.c" \
      a.slot.o b.slot.o c.slot.o scan.link.o rust.a -Wl,-T,layout.ld -no-pie -ldl -lpthread -lm -o "replay-$layout"
    nm -nS "replay-$layout" > "layout-$layout.nm"
    readelf -hW "replay-$layout" | grep -Eq 'Type: +EXEC'
done
python3 "$study/check.py" addresses layout-a.nm layout-b.nm
