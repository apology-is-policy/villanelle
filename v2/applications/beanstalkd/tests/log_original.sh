#!/bin/sh
# Run only the original binlog_v5 test on the original server.
set -eu
if [ "$#" -ne 2 ] || [ ! -x "$2" ]; then
    echo "usage: $0 UPSTREAM_GIT_DIR BEANSTALKD_1_4_6" >&2
    exit 2
fi
case $2 in
    /*) writer=$2 ;;
    *) writer=$PWD/$2 ;;
esac
test "$("$writer" -v 2>&1)" = "beanstalkd 1.4.6"
export writer
work=$(mktemp -d "${TMPDIR:-/tmp}/vn2-original.XXXXXXXX")
trap 'rm -rf "$work"' EXIT
git -C "$1" archive 25085c5f090031fd7110613a77fd6f816681d801 > "$work/source.tar"
cd "$work"
tar -xf source.tar

# The upstream test skips if the old executable is missing. Restrict
# the writer to loopback and require evidence that the test used it.
marker=$PWD/started
export marker
cat > beanstalkd-1.4.6 <<'WRITER'
#!/bin/sh
set -eu
echo started > "$marker"
exec "$writer" -l 127.0.0.1 "$@"
WRITER
chmod +x beanstalkd-1.4.6
PATH=$PWD:$PATH
export PATH
cat > ct/selected.c <<'C'
#include <stdint.h>
#include "internal.h"
void cttest_binlog_v5(void);
Test ctmaintest[] = {
    {cttest_binlog_v5, "cttest_binlog_v5", 0, 0, 0, TmpDirPat},
    {.f = 0}
};
Benchmark ctmainbench[] = {{.f = 0}};
C
cat > original.mk <<'MAKE'
testserv.o: override CC=$(TEST_CC)
original: ct/ct.o ct/selected.o testserv.o $(OFILES)
	$(LINK.o) -o $@ $^ $(LDLIBS)
MAKE
make -s -j1 -f Makefile -f original.mk USE_SYSTEMD=no CC="${CC:-cc}" \
    TEST_CC="${TEST_CC:-${CC:-cc}}" CFLAGS="-std=gnu11 -O2" original
status=0
./original > result 2>&1 || status=$?
cat result
test -f "$marker" || { echo "historical writer was not started" >&2; exit 2; }
test "$status" = 0 || exit "$status"
grep -Fxq . result
grep -Fxq PASS result
