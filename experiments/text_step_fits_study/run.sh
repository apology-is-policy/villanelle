#!/usr/bin/env bash
set -euo pipefail
out="$RUNNER_TEMP/whole-walk"
mkdir -p "$out"
study="$PWD/experiments/text_step_fits_study"
base=89ffd3c02a5353cf95c8cce175f891e0ffc535c1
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
for version in before after; do
    if [[ $version == before ]]; then cp "$out/baseline.rs" "$emitter"; else cp "$out/candidate.rs" "$emitter"; fi
    cargo build --locked --manifest-path v2/Cargo.toml --bin vn2
    vn2=v2/target/debug/vn2
    "$vn2" check "$study/walk.rails" --certificates > "$out/$version.cert"
    "$vn2" validate "$out/$version.cert"
    "$vn2" emit-llvm "$study/walk.rails" > "$out/$version.ll"
    cargo test --locked --manifest-path v2/Cargo.toml --test backend_text_step -- --nocapture > "$out/$version-focus.txt" 2>&1 || { cat "$out/$version-focus.txt"; exit 1; }
    cat "$out/$version-focus.txt"
done
cmp "$out/before.cert" "$out/after.cert"
# Join the source-level contract to the scalar encoding width and the byte bound.
python3 "$study/proof.py" | tee "$out/encoding-proof.txt"
"$vn2" check v2/tests/text_ranges/step.core "$study/width.core" --certificates > "$out/width.cert"
"$vn2" validate "$out/width.cert" | tee "$out/width-proof.txt"
"$vn2" test v2/tests/text_ranges/step.core "$study/width.core" "$study/missing_next_bound.core" | tee "$out/width-runs.txt"
if "$vn2" check "$study/missing_next_bound.core" > "$out/width-counterexample.txt" 2>&1; then
    echo "expected the missing bound to invalidate the width proof" >&2
    exit 1
fi
grep -F '[P1]' "$out/width-counterexample.txt"
python3 "$study/modules.py" "$out"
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
    nm -n "$layout" | grep -E 'walk_before|walk_after|rust_digest' > "$layout.placements"
    "./$layout" > "$layout.csv"
done
python3 "$study/report.py" before-after.csv after-before.csv | tee medians.csv
