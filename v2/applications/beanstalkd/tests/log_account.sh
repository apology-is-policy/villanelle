#!/bin/sh
# Link only the observation driver to the pinned server. The Rust
# checker reads its trace and removes the files from a successful run.
set -eu
if [ "$#" -lt 1 ] || [ "$#" -gt 2 ]; then
    echo "usage: $0 UPSTREAM_GIT_DIR [VN2]" >&2
    exit 2
fi
if [ "$#" -eq 2 ]; then
    vn=$(cd "$(dirname "$2")" && pwd)/$(basename "$2")
fi
src=$(cd "$(dirname "$0")" && pwd)
work=$(mktemp -d "${TMPDIR:-/tmp}/vn2-log-accounts.XXXXXXXX")
trap 'rm -rf "$work"' EXIT
git -C "$1" archive 25085c5f090031fd7110613a77fd6f816681d801 > "$work/source.tar"
cd "$work"
tar -xf source.tar
cp "$src/log_account.c" .
cat > account.mk <<'MAKE'
account: log_account.o $(OFILES)
	$(LINK.o) -o $@ $^ $(LDLIBS)
MAKE
make -s -j1 -f Makefile -f account.mk USE_SYSTEMD=no CC="${CC:-cc}" \
    CFLAGS="-std=gnu11 -O2" account
rustc --edition 2024 -D warnings "$src/log_account.rs" -o verify
if [ "$#" -eq 1 ]; then
    TMPDIR=$PWD ./verify ./account
    exit 0
fi
model="$src/../../../tests/beanstalkd/log_model.rails"
for width in 32 64; do
    "$vn" emit-c "$model" --usize "$width" > module.h
    "$vn" emit-llvm "$model" --usize "$width" > module.ll
    for level in 0 2 san; do
        flags="-O$level"
        if [ "$level" = san ]; then
            flags="-O1 -fsanitize=address,undefined -fno-sanitize-recover=all -fno-omit-frame-pointer"
        fi
        "${CLANG:-clang}" -std=gnu11 -Wall -Wextra -Werror -Wno-override-module $flags \
            -I. "$src/log_simulate.c" module.ll -o "model-$width-$level"
    done
done
TMPDIR=$PWD ./verify ./account ./model-??-? ./model-??-san
