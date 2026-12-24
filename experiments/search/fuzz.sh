#!/bin/bash
# fuzz.sh BEFORE AFTER : the search and the verdicts of short campaigns with two compilers
for s in 1 2 3 4 5; do for m in 1 2; do
  ("${!m}" fuzz --slice $s --seed 1 --count 300 --seconds 10 > fuzz-$s-$m.txt 2>&1; "${!m}" fuzz --slice $s --seed 1 --count 40 --mutants --seconds 10 > mut-$s-$m.txt 2>&1) &
done; wait; done
for f in fuzz mut; do for s in 1 2 3 4 5; do echo "== $f slice $s"; for m in 1 2; do echo "-- compiler $m"; tail -c 1800 $f-$s-$m.txt; done; done; done
