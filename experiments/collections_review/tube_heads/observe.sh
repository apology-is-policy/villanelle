#!/bin/sh
# Build the two file-local selectors in an unmodified archive.
set -eu
if [ "$#" -ne 1 ]; then
    echo "usage: $0 UPSTREAM_GIT_DIR" >&2
    exit 2
fi
src=$(cd "$(dirname "$0")" && pwd)
work=$(mktemp -d "${TMPDIR:-/tmp}/vn2-heads.XXXXXXXX")
trap 'rm -rf "$work"' EXIT
git -C "$1" archive 25085c5f090031fd7110613a77fd6f816681d801 > "$work/source.tar"
cd "$work"
tar -xf source.tar
cp "$src/observe.c" .
cat > observe.mk <<'MAKE'
observe: observe.o $(filter-out prot.o,$(OFILES))
	$(LINK.o) -o $@ $^ $(LDLIBS)
MAKE
make -s -j1 -f Makefile -f observe.mk USE_SYSTEMD=no CC="${CC:-cc}" \
    CFLAGS="-std=gnu11 -O2" observe
./observe
