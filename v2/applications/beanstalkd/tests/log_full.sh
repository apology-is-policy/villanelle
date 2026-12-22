#!/bin/sh
# Build test binaries in a private directory. The regular queue binary
# never sees the allocation pattern or the replacement writer.
set -eu
if [ "$#" -ne 2 ]; then
    echo "usage: $0 VN2 BEANSTALKD_GIT_DIR" >&2
    exit 2
fi
src=$(CDPATH= cd -- "$(dirname -- "$0")" && pwd)
upstream=$2
root=$(mktemp -d "${TMPDIR:-/tmp}/vn2-full.XXXXXXXX")
trap 'rm -rf "$root"' EXIT
git -C "$upstream" archive 25085c5f090031fd7110613a77fd6f816681d801 > "$root/server.tar"
tar -xf "$root/server.tar" -C "$root"
cp "$src/original_allocation.c" "$root/"
cat > "$root/space.mk" <<'MAKE'
original: original_allocation.o $(OFILES) $(MOFILE)
	$(LINK.o) -o $@ $^ $(LDLIBS)
MAKE
make -s -j1 -C "$root" -f Makefile -f space.mk USE_SYSTEMD=no CC="${CC:-cc}" \
    CFLAGS="-std=gnu11 -O2" original
host=$src/../host
grep -Fq '"$host/writer.c"' "$host/build.sh"
sed -e 's|^host=.*|host=$test_host|' \
    -e 's|"$host/writer.c"|"$host/../tests/allocation.c"|' \
    "$host/build.sh" > "$root/build.sh"
grep -Fxq 'host=$test_host' "$root/build.sh"
test_host="$host" sh "$root/build.sh" "$1" "$root/queue"
sh "$src/upstream.sh" "$upstream" "$root/queue" --binlog-space
rustc --edition 2024 -D warnings -O "$src/log_full.rs" -o "$root/client"
mkdir "$root/runs"
for pattern in 100 101 111; do
    QUEUE_TEST_ALLOCATIONS=$pattern TMPDIR="$root/runs" "$root/client" \
        "$root/original" "$root/queue"
done
