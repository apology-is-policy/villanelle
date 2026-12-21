#!/bin/sh
# Run the 44 upstream cases and the eight clients on both servers.
# tube_lifetime.rs is not among them: it needs named tubes, which the
# port's server does not have yet.
set -eu
if [ "$#" -ne 2 ] || [ ! -x "$2" ]; then
    echo "usage: $0 BEANSTALKD_GIT_DIR QUEUE_EXECUTABLE" >&2
    exit 2
fi
here=$(CDPATH= cd -- "$(dirname -- "$0")" && pwd)
clients=$(mktemp -d "${TMPDIR:-/tmp}/vn2-clients.XXXXXXXX")
trap 'rm -rf "$clients"' EXIT
"$here/upstream.sh" "$1" "$2"
for name in client observe holds stall wake_order hangup; do
    echo "== $name"
    rustc --edition 2024 "$here/$name.rs" -o "$clients/$name"
    "$here/upstream.sh" "$1" "$2" "$clients/$name"
done
# These two raise the job size limit of both servers.
for name in reader copy_lifetime; do
    echo "== $name"
    rustc --edition 2024 "$here/$name.rs" -o "$clients/$name"
    "$here/upstream.sh" "$1" "$2" "$clients/$name" --large
done
echo "44 cases and 8 clients on both servers"
