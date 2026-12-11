set -eu -o pipefail
python3 - <<'PY'
from pathlib import Path
src=Path("module.ll").read_text()
for old,new in (("malloc","count_malloc"),("free","count_free"),("realloc","count_realloc"),("memcpy","count_copy"),("memmove","count_move")):
    src=src.replace("@"+old+"(","@"+new+"(")
Path("counted.ll").write_text(src)
PY
clang --version | head -1
clang -Wno-override-module -O3 -c counted.ll -o counted.o
clang -std=c11 -O3 -Wall -Wextra -Werror driver.c counted.o -o probe
./probe | tee native.txt
