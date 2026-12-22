#!/usr/bin/env bash
# The tests of an unfinished record on the fix, or on one break of it, which must fail them.
set -euo pipefail
cd "$(dirname "$0")/.."
f=applications/beanstalkd/replay_segment.rails
line='│ ? ¬legacy ∧ len(bytes) > 0 ∧ bytes\[0\] = 255 → ■ end'
case "$1" in
    none) ;;
    drop) sed -i "/^$line\$/d" $f ;;
    legacy) sed -i "s/^$line\$/│ ? len(bytes) > 0 ∧ bytes[0] = 255 → ■ end/" $f ;;
    any) sed -i "s/^$line\$/│ ? ¬legacy ∧ len(bytes) > 0 ∧ bytes[0] > 200 → ■ end/" $f ;;
    tail) sed -i "s/^$line\$/│ ? ¬legacy ∧ len(bytes) > 84 ∧ bytes[0] = 255 → ■ end/" $f ;;
esac
git diff --stat -- $f
if [ "$1" != none ] && git diff --quiet -- $f; then echo "the break changed nothing"; exit 1; fi
rc=0
cargo test --locked --no-fail-fast --test beanstalkd_log -- an_interrupted named_segments || rc=1
cargo test --locked --no-fail-fast --test beanstalkd_server -- the_queue_process || rc=$((rc + 2))
echo "RESULT $1 rc=$rc (1 the fixtures failed, 2 the process test failed, 3 both)"
if [ "$1" = none ]; then exit $rc; fi
[ $rc != 0 ]
