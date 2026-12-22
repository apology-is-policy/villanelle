#!/bin/bash
# usage: steps.sh PART PARTS   from the repository root. For each draft of the part: its tests on the source before it, then on its own source.
set -u; n=0; bad=0; export CARGO_TARGET_DIR=$RUNNER_TEMP/target CARGO_PROFILE_TEST_DEBUG=0 CARGO_PROFILE_DEV_DEBUG=0
run() { (cd "$1/v2" && cargo test --locked --no-fail-fast $2 > "$RUNNER_TEMP/log" 2>&1); r=$?
  p=$(grep -E '^test result' "$RUNNER_TEMP/log" | awk '{p+=$4; f+=$6} END {print p+0 " pass, " f+0 " fail"}')
  if grep -qE '^error(\[|:)' "$RUNNER_TEMP/log" && ! grep -q '^test result' "$RUNNER_TEMP/log"; then p="DOES NOT BUILD: $(grep -E '^error' "$RUNNER_TEMP/log" | head -3 | tr '\n' ' ')"; fi
  echo "$3: $p"; grep -E '^test .* FAILED$' "$RUNNER_TEMP/log" | sed 's/^test /      /; s/ \.\.\. FAILED//'; return $r; }
while read -r c s; do i=$n; n=$((n+1)); [ $((i % $2)) = "$1" ] || continue
  echo "== $s"; d=$RUNNER_TEMP/s$i; git worktree add -q "$d" "$c"
  t=$(git diff --name-only "$c^" "$c" -- 'v2/tests/*.rs' | sed -E 's#v2/tests/(.*)\.rs#--test \1#' | tr '\n' ' ')
  git -C "$d" checkout -q "$c^" -- v2/src; run "$d" "$t" "   before"
  git -C "$d" checkout -q "$c" -- v2/src; run "$d" "$t" "   after" || { bad=1; tail -40 "$RUNNER_TEMP/log"; }
done < v2/diag/steps; exit $bad
