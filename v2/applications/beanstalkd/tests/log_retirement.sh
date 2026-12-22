#!/bin/sh
# Run only in fresh directories under the temporary root.
set -eu
if [ "$#" -ne 1 ]; then
    echo "usage: $0 VN2" >&2
    exit 2
fi
src=$(CDPATH= cd -- "$(dirname -- "$0")" && pwd)
host=$src/../host
root=$(mktemp -d "${TMPDIR:-/tmp}/vn2-retire.XXXXXXXX")
trap 'rm -rf "$root"' EXIT
sh "$host/build.sh" "$1" "$root/queue" & ordinary=$!
grep -Fq '"$host/retire.c"' "$host/build.sh"
sed -e 's|^host=.*|host=$test_host|' \
    -e 's|"$host/retire.c"|"$host/../tests/retirement_error.c"|' \
    "$host/build.sh" > "$root/build.sh"
grep -Fxq 'host=$test_host' "$root/build.sh"
grep -Fq '"$host/../tests/retirement_error.c"' "$root/build.sh"
test_host="$host" sh "$root/build.sh" "$1" "$root/interrupt"
wait "$ordinary"
rustc --edition 2024 -D warnings -O "$src/log_retirement.rs" -o "$root/client"
started=
for number in 0 3 7 12 99; do
    QUEUE_TEST_DENY=binlog.$number "$root/client" \
        "$root/queue" "$root/interrupt" "$root/log-$number" "$number" &
    started="$started $!"
done
failed=0
for client in $started; do
    wait "$client" || failed=1
done
exit "$failed"
