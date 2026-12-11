#!/usr/bin/env bash
set -euo pipefail
out="$RUNNER_TEMP/whole-walk"
mkdir -p "$out"
study="$PWD/experiments/text_step_shift_study"
base=c74eb065b5f737e771e0b1f5ae6db6acf9f85582
emitter=v2/src/codegen/text_step.rs
{
    git rev-parse HEAD
    rustc --version --verbose
    clang --version
    uname -sm
    if [[ $(uname -s) == Darwin ]]; then sysctl -n machdep.cpu.brand_string; else lscpu; fi
} > "$out/versions.txt"
cp "$study/walk.rails" "$out/"
cp "$emitter" "$out/candidate.rs"
git show "$base:$emitter" > "$out/baseline.rs"
git diff "$base" -- "$emitter" > "$out/experiment.patch"
python3 - "$out/all.utf8" <<'PYINPUT'
from pathlib import Path
import sys
n = width_total = observed = 0
with Path(sys.argv[1]).open("wb") as stream:
    for scalar in range(0x110000):
        if 0xd800 <= scalar <= 0xdfff:
            continue
        encoded = chr(scalar).encode("utf-8")
        observed += width_total + scalar * 65537
        width_total += stream.write(encoded)
        n += 1
assert (n,width_total,observed) == (1112064,4382592,40668561424397376)
PYINPUT
for version in before after; do
    if [[ $version == before ]]; then cp "$out/baseline.rs" "$emitter"; else cp "$out/candidate.rs" "$emitter"; fi
    cargo build --locked --manifest-path v2/Cargo.toml --bin vn2
    vn2=v2/target/debug/vn2
    "$vn2" check "$study/walk.rails" --certificates > "$out/$version.cert"
    "$vn2" validate "$out/$version.cert"
    "$vn2" emit-llvm "$study/walk.rails" > "$out/$version.ll"
    for width in 32 64; do
        "$vn2" emit-llvm "$study/walk.rails" --usize "$width" > "$out/$version-$width.ll"
        for level in 0 2; do
            clang -O"$level" -std=c11 -Wall -Wextra -Werror -Wno-override-module -DVN_BITS="$width" "$out/$version-$width.ll" "$study/guard.c" -o "$out/guard"
            "$out/guard" "$out/all.utf8" | tee "$out/$version-$width-O$level-page-end.txt"
        done
    done
    cargo test --locked --manifest-path v2/Cargo.toml --test backend_text_step -- --nocapture > "$out/$version-focus.txt" 2>&1 || { cat "$out/$version-focus.txt"; exit 1; }
    cat "$out/$version-focus.txt"
done
cmp "$out/before.cert" "$out/after.cert"
python3 "$study/modules.py" "$out"
# Lose the fourth lead-byte payload bit on the valid scalar U+10FFFF.
python3 - "$out/after.ll" "$out/lost-bit.ll" <<'PYCONTROL'
from pathlib import Path
import sys
a, b = map(Path, sys.argv[1:])
s = a.read_text()
old = ".four.head = and i32 %text_step_0.lead, 7"
assert s.count(old) == 1
b.write_text(s.replace(old, old[:-1] + "3"))
PYCONTROL
clang -O2 -Wno-override-module -DVN_BITS=64 "$out/lost-bit.ll" "$study/guard.c" -o "$out/lost-bit"
set +e
"$out/lost-bit" "$out/all.utf8" > "$out/lost-bit.txt" 2>&1
mutant_status=$?
set -e
test "$mutant_status" = 7
grep -F 'mismatch at width 4 prefix 0' "$out/lost-bit.txt"
cd "$out"
for version in before after; do
    clang -O3 -march=native -Wno-override-module -c "$version-linked.ll" -o "$version.o"
    clang -O3 -march=native -Wno-override-module -c "$version-counted.ll" -o "$version-counted.o"
    nm -u "$version.o" > "$version.imports"
    if grep -E 'malloc|calloc|realloc|free|memcpy|memmove' "$version.imports"; then exit 1; fi
    objdump -d "$version.o" > "$version.asm"
done
for layout in before-after after-before; do
    first="${layout%-*}"
    second="${layout#*-}"
    rustc --edition=2021 -Dwarnings -Copt-level=3 -Ctarget-cpu=native \
        -Clink-arg="$first.o" -Clink-arg="$second.o" \
        -Clink-arg=before-counted.o -Clink-arg=after-counted.o "$study/measure.rs" -o "$layout"
    nm -n "$layout" | grep -E 'walk_before|walk_after|rust_.*digest' > "$layout.placements"
    "./$layout" > "$layout.csv"
done
python3 "$study/report.py" before-after.csv after-before.csv | tee medians.csv
