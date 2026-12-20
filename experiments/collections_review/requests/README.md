# Requests waiting for jobs

**Decision of 18 December 2026.** Pack the requests in a vector. Keep
the position of each live request on the client and the client's slot
on the row. When the last row moves into a gap, update its client's
position. An inactive client needs one word for the position. The
vector can retain its capacity after a burst.

The pinned C server (`25085c5f`) keeps a watch set and a reserved
list header in each connection (`dat.h`, `Conn`). The [watch
study](../watches/) covers which client to choose. This study asks
where to keep that client's ledger and sender while the worker holds
the receiver. The sender must be used or abandoned. A vector gives
us a way to consume every outstanding sender on shutdown.

## Work

Each [request](request.rails) has the server's waiting type, one
synthetic deadline in an owned vector and one live channel. Retain the
receiver on the worker side. Each step takes the selected request out,
checks the owner and deadline, then does one of three things.

* Move retains both ends of the channel.
* Abandon closes the sender and creates another pair.
* Send delivers an empty reply and creates another pair.

Restore the request before the next step. On exit check the occupied
slots and vacancies and send a final reply to every remaining receiver.
Observe the owner digest in order and the sum of all remaining owners.
The [Rust implementation](service.rs) uses two handles to a shared
single-threaded cell. Both sides include managing the channels. No
scheduling, real job movement or socket I/O is timed.

* [Direct](direct.rails) reserves a whole entry for every client,
  even an idle one. Swap the selected slot with the last, pop the
  entry, then push and swap back. Rust takes an `Option` in place.
* [Boxed](boxed.rails) reserves a smaller slot. Taking out the request
  consumes the box. Replacing it allocates a new one.
* [Packed](packed.rails) moves the last row into the gap and appends
  the replacement. Rust uses `swap_remove`.

## Reproduce

From this directory, set `release` and `debug` to two builds of `vn2`
with qualified unpacking. Set `vn2` to the release build and `out`
to an empty directory on a 64-bit target.

```sh
rustc --edition 2021 -D warnings --test service.rs -o "$out/tests"
"$out/tests"
python3 -B test_check.py
python3 -B check.py "$vn2"
python3 -B test_measure.py
python3 -B test_compare.py
python3 -B measure.py "$release" "$out/first" --trials 14 --repetitions 5
python3 -B measure.py "$debug" "$out/second" --trials 14 --repetitions 5
python3 -B compare.py "$out/first" "$out/second"
```

The two builds emitted identical LLVM modules (1,121,154 bytes).
Before qualified unpacking, the module had 1,124,642 bytes. For
the original pair of reports, use `compare.py --before-unpacking`
with both directories. That checks the original 9,294 certificates.
The current program has 9,278.
The [common harness](../../v2_measure.py) built Villanelle with
Clang 21 at `-O3 -flto` and Rust 1.97.1 at `-C opt-level=3`.
Both runs on an M2 took place between local suite runs. In each
experiment, take the median of 13 interleaved rounds after one warmup.
Each round averages five calls. Separate builds count allocations.
A resize counts as a request for the entire new capacity. The peak
is the greatest increase in live requested bytes during the interval.

Both native implementations and both counted builds matched 432
examples each. These include unknown operations and attempts to take
a vacant slot. The [measurement](measure.py) uses 24 traces of 4,096
operations each, including sequential and concentrated visits as well
as pseudorandom ones. It measures the operations alone and the full
call with construction and teardown. Each run produced 12,096 timings
and 432 pairs of medians. All allocation profiles agreed with the
[separate calculation](compare.py).

## Results after qualified unpacking

Times below are microseconds for 4,096 operations. The two numbers in
each cell are the medians of the two experiments. The first three
columns identify the population, order and interval.

| Waiting / clients | Order and action | Interval | Direct | Boxed | Packed | Rust packed |
|---|---|---|---:|---:|---:|---:|
| 64 / 4,096 | Random send | Operations | 109.0 / 106.4 | 164.4 / 166.6 | 104.8 / 107.4 | 134.3 / 134.3 |
| 64 / 4,096 | Random send | Full | 127.2 / 124.2 | 186.4 / 187.6 | 117.4 / 116.6 | 154.9 / 152.3 |
| 4,096 / 4,096 | Random send | Operations | 143.4 / 154.6 | 231.8 / 232.4 | 142.4 / 145.2 | 199.4 / 208.0 |
| 4,096 / 4,096 | Random send | Full | 336.8 / 343.0 | 522.6 / 536.8 | 336.2 / 348.8 | 439.5 / 442.6 |
| 64 / 65,536 | Random send | Full | 697.8 / 712.6 | 347.2 / 343.8 | 207.6 / 215.4 | 321.9 / 320.4 |
| 64 / 1,024 | Hot move | Operations | 54.0 / 51.0 | 94.2 / 96.0 | 29.4 / 30.6 | 93.4 / 93.6 |
| 1,024 / 4,096 | Round move | Operations | 59.0 / 58.6 | 94.4 / 93.4 | 45.2 / 45.4 | 73.4 / 75.6 |

Packed had the lowest Villanelle median on 56 of 72 workloads
for the operations alone in both runs. For the full call it led
on 57 and 61. Direct led on the rest. Packed took less time than
the Rust packed implementation in every pair here. Rust direct
took 33.3 µs in both runs on the last row.

Before qualified unpacking the full random send with 64 clients
waiting among 4,096 took 111.4 and 110.6 µs for packed storage.
Every allocation profile stayed the same across the two studies.
The runs took place at different times, so the timing change cannot
be attributed to the syntax change alone.

For 64 waiting among 4,096 clients, the full random send costs were
as follows. The peak for packed storage rose above direct storage at
full occupancy, 1,179,744 bytes against 1,146,976. Both full-occupancy
send times were close. The population is fixed during each call, so
these peaks do not predict retained memory after a larger population.

| Storage | Allocations | Peak bytes | Requested bytes |
|---|---:|---:|---:|
| Direct | 4,240 | 340,576 | 1,061,536 |
| Boxed | 8,400 | 82,968 | 837,024 |
| Packed | 4,245 | 50,784 | 481,920 |
| Rust packed | 4,245 | 45,144 | 443,040 |

## Remaining costs

The optimized arm64 direct loop still exchanges data on both sides
of the call that handles a request, using paired loads and stores
for an 80-byte slot. On the round move above, that is 8,184 exchanges
of distinct slots in Villanelle. Packed makes 4,096 such exchanges.
Neither loop allocates during those moves. For the hot trace the
counts are 8,178 and 508. These are counts of logical exchanges.
Actual memory bus traffic was not measured.

The boxed loop still frees the old allocation and requests 72 bytes
for each replacement, even on a move. That costs 294,912 requested
bytes during the operations alone, against 262,144 in Rust. Both use
4,096 allocations. In both packed and direct storage a new channel
costs 96 bytes against Rust's 88. One deadline in Villanelle also
retains a four-entry allocation against Rust's single entry.

For the next comparison, measure the live worker path through a burst
and its drain. Check how much row capacity remains, how often the last
row actually moves and how long a client waits to receive a job. A
separate experiment could isolate the two direct swaps by bringing
the outgoing slot to the end only once and restoring a replacement
without a second exchange.
