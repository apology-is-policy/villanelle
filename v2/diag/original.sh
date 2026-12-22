#!/bin/bash
# original.sh PROGRAM... : run each comparison of the port's log with the original server, and go on after a failure.
# "both" is tests/both.sh. Everything else is tests/NAME.sh. From the repository root, with the original in ./original.
set -uo pipefail
repo=$PWD; t=$repo/v2/applications/beanstalkd/tests; out=$(mktemp -d); vn2=$repo/v2/target/release/vn2
(cd v2 && cargo build --locked --release --bin vn2) || exit 1
make -s -C original CC=clang beanstalkd || exit 1
upstream=$repo/original/beanstalkd
failed=
for name in "$@"; do
    echo "== $name"; begin=$SECONDS
    case $name in
        both) v2/applications/beanstalkd/host/build.sh "$vn2" "$out/queue" && CC=clang TEST_CC=gcc "$t/both.sh" "$repo/original" "$out/queue" ;;
        log_full) CC=clang TEST_CC=gcc "$t/log_full.sh" "$vn2" "$repo/original" ;;
        log_interop|log_pair)
            source=$name; [ $name = log_pair ] && source=log_recovery
            v2/applications/beanstalkd/host/build.sh "$vn2" "$out/queue" &&
            rustc --edition 2024 -D warnings -O "$t/$source.rs" -o "$out/$name" &&
            if [ $name = log_pair ]; then "$out/$name" "$upstream" "$out/queue"; else "$out/$name" "$out/queue" "$upstream"; fi ;;
        log_account) CC=clang "$t/log_account.sh" "$repo/original" "$vn2" ;;
        legacy)
            sudo apt-get update -qq && sudo apt-get install -y -qq libevent-dev > /dev/null &&
            git clone --quiet --depth 1 --branch v1.4.6 https://github.com/beanstalkd/beanstalkd.git "$out/old" &&
            test "$(git -C "$out/old" rev-parse HEAD)" = b4dbe7ec2ac6193c262b49cfdaede31a1af0e5f5 &&
            printf '%s\n' '#define VERSION "1.4.6"' '#define HAVE_STDINT_H 1' > "$out/config.h" &&
            printf '%s\n' '#include <stdio.h>' '#include <event.h>' '#define ev_callback ev_evcallback.evcb_cb_union.evcb_callback' > "$out/compat.h" &&
            (cd "$out/old" && gcc -include ../compat.h -std=gnu11 -I .. $(pkg-config --cflags libevent) -O2 beanstalkd.c binlog.c conn.c job.c ms.c net.c port.c \
                pq.c primes.c prot.c tube.c util.c $(pkg-config --libs libevent) -o ../legacy) &&
            "$t/log_tubes.sh" "$vn2" "$upstream" "$out/legacy" ;;
        *) "$t/$name.sh" "$vn2" "$upstream" ;;
    esac
    code=$?
    echo "== $name: exit $code after $((SECONDS - begin)) s"
    [ $code = 0 ] || failed="$failed $name"
done
echo "failed:${failed:- none}"; [ -z "$failed" ]
