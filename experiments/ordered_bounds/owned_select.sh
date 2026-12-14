#!/bin/sh
# The generic library on owning rows (oracle sections 16.81 and 16.205) with
# its base chosen by a select and as it was before (BEFORE). Restores the
# probe of oracle section 16.81 from commit PROBE into its place, runs its
# run.sh with each library in turn, three rounds, and keeps each round's
# summary, raw timings, allocation counts, environment and assembly. Run on
# x86-64 Linux from the repository root, in a clone with both commits:
#     sh experiments/ordered_bounds/owned_select.sh VN2 OUT [PROBE] [BEFORE]
set -eu
VN2=$1
OUT=$2
PROBE=${3:-e574f7ba}
BEFORE=${4:-62dd0624}
LIBRARY=v2/library/ordered_search.rails
DIR=experiments/ordered_bounds/owned_probe
mkdir -p "$OUT"
cp "$LIBRARY" "$OUT/select.rails"
git show "$BEFORE:$LIBRARY" > "$OUT/jump.rails"
git archive "$PROBE" "$DIR" | tar -x
for round in 1 2 3; do
    for kind in select jump; do
        cp "$OUT/$kind.rails" "$LIBRARY"
        (cd "$DIR" && bash run.sh "$VN2" > run.txt 2>&1)
        mkdir -p "$OUT/$kind-$round"
        for file in summary.csv timings.csv allocations.csv environment.txt oracle.txt validated.txt; do
            cp "$DIR/$file" "$OUT/$kind-$round/"
        done
        objdump -d -M intel --no-show-raw-insn "$DIR/module.o" > "$OUT/$kind-$round/module.asm"
    done
done
cp "$OUT/select.rails" "$LIBRARY"
rm -r "$DIR"
