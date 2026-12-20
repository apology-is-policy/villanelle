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

From this directory, with two paths to `vn2` and an empty output
directory, run the following on a 64-bit target.

```sh
rustc --edition 2021 -D warnings --test service.rs -o "$out/tests"
"$out/tests"
python3 -B test_check.py
python3 -B check.py "$vn2"
python3 -B test_measure.py
python3 -B test_compare.py
python3 -B measure.py "$prior" "$out/first" --trials 14 --repetitions 5
python3 -B measure.py "$vn2" "$out/second" --trials 14 --repetitions 5
python3 -B compare.py "$out/first" "$out/second"
```

The two compilers emitted identical LLVM modules (1,124,642 bytes).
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

## Results

Times below are microseconds for 4,096 operations. The two numbers in
each cell are the medians of the two experiments. The first three
columns identify the population, order and interval.

| Waiting / clients | Order and action | Interval | Direct | Boxed | Packed | Rust packed |
|---|---|---|---:|---:|---:|---:|
| 64 / 4,096 | Random send | Operations | 98.0 / 98.8 | 155.2 / 151.6 | 95.6 / 98.0 | 121.3 / 120.9 |
| 64 / 4,096 | Random send | Full | 113.6 / 115.4 | 173.6 / 172.6 | 111.4 / 110.6 | 144.3 / 141.9 |
| 4,096 / 4,096 | Random send | Operations | 159.2 / 161.4 | 264.8 / 289.2 | 160.8 / 160.8 | 185.2 / 184.1 |
| 4,096 / 4,096 | Random send | Full | 334.8 / 333.4 | 522.2 / 500.8 | 336.2 / 332.0 | 395.3 / 394.4 |
| 64 / 65,536 | Random send | Full | 687.8 / 698.0 | 322.0 / 327.4 | 191.0 / 197.8 | 294.9 / 292.5 |
| 64 / 1,024 | Hot move | Operations | 49.2 / 49.0 | 86.6 / 85.2 | 28.6 / 27.2 | 87.1 / 85.7 |
| 1,024 / 4,096 | Round move | Operations | 54.2 / 55.2 | 85.4 / 85.2 | 41.0 / 40.8 | 66.9 / 67.4 |

Packed had the lowest Villanelle median outright on 54 and 58 of 72
workloads for the operations alone and on 55 and 62 for the full call.
Direct won 17 and 13, then 15 and 9 respectively. The rest were ties.
Packed took less time than the Rust packed implementation in every
pair here. Rust direct can still take less time than either packed
implementation. It took 30.8 and 29.2 µs on the last row.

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
