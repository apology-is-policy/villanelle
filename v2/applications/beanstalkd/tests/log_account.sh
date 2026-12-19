#!/bin/sh
# Link only the observation driver to the pinned server. The Rust
# checker reads its trace and removes the files from a successful run.
set -eu
if [ "$#" -ne 1 ]; then
    echo "usage: $0 UPSTREAM_GIT_DIR" >&2
    exit 2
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
TMPDIR=$PWD ./verify ./account
