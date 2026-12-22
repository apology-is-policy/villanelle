#!/bin/sh
# Run the original binlog_v5 test on the reference and optionally the port.
set -eu
if { [ "$#" -ne 2 ] && [ "$#" -ne 3 ]; } || [ ! -x "$2" ]; then
    echo "usage: $0 UPSTREAM_GIT_DIR BEANSTALKD_1_4_6 [QUEUE_EXECUTABLE]" >&2
    exit 2
fi
src=$(CDPATH= cd -- "$(dirname -- "$0")" && pwd)
queue=
if [ "$#" -eq 3 ]; then
    test -x "$3" || exit 2
    case $3 in
        /*) queue=$3 ;;
        *) queue=$PWD/$3 ;;
    esac
fi
case $2 in
    /*) writer=$2 ;;
    *) writer=$PWD/$2 ;;
esac
export writer
work=$(mktemp -d "${TMPDIR:-/tmp}/vn2-original.XXXXXXXX")
trap 'rm -rf "$work"' EXIT
git -C "$1" archive 25085c5f090031fd7110613a77fd6f816681d801 > "$work/source.tar"
cd "$work"
tar -xf source.tar

# The upstream test skips if the old executable is missing. Restrict
# the writer to loopback and require evidence that the test used it.
cat > beanstalkd-1.4.6 <<'WRITER'
#!/bin/sh
set -eu
echo started > "$marker"
exec "$writer" -l 127.0.0.1 "$@"
WRITER
chmod +x beanstalkd-1.4.6
PATH=$PWD:$PATH
export PATH
# Check the actual launcher before the test starts its short bind
# timer. Keep this marker separate from either test run.
if ! version=$(marker="$PWD/probe" beanstalkd-1.4.6 -v 2>&1) ||
    [ "$version" != "beanstalkd 1.4.6" ]; then
    echo "expected beanstalkd 1.4.6" >&2
    exit 2
fi
# The startup macro is the only change in testserv.c. Keep the
# original line numbers, the historical writer and every assertion.
grep -Fxq '#define SERVER() (progname=__func__, mustforksrv())' testserv.c
grep -Fxq '#define SERVER_UNIX() (progname=__func__, mustforksrv_unix())' testserv.c
cp "$src/start_port.h" .
cat > v5_port.h <<'HEADER'
#include "start_port.h"
static int v5_restart(int port) {
    if (port <= 0 || port > UINT16_MAX)
        exit(2);
    FILE *f = fopen(getenv("QUEUE_TEST_RESTART"), "w");
    if (!f || fprintf(f, "restarted %d\n", port) < 0 || fclose(f))
        exit(2);
    return port;
}

#define SERVER() (progname=__func__, v5_restart(getenv("QUEUE_UNDER_TEST") ? \
                  start_port(getenv("QUEUE_UNDER_TEST")) : mustforksrv()))
HEADER
sed -e 's|^#define SERVER() .*|#include "v5_port.h"|' \
    -e 's|^#define SERVER_UNIX() .*|#define SERVER_UNIX() (progname=__func__, getenv("QUEUE_UNDER_TEST") ? start_local(getenv("QUEUE_UNDER_TEST")) : mustforksrv_unix())|' \
    testserv.c > selected.c
# Check the complete suffix from the historical test onward.
sed -n '/^cttest_binlog_v5()/,$p' testserv.c > before
sed -n '/^cttest_binlog_v5()/,$p' selected.c > after
test -s before
cmp before after
mv selected.c testserv.c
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
# Keep both results even if the reference fails first. Neither
# a missing writer nor an early exit counts as running this case.
run() {
    marker=$PWD/$1-writer
    QUEUE_TEST_RESTART=$PWD/$1-reader
    export marker QUEUE_TEST_RESTART
    echo "$1 (1 case)"
    status=0
    ./original > result 2>&1 || status=$?
    cat result || return 2
    if ! grep -Fxq started "$marker" || ! grep -Eq '^restarted [1-9][0-9]*$' "$QUEUE_TEST_RESTART"; then
        echo "$1 did not start both writer and reader" >&2
        return 2
    fi
    echo "$1 started 1.4.6 and restarted"
    if [ "$status" -ne 0 ]; then
        return 1
    fi
    grep -Fxq . result && grep -Fxq PASS result || return 2
}

unset QUEUE_UNDER_TEST
reference=0
run upstream || reference=$?
port=0
if [ -n "$queue" ]; then
    export QUEUE_UNDER_TEST="$queue"
    run Villanelle || port=$?
fi
if [ "$reference" = 2 ] || [ "$port" = 2 ]; then
    exit 2
fi
test "$reference" = 0 && test "$port" = 0
