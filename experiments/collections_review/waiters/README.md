# Which client receives a job?

The original [waiting set](https://github.com/beanstalkd/beanstalkd/blob/25085c5f/ms.c)
uses an index into a vector. To take a client, reduce the index
modulo the length, move the last client into the vacancy and
advance the index. Keep it even on empty. A withdrawal by a
different tube or the end of a wait moves the last client into
the vacancy too, without advancing. These rules reproduce [three
successive rounds over TCP](../../../v2/applications/beanstalkd/README.md#which-waiter-receives-a-job).

In [process_queue](https://github.com/beanstalkd/beanstalkd/blob/25085c5f/prot.c#L390-L481)
the original also searches the winning tube after the take
removed its client. That search must miss. All three layouts
here leave it out.

## What one call does

The program fills one tube. For 4,096 steps it removes one client
and registers that same client again. The three workloads deliver
at every step, withdraw a named client every sixteenth step, or
withdraw a named client every step. The driver prepares the trace
outside the timer. Odd words register a client, positive even
words withdraw it and zero delivers a job.

The input, result checks and Rust comparison are common to

- **Scan**, a vector of client slots, searched only for withdrawals.
- **Direct**, the same vector with a second vector giving the position
  of each slot up to the largest one seen. A removal clears its slot
  and updates the position of a client moved in from the tail.
- **Ordered**, the same vector with positions in an ordered map of
  current waiters. The map never supplies the delivery order.

The digest observes every removal, the final cursor and the remaining
line. The [trace check](events.py) separately verifies the client
numbers, moves and search lengths. The [native check](check.py)
runs 105 smaller cases on all four binaries, including invalid input.
Timing includes initialization, growth, operations and destruction.
It excludes startup, trace decoding, sockets, timers and task wakeups.

## Reproduce

From this directory with absolute paths to the previous and current
V2 compilers and a fresh output directory, run

```sh
python3 -B events.py
python3 -B check.py "$vn2"
python3 -B measure.py "$prior" "$out/first" --trials 14
python3 -B measure.py "$vn2" "$out/second" --trials 14
python3 -B compare.py "$out/first" "$out/second"
```

On 18 December 2026 on an M2, the two compilers emitted identical
LLVM IR (111,113 bytes). Clang 21 used `-O3 -flto` and Rust 1.97.1
used `-C opt-level=3`. Each run shuffled 117 configurations in both
languages. Discard round zero and take the median of thirteen rounds
of five calls each. Allocation counts come from separate calls.
The comparison recomputes every median and checks counts across
the two runs. It detected 28 changes, including missing trials,
changed peaks and a second use of the same input directory.

## Results

Each time pair gives microseconds per call in V2, first and second
runs. Dense slots start at one in the input. Sparse slots end at
65,536 with equal spacing. The same layout won each workload twice.
Scan won 21 of 39, direct 18. The ordered map won none.

| Waiters | Departures | Scan | Direct | Ordered |
|---|---|---:|---:|---:|
| 64 dense | Mixed | 18.6 / 18.4 | 20.4 / 19.4 | 320.6 / 308.6 |
| 128 dense | Mixed | 21.8 / 20.8 | 20.0 / 20.0 | 362.8 / 347.8 |
| 1,024 dense | Deliver | 20.2 / 19.8 | 24.0 / 23.0 | 469.2 / 464.4 |
| 1,024 dense | Mixed | 65.0 / 65.0 | 25.0 / 24.2 | 490.4 / 471.6 |
| 1,024 dense | Withdraw | 796.6 / 769.4 | 22.2 / 21.6 | 595.6 / 593.2 |
| 8 sparse | Withdraw | 38.6 / 38.4 | 49.6 / 48.6 | 197.8 / 183.4 |
| 4,096 sparse | Withdraw | 2,983.0 / 2,981.8 | 62.6 / 62.0 | 891.0 / 858.8 |

Here are the second run's costs for 4,096 withdrawals with 1,024
dense waiters. Memory columns give V2 / Rust. Counts and bytes
agreed between runs for each implementation.

| Layout | V2 µs | Rust µs | Allocation calls | Peak bytes | Requested bytes |
|---|---:|---:|---:|---:|---:|
| Scan | 769.4 | 794.8 | 9 / 9 | 8,192 / 8,192 | 16,352 / 16,352 |
| Direct | 21.6 | 18.0 | 18 / 18 | 16,384 / 16,384 | 32,704 / 32,704 |
| Ordered | 593.2 | 876.1 | 47 / 423 | 41,016 / 43,424 | 51,208 / 99,776 |

All three make 4,093 logical tail moves, or 32,744 bytes of slot
values at this width. Scan examines 2,087,021 slots. At eight
sparse waiters the peak in V2 falls to 64 bytes for scan and
192 for ordered, but direct uses 524,352 bytes per tube. The
model does not count internal tree movement or allocator copies.

There are remaining gaps to Rust. The largest second-run ratios
for scan, direct and ordered were respectively 1.40 on withdrawals
at one waiter, 1.27 on withdrawals at 128 dense waiters and 1.31
on delivery at 64 dense waiters. In optimized IR the scan and
direct loops inline search and removal. The direct loop still
checks capacity and stores a sentinel at each new slot during
growth. Ordered calls into the tree for removal and reinsertion.
The next comparison should keep a position on each watch and
measure the extra indirection when the last client moves. The
server's representation remains open.
