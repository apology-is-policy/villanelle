#!/bin/sh
# Run selected testserv.c functions on both servers. Work only in a
# temporary export. Do not fetch, build in or edit the supplied clone.
set -eu
group=default
if [ "$#" -eq 3 ]; then
    case $3 in
        --named|--unix|--binlog|--binlog-space) group=$3; set -- "$1" "$2" ;;
    esac
fi
if [ "$#" -lt 2 ] || [ "$#" -gt 4 ] || [ ! -x "$2" ] || \
    { [ "$#" -ge 3 ] && [ ! -x "$3" ]; } || \
    { [ "$#" -eq 4 ] && [ "$4" != --large ]; }; then
    echo "usage: $0 BEANSTALKD_GIT_DIR QUEUE_EXECUTABLE [--named | --unix | --binlog | --binlog-space | CLIENT [--large]]" >&2
    exit 2
fi
revision=25085c5f090031fd7110613a77fd6f816681d801
here=$(CDPATH= cd -- "$(dirname -- "$0")" && pwd)
case $2 in
    /*) queue=$2 ;;
    *) queue=$PWD/$2 ;;
esac
if [ "$#" -ge 3 ]; then
    case $3 in
        /*) QUEUE_TEST_CLIENT=$3 ;;
        *) QUEUE_TEST_CLIENT=$PWD/$3 ;;
    esac
    export QUEUE_TEST_CLIENT
else
    unset QUEUE_TEST_CLIENT
fi
work=$(mktemp -d "${TMPDIR:-/tmp}/vn2-reference.XXXXXXXX")
trap 'rm -rf "$work"' EXIT
git -C "$1" archive "$revision" > "$work/source.tar"
cd "$work"
tar -xf source.tar
cp "$here/start_port.h" .
# Select the server at the two startup macros. The adapter also
# records a call to enter_drain_mode before startup. Keep the tests,
# response comparisons, timeouts and reference server unchanged.
grep -Fxq '#define SERVER() (progname=__func__, mustforksrv())' testserv.c
grep -Fxq '#define SERVER_UNIX() (progname=__func__, mustforksrv_unix())' testserv.c
sed '/^#define SERVER()/c\
#include "start_port.h"\
#define SERVER() (progname=__func__, getenv("QUEUE_UNDER_TEST") ? start_port(getenv("QUEUE_UNDER_TEST")) : mustforksrv())
/^#define SERVER_UNIX()/c\
#define SERVER_UNIX() (progname=__func__, getenv("QUEUE_UNDER_TEST") ? start_local(getenv("QUEUE_UNDER_TEST")) : mustforksrv_unix())
' testserv.c > selected.c
if [ -n "${QUEUE_TEST_CLIENT:-}" ]; then
    cp "$here/client.h" .
    if [ "$#" -eq 4 ]; then
        printf '\n#define LARGE_QUEUE_TEST 1\n' >> selected.c
    fi
    printf '\n#include "client.h"\n' >> selected.c
    set -- local_client
    echo "local client"
elif [ "$group" = --binlog-space ]; then
    set -- binlog_disk_full binlog_disk_full_delete
elif [ "$group" = --binlog ]; then
    set -- binlog_empty_exit binlog_bury binlog_basic binlog_size_limit \
        binlog_allocation binlog_read
elif [ "$group" = --unix ]; then
    set -- peek_ok_unix unix_auto_removal
else
    if [ "$group" = --named ]; then
        set --
    else
        set -- unknown_command too_long_commandline peek_ok peek_not_found \
            peek_bad_format peek_delayed touch_bad_format bury_bad_format \
            kickjob_bad_format kickjob_delayed too_big job_size_invalid job_size_max_plus_1 \
            delete_ready delete_bad_format negative_delay garbage_priority \
            negative_priority max_priority too_big_priority small_delay \
            zero_delay release_bad_format omit_time_left statsjob_ck_format ttrlarge ttr_small \
            delayed_to_ready put_in_drain \
            touch_not_found release_not_found reserve_job_already_reserved \
            reserve_job_ready reserve_job_delayed reserve_job_buried \
            peek_buried_kick kickjob_buried delete_reserved_by_other \
            pause unpause_tube reserve_ttr_deadline_soon reserve_job_ttr_deadline_soon \
            close_releases_job quit_releases_job peek_ok_unix unix_auto_removal
    fi
    set -- "$@" multi_tube underscore 2cmdpacket stats_tube reserve_with_timeout_2conns \
        list_tube use_tube_long longest_command
fi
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
    echo "$1 ($count $unit)"
    ./compare > result 2>&1 || { cat result; exit 1; }
    cat result
    grep -Fxq PASS result
    grep -Exq "[.]{${count}}" result
}
count=$#
unit=cases
if [ "$count" = 1 ]; then unit=case; fi
unset QUEUE_UNDER_TEST
run "upstream $revision"
export QUEUE_UNDER_TEST="$queue"
run "Villanelle V2"
