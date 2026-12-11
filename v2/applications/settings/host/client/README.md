# Settings retry-client connection and timer host

This opt-in adapter implements the retry policy's asynchronous `connect`, `close` and `sleep` operations for a client of the local settings service. Pass the exact advertised host `127.0.0.1` and the selected port to `connect`. Other host strings return `unreachable` before opening a socket. A zero connection timeout returns `timed_out`. A successful connect transfers one nonblocking socket to the Rails caller. Consuming `close` or fault release drops it. Withdrawing an unselected connect closes the socket still held by its pending operation.

Timers use a monotonic deadline. A zero delay is ready immediately. The full `u32` millisecond range is accepted. A pending timer can be withdrawn by the scheduler, and a process signal can select its ordinary `cancelled` result. The host shares the server's poll loop and wake pipe. The embedding program supplies its ready-task and root-cancellation callbacks and can bracket the run with `loopback_signals_install` and `loopback_signals_restore`.

Run the generated Rails and native lifecycle checks from the repository root:

```sh
v2/applications/settings/host/client/smoke.sh v2/target/debug/vn2
```

Set `SANITIZE=1` for AddressSanitizer. The smoke compares the generated host operation slots with those of `docs/v2/corpus/programs/retry_client.txt`, then compares an outbound connection result with an independent local TCP probe, observes accepted peers and EOF, and checks cancelled connections and timers and a withdrawn long wait. A separate control returns `ECONNREFUSED` once at the socket-open boundary and checks `refused` through the same generated caller. The outbound host is selected with the loopback Cargo crate's `client` feature. Compile `adapter.c` with the generated `client.h` and link `../loopback/signals.c` and the resulting static library. The request and response exchange is a separate host operation.
