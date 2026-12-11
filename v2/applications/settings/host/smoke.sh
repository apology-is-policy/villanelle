#!/usr/bin/env bash
set -euo pipefail
host=$(cd "$(dirname "$0")" && pwd)
vn2=${1:-vn2}
tmp=$(mktemp -d)
trap 'rm -rf "$tmp"' EXIT
"$host/build.sh" --storage-smoke "$vn2" "$tmp/smoke"
mkdir "$tmp/data"
(cd "$tmp/data" && "$tmp/smoke")
"$host/build.sh" "$vn2" "$tmp/settings"
python3 "$host/test_cli.py" "$tmp/settings" "$tmp/data"
python3 "$host/test_json.py" "$tmp/settings" "$tmp/data"
python3 "$host/test_serve.py" "$tmp/settings" --compiler "$vn2"
"$host/client/fetch_smoke.sh" "$vn2" "$tmp/settings"
"$host/build.sh" --http-smoke "$vn2" "$tmp/http-smoke"
mkdir "$tmp/http-data"
(cd "$tmp/http-data" && "$tmp/http-smoke")
python3 "$host/test_status_edits.py" "$vn2" "$tmp"
python3 "$host/test_emit_flush.py" "$vn2" "$tmp"
"$host/loopback/smoke.sh" "$vn2"
"$host/client/smoke.sh" "$vn2"
"$vn2" test "$host/combined.rails"
"$vn2" check "$host/combined.rails" --certificates > "$tmp/combined.cert"
"$vn2" validate "$tmp/combined.cert"
"$host/build.sh" --server "$host/combined.rails" "$host/combined_smoke.c" "$vn2" "$tmp/combined"
mkdir "$tmp/combined-data"
(cd "$tmp/combined-data" && "$tmp/combined")
python3 "$host/test_network_report.py" "$tmp/combined" "$tmp/combined-data"
"$host/build.sh" --server "$host/../server.rails" "$host/server_exchange.c" "$vn2" "$tmp/exchange"
python3 "$host/test_exchange.py" "$tmp/exchange"
"$host/build.sh" --server "$host/combined.rails" "$host/network_data.c" "$vn2" "$tmp/network-data"
python3 "$host/test_network_data.py" "$tmp/network-data"
