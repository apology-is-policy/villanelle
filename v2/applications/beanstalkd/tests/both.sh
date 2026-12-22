#!/bin/sh
# Run 60 upstream cases and twelve clients on both servers.
#
# On Linux stall.rs, cross_lease.rs, copy_lifetime.rs and reader.rs are
# left out: each waits for the deadline of a quiet connection. The
# original loses such a timer there: conn_timeout reads the clock again,
# and where it reads the deadline itself it returns without scheduling
# the connection again. See the README, "Running upstream tests". The
# port runs the four exercises in tests/beanstalkd_server.rs.
set -eu
if [ "$#" -ne 2 ] || [ ! -x "$2" ]; then
    echo "usage: $0 BEANSTALKD_GIT_DIR QUEUE_EXECUTABLE" >&2
    exit 2
fi
here=$(CDPATH= cd -- "$(dirname -- "$0")" && pwd)
clients=$(mktemp -d "${TMPDIR:-/tmp}/vn2-clients.XXXXXXXX")
trap 'rm -rf "$clients"' EXIT
passed=0
failed=
compare() {
    name=$1
    shift
    echo "== $name"
    rustc --edition 2024 "$here/$name.rs" -o "$clients/$name"
    if "$here/upstream.sh" "$@" "$clients/$name" $large; then
        passed=$((passed + 1))
    else
        failed="$failed $name"
    fi
}
echo "== testserv.c"
"$here/upstream.sh" "$1" "$2" || failed=" testserv.c"
echo "== testserv.c, the log"
"$here/upstream.sh" "$1" "$2" --binlog || failed="$failed the-log"
large=
for name in client observe holds wake_order hangup \
    tube_lifetime cross_tube cross_watch; do
    compare "$name" "$1" "$2"
done
if [ "$(uname)" != Linux ]; then
    for name in stall cross_lease; do
        compare "$name" "$1" "$2"
    done
    # These two raise the job size limit of both servers.
    large=--large
    for name in copy_lifetime reader; do
        compare "$name" "$1" "$2"
    done
fi
if [ -n "$failed" ]; then
    echo "failed:$failed" >&2
    exit 1
fi
echo "60 cases and $passed clients on both servers"
