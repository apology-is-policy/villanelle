#!/bin/bash
# usage: fixtures.sh V2-DIR CP PART PARTS   four processes; fails if one fixture fails
set -u; d=$(cd "$(dirname "$0")" && pwd); bad=0; pids=()
for i in 0 1 2 3; do python3 -B "$d/affected.py" "$1" $(( $3 * 4 + i )) $(( $4 * 4 )) $(cat "$d/mod$2") > "/tmp/f$i" 2>&1 & pids+=($!); done
for p in "${pids[@]}"; do wait "$p" || bad=1; done
cat /tmp/f0 /tmp/f1 /tmp/f2 /tmp/f3; exit $bad
