#!/bin/bash
# fuzz.sh VN2 : the search and the verdicts of the campaigns, before and after
for s in 1 2 3 4 5; do for m in 0 2; do
  (VN2_READS=$m $1 fuzz --slice $s --seed 1 --count 300 --seconds 10 > fuzz-$s-$m.txt 2>&1; VN2_READS=$m $1 fuzz --slice $s --seed 1 --count 40 --mutants --seconds 10 > mut-$s-$m.txt 2>&1) &
done; wait; done
for f in fuzz mut; do for s in 1 2 3 4 5; do echo "== $f slice $s"; for m in 0 2; do echo "-- mode $m"; tail -c 1800 $f-$s-$m.txt; done; done; done
