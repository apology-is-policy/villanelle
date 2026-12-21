#!/bin/sh
# Run the 44 upstream cases and the eight clients on both servers.
# tube_lifetime.rs is not among them: it needs named tubes, which the
# port's server does not have yet.
#
# On Linux stall.rs is left out. The original loses the timer of a
# quiet connection there: conn_timeout reads the clock again, and where
# it reads the deadline itself it returns without scheduling the
# connection again. See the README, "Running upstream tests". The port
# runs the same exercise in tests/beanstalkd_server.rs.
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
large=
for name in client observe holds wake_order hangup; do
    compare "$name" "$1" "$2"
done
if [ "$(uname)" != Linux ]; then
    compare stall "$1" "$2"
fi
# These two raise the job size limit of both servers.
large=--large
for name in reader copy_lifetime; do
    compare "$name" "$1" "$2"
done
if [ -n "$failed" ]; then
    echo "failed:$failed" >&2
    exit 1
fi
echo "44 cases and $passed clients on both servers"
