# Two settings clients in one V2 task set

A complete second client waited for a partial first request when the first client ran its receive inside a named boundary. The explicit member await served the second client before the first finished its headers. Both calls used a real TCP listener, the same generated two-member task set and the same settings HTTP dispatch. The first client sent 12 bytes and paused for 200 ms, matching the V1 test. The second sent a complete GET, with a 1.15 s observation window before the first was allowed to send its remaining headers. The test read and validated the entire response, including status, body, content length and connection close. [Frozen requirement](https://github.com/apology-is-policy/villanelle/blob/2e4c4707efb7527446d8dad03ebe370e8ee0d210/tests/settings_http.rs#L1119)

| V2 form | Fast GET completed before slow headers | Fast completion, milliseconds |
| --- | ---: | ---: |
| Synchronous named boundary, nested `run receive` | 0/3 | 1,151.66–1,151.67 |
| Member `await receive`, then synchronous post-read boundary | 3/3 | 0.164–0.232 |
| Member `await receive`, `await send` and `await finish`, separate typed failure path | 3/3 | 0.252–0.301 |

All forms exercised an additional test target that raised a request fault. The slow socket then received one 500 with body `Internal server error`; the fast socket still received the expected `200 {}`. The task set drained, the listener was released, a reconnect failed, and the process exited with status zero. The first two forms put faulting dispatch under a named boundary retaining the connection. In the third form the application matches an explicit fault trigger or a typed failure result and transfers the socket into a synchronous emergency boundary. That form preserves the tested failure cases but its protection depends on recognizing the failure. The post-read alternative still runs small sends and finishes synchronously. These probes measure slow receive, and do not exercise a backpressured sender. [Initial run](https://github.com/apology-is-policy/villanelle/actions/runs/48820312410) · [Three forms, six oracle/erased runs and instrumented native repeats](https://github.com/apology-is-policy/villanelle/actions/runs/48821017554)

The original [E-Run]/[E-Turn] rules give turns only to the innermost run. An outer task set therefore cannot serve a sibling while a nested receive is pending. A defined `await` stays in the same task and yields before entry. An external await parks only that task. Cancellation can still propagate into a nested run. An escaping member fault withdraws the owner's pending operation and stops siblings. Stop releases live fault-releasable resources and runs no contingency. In these frozen rules [W10] prohibits `await` in a named boundary. A direct substitution of `await` in the protected work was refused with [W10]. [Frozen core](https://github.com/apology-is-policy/villanelle/blob/2e4c4707efb7527446d8dad03ebe370e8ee0d210/docs/v2/core.md#L1072)

The frozen V1 native settings application passed the two-client order at O0 and release in ten trials. A separate core-only example exercises an outer connection owner with a lexical recovery loop, including a sibling, cancellation and faults before and after sending. It was checked with the oracle and erased interpreter. [V1 reproduction and raw results](v1/README.md) · [Core recovery examples and rejection cases](lexical/README.md)

From the repository root, build a `vn2` for the frozen checkout, then run the ordinary build and client. For instrumented execution set `SANITIZE=1` on the build and `ASAN_OPTIONS=detect_leaks=1` on the client invocation. The frozen program and host sources are at `2e4c4707efb7527446d8dad03ebe370e8ee0d210`, the initial fixture is at `79e336235bf7f976307595f599132df90ea097ba`, and the three-path fixture is at `1df697bfe35ea686eacfd93e4ce0da6eae2080ac`.

```sh
cargo build --manifest-path v2/Cargo.toml --locked --release --bin vn2
study=experiments/settings_member_scheduling
cli=$PWD/v2/target/release/vn2
"$cli" test "$study/probe.rails"
v2/applications/settings/host/build.sh --server "$study/probe.rails" "$study/driver.c" "$cli" "$PWD/settings-study"
python3 -B "$study/clients.py" ./settings-study
```

[Initial times](two-paths.csv) · [Three-path times](three-paths.csv) · [Instrumented times](three-paths-asan.csv)
