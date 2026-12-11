#!/usr/bin/env bash
set -euo pipefail
study="$PWD/experiments/text_step_shift_study"
out="$RUNNER_TEMP/layout"
mkdir -p "$out"
cd "$out"
{
    uname -sm
    rustc --version --verbose
    clang --version
    if [[ $(uname -s) == Darwin ]]; then sysctl -n machdep.cpu.brand_string; else lscpu; fi
} > versions.txt
gh run download 48843770777 --repo "$GITHUB_REPOSITORY" -n "scalar-shift-$RUNNER_NAME_TYPE" -D "original"
python3 "$study/modules.py" original
python3 - <<'PYPIN'
from pathlib import Path
import hashlib
assert hashlib.sha256(Path('original/after.ll').read_bytes()).hexdigest() == "5e1b99645a7cbc12980278da79bc9d0b2009db0a2041e55f64abd7d6f74a074b"
PYPIN
for version in before after; do
    clang -O3 -march=native -Wno-override-module -S "original/$version-linked.ll" -o "$version.s"
    clang -O3 -march=native -Wno-override-module -c "original/$version-counted.ll" -o "$version-counted.o"
done
# Measure ordinary and matched placements on this exact host and toolchain.
for version in before after; do
    clang -O3 -march=native -Wno-override-module -c "original/$version-linked.ll" -o "$version.o"
done
for layout in before-after after-before; do
    first="${layout%-*}"
    second="${layout#*-}"
    rustc --edition=2021 -Dwarnings -Copt-level=3 -Ctarget-cpu=native \
        -Clink-arg="$first.o" -Clink-arg="$second.o" -Clink-arg=before-counted.o -Clink-arg=after-counted.o \
        "$study/measure.rs" -o "$layout"
    nm -n "$layout" | grep -E 'walk_before|walk_after|rust_.*digest' > "$layout.placements"
    "./$layout" > "$layout.csv"
done
for phase in 0 16 32 48; do
    for version in before after; do
        python3 - "$version" "$phase" <<'PY'
import re, sys
from pathlib import Path
name, phase = sys.argv[1:]
src = Path(name + ".s").read_text()
pat = rf"^(_?walk_{name}):"
sub, cnt = re.subn(pat, f".p2align 7\n.space {phase}\n" + r"\1:", src, flags=re.MULTILINE)
assert cnt == 1
Path(name + "-aligned.s").write_text(sub)
PY
        clang -c "$version-aligned.s" -o "$version.o"
    done
    rustc --edition=2021 -Dwarnings -Copt-level=3 -Ctarget-cpu=native \
        -Clink-arg=before.o -Clink-arg=after.o -Clink-arg=before-counted.o -Clink-arg=after-counted.o \
        "$study/measure.rs" -o "phase-$phase"
    nm -n "phase-$phase" | grep -E 'walk_before|walk_after|rust_.*digest' > "phase-$phase.placements"
    python3 - "$phase" <<'PY'
from pathlib import Path
import sys
phase = int(sys.argv[1])
rows = Path(f"phase-{phase}.placements").read_text().splitlines()
selected = [int(r.split()[0],16) % 128 for r in rows if "walk_" in r]
assert selected == [phase, phase], (phase, rows, selected)
PY
    "./phase-$phase" > "phase-$phase.csv"
done
python3 "$study/report.py" before-after.csv after-before.csv phase-*.csv | tee medians.csv
