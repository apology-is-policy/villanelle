#!/bin/bash
# The whole of her module tests on the published source: a test that fails here is a finding that reproduces.
set -u; export CARGO_TARGET_DIR=$RUNNER_TEMP/target; git checkout -q 5cf8e6d8ef -- v2/src 2>/dev/null || git checkout -q "$(head -1 v2/diag/steps | cut -d' ' -f1)^" -- v2/src
(cd v2 && cargo test --locked --no-fail-fast --test modules --test surface --test map_keys --test promises > "$RUNNER_TEMP/log" 2>&1); grep -E '^test |^test result|^error' "$RUNNER_TEMP/log"; echo ======; grep -A6 "panicked at" "$RUNNER_TEMP/log" | cut -c1-300 | head -900
