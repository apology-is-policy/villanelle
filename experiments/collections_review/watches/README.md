# Waiting on several tubes

In the pinned server (`25085c5f`), `ms_take` in `ms.c` chooses a
waiting client at a cursor. It fills the gap with the last client
and advances the cursor. In `prot.c`, the worker must leave every
other tube it watches too. A named withdrawal does not advance a
cursor. Changing either rule changes who gets the next job.

The [single tube study](../waiters/) measured those operations
separately. Here every worker already has a list of tubes. Each
withdrawal or delivery removes one client from all its lists
and immediately registers it again on all of them.

* [Scan](line.rails) takes a client directly by cursor. Search
  the other lists for that client, or all lists for a cancellation.
* [Direct](positions.rails) gives each tube an array indexed
  by client slot. Every move of a last client repairs one index.
* [Linked](watch.rails) stores the position beside the tube
  in each watch. A waiting entry pairs the client with the
  ordinal of that watch. A move repairs the position through
  the pair. Every watch uses one more word and every waiting
  entry uses one more word than in scan.

## Reproduce

Use two compiler paths, an empty output directory and this
working directory.

```sh
python3 -B events.py
python3 -B check.py "$vn2"
python3 -B test_compare.py
python3 -B measure.py "$prior" "$out/first" --trials 14
python3 -B measure.py "$vn2" "$out/second" --trials 14
python3 -B compare.py "$out/first" "$out/second"
```

[The independent replay](events.py) checks every choice and
the final order, cursors, counts, scan lengths and tail moves.
Each timed program checks a digest of the selections and final
lists against [the trace generator](measure.py). The small native
cases also cover invalid inputs. [The comparison](compare.py)
recomputes each median and checks the allocation reports.
It rejects missing trials and inconsistent results.

On 18 December 2026 on an M2, the two V2 compilers emitted
identical LLVM IR (219,261 bytes). Clang 21 used `-O3 -flto`
and Rust 1.97.1 used `-C opt-level=3`. Both ran the same
4,096 operations per call. Each run shuffled 366 configurations
in both languages for fourteen rounds of five calls. Discard
round zero and take the median of the other thirteen rounds.
Allocation counts use separate builds. The measurements exclude
process startup, trace decoding, tasks, timers and sockets.

## Time

The cycle starts after all clients are registered. It ends
before the final check and destruction. The full call includes
all three steps. Each time pair below gives microseconds per
cycle in the first and second runs.

A shape gives clients, tubes and watches per client. Spread
watches start at the client number modulo the tube count.
A shared shape puts everyone on tube zero and spreads the
remaining watches over the other tubes. Take chooses a
pseudorandom tube. Default always delivers on tube zero.
Mixed replaces one delivery in sixteen with a named
cancellation. Withdraw only cancels.

| Shape | Operation | Scan | Direct | Linked |
|---|---|---:|---:|---:|
| 4,096 / 1 / 1 | Take | 21.8 / 21.6 | 23.0 / 21.8 | 27.2 / 27.0 |
| 32 / 2 / 2 | Mixed | 105.6 / 106.4 | 72.2 / 73.0 | 68.6 / 70.0 |
| 1,024 / 8 / 2 | Mixed | 271.2 / 274.4 | 66.0 / 68.0 | 62.6 / 60.0 |
| 4,096 / 8 / 8 | Take | 2,732.8 / 2,726.4 | 209.2 / 207.8 | 163.2 / 164.8 |
| 4,096 / 512 / 2 shared | Take | 2,322.8 / 2,305.4 | 72.6 / 73.8 | 85.8 / 85.0 |
| 4,096 / 512 / 2 shared | Default | 71.0 / 70.2 | 112.8 / 114.4 | 59.0 / 61.2 |
| 4,096 / 512 / 2 shared | Withdraw | 2,699.2 / 2,679.6 | 108.2 / 113.8 | 58.4 / 58.4 |

In the first cycle comparison linked won 28 workloads,
direct 27 and scan five. Direct and linked tied once.
In the second linked won 29, direct 27 and scan five.
Counting the full call, linked won 40, direct 16 and scan
five in each run. These are counts of the smallest medians.
Small differences can change order between runs.

## Storage and movement

For 4,096 clients sharing tube zero and one other watch
among 512 tubes, the second run on take gave the following
costs. Times are V2 / Rust in microseconds. The two languages
agreed on all three allocation columns in both runs.

| Layout | Cycle | Full call | Allocations | Peak bytes | Requested bytes |
|---|---:|---:|---:|---:|---:|
| Scan | 2,305.4 / 2,357.2 | 2,439.2 / 2,552.9 | 5,156 | 311,744 | 475,808 |
| Direct | 73.8 / 84.3 | 2,810.8 / 2,989.6 | 10,788 | 17,101,248 | 34,038,336 |
| Linked | 85.0 / 86.3 | 222.4 / 234.6 | 5,156 | 508,800 | 722,464 |

No cycle allocated. Scan examined 7,094,333 positions in this
case and 14,891 when every delivery came from tube zero. On
take, all three made 7,909 tail moves. At this width that is
63,272 bytes of client numbers in scan and direct or 126,544
bytes of pairs in linked. These counts exclude index repairs,
registration and any copies inside the allocator.

Direct loses space when many small lists each need to cover
a high client number. When all 4,096 clients watch all eight
tubes, its peak is 885,184 bytes against 1,147,136 for linked
and 622,848 for scan.

## Comparison with Rust

The largest cycle ratios in the second run were 1.49 for
scan on eight clients withdrawing on one tube, 1.53 for
direct on default with 1,024 clients and 128 tubes and 1.23
for linked on default with 4,096 clients and 512 tubes.
The last two had a shared watch and one more watch each.
In that last case V2 took 61.2 µs and Rust 49.6 µs.

The optimized V2 loops inline removal and keep a division
for cursor reduction in all three implementations. The Rust
loops also divide. The linked V2 loop moves a pair together
but checks the departing watch again before marking it
vacant. A next experiment is to keep the membership checks
and test whether the second lookup can be avoided.

## Choice for the port

On 18 December 2026 the author chose to store the position
on each watch. A waiting entry points back to the client and
the ordinal of its watch. This bounds withdrawal work by the
number of watches and keeps storage proportional to actual
memberships. Scanning saves space and wins the simple
one-tube delivery. This is a study of waiting lists alone.
[Registration in the port](../../../v2/applications/beanstalkd/waiting_lines.rails)
checks each destination before publishing the entries.
