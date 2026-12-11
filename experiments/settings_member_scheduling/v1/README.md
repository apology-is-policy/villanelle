# Frozen v1 two-client regression

The first client opens a loopback connection and sends the first 12 bytes of a valid GET. After 200 ms, a second client sends its complete GET. The native regression requires that the second client receive `200 {}` in under one second while the first request still lacks its suffix. It then completes the first request, checks its own `200 {}` and waits for the server to report `completed`. [Frozen regression](../../../tests/settings_http.rs#L1119) · [Frozen request server](../../../applications/settings/server.vn)

The checked-in settings sources and regression at `2e4c4707efb7527446d8dad03ebe370e8ee0d210` have the same git objects as `v1-final`. Installed vnc 0.306.0 linked them with an existing matching macOS arm64 settings adapter. Five fresh launches of each optimization level produced the following elapsed times for the complete second client, from connect through final response close.

| LLVM optimization | Fast-client milliseconds |
| --- | --- |
| O0 | 7.613, 2.528, 2.368, 2.425, 2.321 |
| O2 | 2.933, 12.971, 7.331, 2.371, 2.438 |

All ten runs received both complete responses in the required order, found the port closed after exit, and left the nonexistent settings file absent. Cleanup evidence here is observable socket closure and process completion. The test did not instrument internal resource counts. An older, unversioned executable found at `applications/settings/build/main` failed the strict test. A separate diagnostic run of that binary took 1908.213 ms for the fast client and the slow client received 408. Its revision is unknown. Use the rebuilt frozen source for v1 comparisons. [Captured timings, byte identities and diagnostics](results.json)

From the repository root, set `VNC` to the installed v1 compiler and `SETTINGS_ADAPTER` to its matching platform adapter pack. The frozen program and real sockets are used by both runs.

```sh
out=$(mktemp -d)
"$VNC" --version
"$VNC" check applications/settings/main.vn --json
"$VNC" build applications/settings/main.vn --entry serve --backend llvm \
    --adapter-pack "$SETTINGS_ADAPTER" --out "$out/server-o0"
"$VNC" build applications/settings/main.vn --entry serve --backend llvm --release \
    --adapter-pack "$SETTINGS_ADAPTER" --out "$out/server-o2"
python3 experiments/settings_member_scheduling/v1/replay.py "$out/server-o0"
python3 experiments/settings_member_scheduling/v1/replay.py "$out/server-o2"
```

The independent replay also checks the HTTP version, content length, declared connection close, body, absence of stderr, and that the listener rejects a new connection after exit. For observations from an unidentified older executable, `--diagnostic` prints its individual replies and time without asserting the one-second threshold. [Driver](replay.py)
