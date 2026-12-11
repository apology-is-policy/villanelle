set -eu -o pipefail
compiler=$1
ordering=$2
{ rustc -Vv;clang --version;lscpu | head -n 25; } > environment.txt
cat "$ordering" consumer.rails > measured.rails
"$compiler" check measured.rails --certificates > certificates.txt
"$compiler" validate certificates.txt
"$compiler" emit-llvm measured.rails > module.ll
"$compiler" emit-c measured.rails > module.h
python3 - <<'PY'
from pathlib import Path
src=Path('module.ll').read_text()
for key in ['malloc','realloc','free']:
 src=src.replace('@'+key+'(', '@unexpected_'+key+'(')
Path('counted.ll').write_text(src)
PY
rustc --edition 2021 -D warnings -C opt-level=3 -C target-cpu=native --crate-type staticlib model.rs -o model.a
clang -march=native -O3 -Wno-override-module -c counted.ll -o counted.o
clang -std=c11 -O3 -march=native -Wall -Wextra -Werror driver.c counted.o model.a -ldl -lpthread -lm -o measure
./measure > trials.csv
