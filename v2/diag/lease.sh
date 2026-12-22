#!/bin/bash
# usage: lease.sh ORIGINAL_DIR QUEUE RUNS   Runs each client against each server and counts the runs that fail.
set -u; t=$(mktemp -d); make -s -C "$1" USE_SYSTEMD=no >/dev/null 2>&1; port=21300
for c in cross_lease copy_lifetime stall reader cross_tube tube_lifetime cross_watch; do rustc --edition 2024 v2/applications/beanstalkd/tests/$c.rs -o "$t/$c" 2>/dev/null
  for s in original port; do bad=0
    for ((i=0;i<$3;i++)); do port=$((port+1))
      if [ $s = original ]; then "$1/beanstalkd" -l 127.0.0.1 -p $port -z 8388608 >/dev/null 2>&1 & else "$2" -l 127.0.0.1 -p $port -z 8388608 >/dev/null 2>&1 & fi
      p=$!; for ((k=0;k<50;k++)); do (exec 3<>/dev/tcp/127.0.0.1/$port) 2>/dev/null && break; sleep 0.05; done
      timeout 60 "$t/$c" 127.0.0.1:$port > "$t/out" 2>&1 || { bad=$((bad+1)); grep -m1 -A3 panicked "$t/out" | tr '\n' ' ' | cut -c1-220; echo; }
      kill -TERM $p; wait $p 2>/dev/null
    done; echo "$c $s: $bad of $3 runs fail"; done; done
