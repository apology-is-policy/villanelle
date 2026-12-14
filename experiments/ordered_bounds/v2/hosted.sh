#!/bin/sh
# The select on x86-64 (oracle section 16.203). Measures the kernel as it is
# and as it was before its search chose the base by a select (BEFORE),
# alternating, three rounds each, with `measure.py`; and writes the assembly
# of both modules at -O3. Run from the repository root, in a clone with the
# history of BEFORE:
#     sh experiments/ordered_bounds/v2/hosted.sh VN2 OUT [BEFORE]
set -eu
VN2=$1
OUT=$2
BEFORE=${3:-62dd0624}
KERNEL=experiments/ordered_bounds/v2/bounds.rails
mkdir -p "$OUT"
cp "$KERNEL" "$OUT/select.rails"
git show "$BEFORE:$KERNEL" > "$OUT/jump.rails"
for kind in select jump; do
    "$VN2" emit-llvm "$OUT/$kind.rails" > "$OUT/$kind.ll"
    clang -O3 -S -Wno-override-module "$OUT/$kind.ll" -o "$OUT/$kind.s"
done
for round in 1 2 3; do
    for kind in select jump; do
        cp "$OUT/$kind.rails" "$KERNEL"
        python3 -B experiments/ordered_bounds/v2/measure.py "$VN2" "$OUT/$kind-$round" \
            > "$OUT/$kind-$round.txt"
    done
done
cp "$OUT/select.rails" "$KERNEL"
