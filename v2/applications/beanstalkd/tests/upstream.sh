#!/bin/sh
# Run selected testserv.c functions on both servers. Work only in a
# temporary export. Do not fetch, build in or edit the supplied clone.
set -eu
if [ "$#" -ne 2 ] || [ ! -x "$2" ]; then
    echo "usage: $0 BEANSTALKD_GIT_DIR QUEUE_EXECUTABLE" >&2
    exit 2
fi
revision=25085c5f090031fd7110613a77fd6f816681d801
here=$(CDPATH= cd -- "$(dirname -- "$0")" && pwd)
case $2 in
    /*) queue=$2 ;;
    *) queue=$PWD/$2 ;;
esac
work=$(mktemp -d "${TMPDIR:-/tmp}/vn2-reference.XXXXXXXX")
trap 'rm -rf "$work"' EXIT
git -C "$1" archive "$revision" > "$work/source.tar"
cd "$work"
tar -xf source.tar
cp "$here/start_port.h" .
# Add one alternate start to the SERVER macro. No edits to the tests,
# response comparisons, timeouts or the reference server itself.
grep -Fxq '#define SERVER() (progname=__func__, mustforksrv())' testserv.c
sed '/^#define SERVER()/c\
#include "start_port.h"\
#define SERVER() (progname=__func__, getenv("QUEUE_UNDER_TEST") ? start_port(getenv("QUEUE_UNDER_TEST")) : mustforksrv())
' testserv.c > selected.c
set -- unknown_command too_long_commandline peek_ok peek_not_found \
    peek_bad_format peek_delayed touch_bad_format bury_bad_format \
    kickjob_bad_format kickjob_delayed too_big job_size_invalid \
    delete_ready delete_bad_format negative_delay garbage_priority \
    negative_priority max_priority too_big_priority small_delay \
    zero_delay release_bad_format
{
    echo '#include <stdint.h>'
    echo '#include "internal.h"'
    for name do
        printf 'void cttest_%s(void);\n' "$name"
    done
    echo 'Test ctmaintest[] = {'
    for name do
        printf '{cttest_%s, "cttest_%s", 0, 0, 0, TmpDirPat},\n' "$name" "$name"
    done
    echo '{.f = 0}};'
    echo 'Benchmark ctmainbench[] = {{.f = 0}};'
} > ct/selected.c
cat > compare.mk <<'MAKE'
selected.o: override CC=$(TEST_CC)
compare: ct/ct.o ct/selected.o selected.o $(OFILES)
	$(LINK.o) -o $@ $^ $(LDLIBS)
MAKE
make -s -j1 -f Makefile -f compare.mk USE_SYSTEMD=no CC="${CC:-cc}" TEST_CC="${TEST_CC:-${CC:-cc}}" CFLAGS="-std=gnu11 -O2" compare
# Count the progress marks too. An empty test table also prints PASS.
run() {
    echo "$1 ($count cases)"
    ./compare > result 2>&1 || { cat result; exit 1; }
    cat result
    grep -Fxq PASS result
    grep -Exq "[.]{${count}}" result
}
count=$#
unset QUEUE_UNDER_TEST
run "upstream $revision"
export QUEUE_UNDER_TEST="$queue"
run "Villanelle V2"
