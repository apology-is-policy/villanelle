# The kernels of phase 4 on Linux

Phase 4 of the [plan](../../docs/redesign-plan.md) ends when the compiled code of
every kernel under `experiments/` takes at most 1.2 times as long as the same
algorithm and representation in optimized Rust (the author's choice of
3 December 2026). Until 22 December 2026 that was measured on one Apple M2 only. This
directory has the measurement on Linux, what it found (finding RB38 of the
[review](../../docs/v2/review.md)), the M2 measured again (RB39), and the tools.

- `exit.py` runs each kernel's own `measure.py` and tabulates the cases that the exit
  rests on. The program is linked once.
- `places.py` times chosen cases with the code at four places, 0, 16, 32 and 48 bytes
  modulo 64, since a loop's speed can depend on where a linker puts it (RB37).
- `roots.py` scans one map with its root at every position in a page (RB39), and `scans.py` counts the slow
  processes of a scan in many settings.

## Result

GitHub-hosted machines, 22 December 2026, Clang 18.1.3, Rust 1.97.1, seven rounds of
each case, one link. Seven kernels were timed on 24 machines, in the runs
[51131233108](https://github.com/apology-is-policy/villanelle/actions/runs/51131233108)
and [51155615701](https://github.com/apology-is-policy/villanelle/actions/runs/51155615701).
The compiler changed between the two, but not in the code of these seven. The sort was
timed on 26 machines with the code that it has now (`51147823939`, `51154355135` and
`51155615701`). Each cell has the geometric mean of the ratios to Rust, the worst one,
and the number of machines.

| Kernel | Cases | EPYC 7763 | EPYC 9V45 | EPYC 9V74 | Xeon 6975P-C |
| --- | ---: | --- | --- | --- | --- |
| `ordered_bounds` | 75 | 0.80, 1.10 (5) | 0.86, **1.32** (3) | 0.81, 1.13 (6) | 0.87, 1.02 (4) |
| `first_match` | 16 | 0.65, 0.82 (5) | 0.69, 1.02 (3) | 0.63, 0.82 (6) | 0.87, 0.99 (4) |
| `owned_fold` | 10 | 1.00, 1.18 (5) | 0.98, 1.08 (3) | 1.02, 1.18 (6) | 1.02, **1.23** (4) |
| `partition` | 7 | 0.75, 0.97 (5) | 0.76, 1.12 (3) | 0.72, 1.01 (6) | 0.83, 1.16 (4) |
| `sequence_storage` | 4 | 0.72, 1.05 (5) | 0.67, 1.05 (3) | 0.71, 1.06 (6) | 0.73, 1.06 (4) |
| `ordered_maps` | 36 | 0.67, 1.15 (5) | 0.61, **1.21** (3) | 0.66, 1.19 (6) | 0.69, 0.99 (4) |
| `coroutines` | 20 | 0.32, 0.87 (5) | 0.33, 0.78 (3) | 0.33, 0.75 (6) | 0.33, 0.78 (4) |
| `stable_ordering` | 9 | 0.94, **1.21** (3) | 0.99, 1.15 (5) | 0.96, **1.25** (7) | 0.92, 1.06 (4) |

| Kernel | Xeon 6973P-C | Xeon 8370C | Xeon 8573C | Neoverse-N2 |
| --- | --- | --- | --- | --- |
| `ordered_bounds` | – | 0.82, 1.02 (1) | 0.86, 1.02 (1) | 0.67, 0.99 (4) |
| `first_match` | – | 0.83, 1.18 (1) | 0.63, 0.76 (1) | 0.91, 1.01 (4) |
| `owned_fold` | – | 1.04, 1.16 (1) | 1.03, **1.24** (1) | 1.03, **1.21** (4) |
| `partition` | – | 0.73, 0.97 (1) | 0.84, 1.03 (1) | 0.77, 1.01 (4) |
| `sequence_storage` | – | 0.77, 0.99 (1) | 0.80, 1.02 (1) | 0.87, 1.12 (4) |
| `ordered_maps` | – | 0.70, 1.16 (1) | 0.67, 1.18 (1) | 0.69, 0.94 (4) |
| `coroutines` | – | 0.33, 0.77 (1) | 0.33, 0.78 (1) | 0.38, 1.00 (4) |
| `stable_ordering` | 0.93, 1.06 (2) | – | 0.94, 1.12 (1) | 0.89, 1.02 (4) |

12 of the 4,266 ratios are over 1.2:

- **A lookup in a map of 512 texts, repaired since.** `ordered_maps`, `lookup 512 tree`,
  took 1.20 to 1.21 on all three EPYC 9V45, and as the mean of four places 1.17 to 1.20 on
  the EPYC 9V74 and the Xeon 8573C. It takes 1.00 to 1.04 on the EPYC 9V45 now
  ([the order of two texts](#the-order-of-two-texts)). With keys of the type `u32` the same
  lookup took 0.50 to 0.67 already.
- **Sorted records.** `stable_ordering`, `same sorted/1024`, 1.21 to 1.25 on three
  machines. It is one walk over 1,024 records, whose time depends on the place of the
  code in both languages. The mean of four places is 0.94 to 1.11 on 30 machines.
- **Calls of one to three nanoseconds.** `owned_fold`, `empty` at 1.21 and 1.24 and
  `overflow-2/256` at 1.23, and three searches in an empty vector at 1.22 to 1.29 on two
  EPYC 9V45. At four places the first is 1.06 to 1.18 on four machines and the second
  0.97 to 1.09 on twelve. The searches take 0.69 to 0.82 on two other processors, and 1.01
  to 1.09 on seven EPYC 9V45 ([every place](searches.csv)).
- **One search in a million values**, `first_equal/1048576-random`, 1.32 on one EPYC
  9V45, and 1.14 and 0.95 on the two others. At four places it takes 0.95 to 1.03 on seven.

`ordered_maps` and `coroutines` were timed again on 23 December with the code that they have
now, on 13 machines of six processors, five of them EPYC 9V45 (`51208287689`). None of the 728
ratios is over 1.2, and the highest is 1.05.

[Every case](exit.csv), and [the cases at four places](hidden.csv), the last two runs in
it, `51155615701` and `51157261169`.

## What had to be found first

The first runs had many more cases over 1.2. Three causes were in the measurement:

- **The link.** The harness linked with `-flto`. Its last passes leave a copy of the
  index at the end of a loop, and the loop then keeps an index where an ordinary
  compilation steps a pointer. `first_match` took 1.31 to 1.41 times Rust's time over
  4,096 values. With `-flto=thin`, whose last passes are the ordinary ones, it takes at
  most 1.18.
- **The first touch of a page.** The driver keeps each result, and its record is larger
  than Rust's. Both sides touch that memory before the timer starts now.
- **Another algorithm.** `partition` gives back the rest of its source where it stops.
  The Rust baseline moved that rest to a vector of its own. The baseline `kept` gives it
  back as well, and the exit compares with that. In the same way `ordered_maps` is
  compared with its own tree in Rust, `tree.rs`.

One was in compiled code: the branches of `take`.

## Three forms of `take`

A loop that consumes a vector takes its first element and goes on with the rest, a tail
of the same buffer. The old code chose the capacity of the rest by a select. The new
code asks first whether the vector is a tail, and gives both branches weights. The form
between them has the same branches without weights.

Means of four places over Rust's, with Clang 18, from the lowest machine to the highest:

| Processor | `partition`, old | no weights | weights | rotation by `take`, old | no weights | weights |
| --- | --- | --- | --- | --- | --- | --- |
| EPYC 7763 | 1.13 to 1.17 | 1.09 to 1.14 | 0.95 to 0.97 | 1.12 to 1.17 | 1.36 to 1.41 | 1.12 to 1.15 |
| EPYC 9V74 | 1.01 to 1.03 | 1.17 to 1.20 | 0.98 to 1.00 | 1.14 to 1.16 | 1.38 to 1.39 | 1.16 to 1.18 |
| Xeon 6973P-C | 1.26 | 1.09 | 1.10 | 1.20 | 0.93 | 0.98 |
| Xeon 6975P-C | 1.29 to 1.31 | 1.12 to 1.13 | 1.11 to 1.12 | 1.20 to 1.24 | 0.97 to 0.98 | 0.96 to 0.99 |
| Xeon 8370C | 0.85 | 0.89 | – | 1.20 | 1.38 | – |
| Xeon 8573C | 1.12 to 1.13 | – | 0.99 to 1.00 | 1.21 to 1.22 | – | 1.10 to 1.12 |
| Neoverse-N2 | 0.64 to 0.65 | 0.66 | 0.65 | 0.96 to 1.00 | 0.86 | 0.83 to 0.86 |

`partition` is a complete partition of 4,096 values and the rotation is of 4,096 values.
A dash was not measured.

- **Without weights** LLVM set the path of a tail apart, and each element took three
  jumps. The rotation lost 15 to 20 % on three processors. This form was rejected.
- **With weights** no mean is over 1.2 on 20 machines. The worst is 1.198, the rotation
  on an EPYC 9V74 with Clang 22, where the old form took 1.15 to 1.17.
- **Weights on the growth of `push` as well** were rejected. They took the gain of the
  rotation on the Neoverse-N2 back (0.95 and 0.96 against 0.83 to 0.86), and every loop that pushes would
  have changed.

[Every form, case, place and machine](take_forms.csv), from the runs `51126037320`,
`51127594297` and `51128865022` on 27 machines.

## The sort of reversed records

`stable_ordering` on 1,024 records in reverse order (`same reverse/1024`) took 1.23 to
1.27 times Rust's time on four EPYC 9V45, as the mean of four places, and up to 1.34
with one link. On the other x86-64 processors it took 1.00 to 1.18.

The cause was in our loops. A merge pass walks to the end of a run and then computes
several addresses from that end. A pass of LLVM just before code generation (loop
strength reduction) gave the walk a running value for each of those addresses. The loop
had 15 instructions, where Rust's has 9. With the pass switched off for our module
(`-Wl,-mllvm,-disable-lsr`) the case took 1.06 on the EPYC 9V45
([every place and machine](sort.csv), run
[51133238662](https://github.com/apology-is-policy/villanelle/actions/runs/51133238662)).
A host compiles the module with its own flags, so the flag is no repair.

The compiler now puts the place where such a walk stops through an empty piece of
assembly, which gives back what it was given. No instruction comes of it. LLVM no longer
knows that the loop counted the value, and the walk has 6 instructions. The rule takes
an integer of the width of an address if every round of the loop changes it by a
constant and a control gives it as a result (oracle, section 16.649).

Means of four places over Rust's, before and after, with Clang 18:

| Processor | machines | reverse | after | mixed | after | random | after |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| EPYC 9V45 | 2 | 1.24 to 1.27 | 1.02 | 1.06 to 1.08 | 0.85 | 1.06 to 1.07 | 1.01 to 1.02 |
| EPYC 9V74 | 2 | 1.17 to 1.18 | 0.98 | 1.01 | 0.86 | 0.99 | 0.94 |
| EPYC 7763 | 3 | 1.10 to 1.12 | 0.93 to 0.95 | 0.95 to 0.96 | 0.81 to 0.82 | 1.00 | 0.94 |
| Xeon 6975P-C | 3 | 1.01 to 1.02 | 0.90 | 0.92 | 0.80 | 0.91 | 0.87 |
| Xeon 6973P-C | 2 | 1.00 to 1.01 | 0.90 | 0.92 | 0.80 | 0.91 | 0.87 |
| Neoverse-N2 | 2 | 1.07 | 0.90 | 0.86 to 0.87 | 0.72 | 0.95 | 0.89 |

Three more EPYC 9V45 and five more EPYC 9V74 were timed with the new code alone: 1.02 to
1.03 and 0.98 to 0.99 on reversed records. The library's sort takes 0.98 to 1.04 of the
time that it took on the 14 machines of the table (means by pattern and machine).

Two wider rules were rejected:

- **Every integer of that width that a path takes out of a loop.** The sort gained as
  much (`51138176727`, ten machines). But `find` of `first_match`, which gives a reference
  to the element it found, went from 0.99 to 1.32 on two Xeon 6975P-C, from 1.00 to 1.44
  on two Neoverse-N2 and from 0.50 to 0.76 on four AMD machines. And the library's sort
  took 9 to 20 % longer on AMD and a Xeon 8573C, on inputs that make it merge.
- **Every integer that a control gives as a result**, whether the loop counts it or not
  (`51146022307`, `51147823939`). A binary search stops at such a value too. Hiding it
  made LLVM choose the next half by a branch, and `lower_bound/8-random` went from 0.78
  to 1.95.

## The order of two texts

A lookup in a map of 512 texts was the one case that stayed over 1.2 on every machine of a
processor. Each comparison asked whether there are bytes to compare, called `memcmp`, and
branched again on its answer. The loop of the search read the address of its key again for
every text. Compiled code now calls `memcmp` for every pair and takes the order of the
lengths, if it needs it, without a branch, as Rust does (oracle, section 16.657).

Means of four places over Rust's, `lookup 512 tree`, with Clang 18:

| Processor | machines | before | one path | weighted | guarded |
| --- | ---: | ---: | ---: | ---: | ---: |
| EPYC 9V45 | 7 | 1.16 to 1.17 | 1.03 to 1.04 | 1.11 to 1.13 | 1.11 to 1.13 |
| EPYC 9V74 | 8 | 1.16 to 1.19 | 1.04 to 1.06 | 1.08 to 1.11 | 1.13 to 1.15 |
| EPYC 7763 | 4 | 1.15 | 1.04 | 1.08 | 1.12 |
| Xeon 8573C | 3 | 1.17 | 1.04 | 1.04 | 1.04 |
| Xeon 6975P-C | 5 | 0.98 to 0.99 | 0.94 to 0.95 | 0.88 | 0.94 |
| Neoverse-N2 | 5 | 0.87 | 0.93 to 0.94 | 0.98 | 0.87 |
| Neoverse-V3 | 1 | 0.89 | 0.91 | – | – |

Both rejected forms branch after `memcmp`, with a weight. Without one LLVM makes the same
code of it as of the select. "Guarded" also asks first whether there are bytes to compare.
The highest mean of the seven cases that were timed is 1.07 with one path, 1.13 with the
weighted form, 1.15 with the guarded one and 1.19 before.

One path costs the Arm machines something. On the Neoverse-N2 `lookup 64` went from 0.73 to
0.89 and `lookup 32768` from between 0.87 and 0.90 to between 0.96 and 0.98.

[Every form, case, place and machine](texts.csv), from the runs `51190995215`, `51206585306` and
`51207474519`.

## On an Apple M2

The machine of the first measurement, 22 December 2026, Apple Clang 21, Rust 1.97.1,
seven rounds of each case, one link, other programs running beside it
([every case](m2.csv)). "Before" is the compiler without the rule for walks (`25fa4aef`).

| Kernel | Cases | Mean | Worst | Mean before | Worst before |
| --- | ---: | ---: | ---: | ---: | ---: |
| `ordered_bounds` | 75 | 0.93 | 1.09 | 0.93 | 1.09 |
| `first_match` | 16 | 0.94 | 1.02 | 0.95 | 1.02 |
| `owned_fold` | 10 | 1.00 | 1.04 | 0.99 | 1.01 |
| `partition` | 7 | 0.85 | 1.12 | 0.84 | 1.14 |
| `stable_ordering` | 9 | 0.83 | 0.99 | 0.86 | 0.98 |
| `sequence_storage` | 4 | 0.83 | 1.03 | 0.83 | 1.03 |
| `ordered_maps` | 36 | 0.76 | **6.18** | 0.76 | **6.37** |
| `coroutines` | 20 | 0.47 | 0.90 | 0.47 | 0.94 |

One case was over 1.2, with both compilers: the scan of a map of 32,768 `u32` keys. A
process scanned at 1.5 or at 13 to 15 ns an entry and kept its speed. In the 14 trials of
the two compilers it was slow in 10, and Rust's scan took 2.0 to 2.4 ns in all of them.
The same program has both speeds. Which one a process gets depends on the addresses that the
heap gives it: another length of the program's path or another number of repetitions
changes the count.

The compiled loop read the header of the map again for every entry, since nothing told
LLVM that the search for the next leaf leaves it alone. With `noalias readonly` written
by hand on the borrowed map none of 48 processes was slow, against 21 of 48 without it,
and the median of the fast ones went from 2.04 to 1.71 ns. With 16,384 entries 2 of 48
were slow either way, which that did not explain.

**Since 23 December 2026** the compiler writes the two words, except where a cell can be written
through the borrow (oracle, section 16.656). `ordered_maps` was timed three times since, and
`coroutines` once, whose scheduler and frames have changed too (oracle, sections 16.658 and 16.660). The
lines "batch 630", "batch 640" and "batch 650" of [m2.csv](m2.csv) have every case:

| Run | Kernel | Cases | Mean | Worst |
| --- | --- | ---: | ---: | ---: |
| 23 December, a compile beside a part of it | `ordered_maps` | 36 | 0.68 | 1.04 |
| 24 December, a copy on another core beside a part of it | `ordered_maps` | 36 | 0.74 | **6.03** |
| the same | `coroutines` | 20 | 0.45 | 0.91 |
| 24 December, after the repair below, a small test beside it | `ordered_maps` | 36 | 0.69 | 1.00 |

The worst case of the second run is the scan of 32,768 `u32` keys again. It took 0.60 of Rust's time on the 23rd. On the 24th
all seven of its processes were slow, at 12.5 to 13.2 ns an entry. The compiler makes the same instructions for this
program on both days. Between them the machine was started again. The other 35 cases are at 1.02 or less. In the
third run the scan takes 0.605 of Rust's time, and all seven of its processes 1.22 to 1.46 ns an entry.

### Where the slow speed came from

Found and repaired on 24 December 2026 (oracle, section 16.661). `entry_at` keeps in the root of a map which leaf
it reached last: the leaf's address, the position of its first entry and its number of entries. The
last two are read for every entry, and they stood 8 and 16 bytes into the root. An Arm processor
reads both with one instruction, `ldp x8, x9, [root, #8]`. An allocator gives multiples of 16, so with the
root 16 bytes before the end of a page that read crosses the page, for every entry. All addresses of a
process follow from the history of its heap, so a process has one speed throughout, and the length of the
program's path or the number of repetitions can change it.

`roots.py` copies the root of one map to every eighth byte of a page of 16 KiB, 2,048 positions:

| Compiler | Entries | Median, ns an entry | Slow positions | ns an entry there |
| --- | ---: | ---: | --- | ---: |
| before | 16,384 | 2.16 | `0x3ff0` | 24.8 |
| before | 32,768 | 2.50 | `0x3ff0` | 21.0 |
| before | 65,536 | 2.32 | `0x3ff0` | 19.5 |
| now | 16,384 | 1.71 | `0x3ff8` | 18.9 |
| now | 32,768 | 2.01 | `0x3ff8` | 21.1 |
| now | 65,536 | 2.31 | `0x3ff8` | 19.1 |

Other programs ran beside it, so read the times as the size of the difference and no more. The system
also counts the cycles of a process, which other programs disturb less. By them a slow entry takes 42 to 45
and the others 3.6 to 5.3 in the mean. The position and the length come first in the root now. The one slow
position left is no multiple of 16, so no root stands there.

On nine hosted Linux machines, two EPYC and two Xeon processors and the Neoverse-N2, no position is slow with either
compiler, and none of the 32 cases of the maps with `u32` keys changed by more than 1 % in the mean of the machines
(`51579660873`).

In two of the settings where many processes had been slow, 32,768 entries with 127 and 128 repetitions and the
shortest path, 36 of 40 were slow with the compiler before `noalias readonly`, 16 of 40 with the one after it
and none of 40 now, by their cycles.

That explains or corrects what this directory said before:

- The instructions were the same on the fast and the slow day. The addresses were not.
- `noalias readonly` did not remove the cause: the same position is slow with it. Why fewer processes
  met the position in the settings that were tried was not looked for.
- More than 5 ns an entry does not show the slow speed while other programs run. One process in this
  search took 10.3 ns by the clock and no more cycles than the fast ones. So the counts in
  [m2_scans.csv](m2_scans.csv) that were taken beside other programs may hold such processes, and Rust's ten are
  among those.

In the assembly of the 13 kernels no other loop reads such a pair through a pointer. Four loops of the
maps read one from their own stack, where one position in 1,024 crosses a page too. The assembly of the Rust
baselines has the same.

## Not measured

- An Apple machine other than that M2. Of two hosted ones one was cancelled. The other
  is virtual, and its trials of one case lie up to three times apart in both languages,
  so nothing is taken from them (`51132600731`).
- The Xeon 8370C and the EPYC 9V45 at four places for `partition` and the rotation with
  the weights.

## Reproducing

```sh
python3 -B experiments/phase_four/roots.py before=PATH/TO/vn2 now=PATH/TO/vn2
python3 -B experiments/phase_four/scans.py OUT.csv 12 before=PROGRAM now=PROGRAM rust=PROGRAM
python3 -B experiments/phase_four/exit.py run PATH/TO/vn2 OUT
python3 -B experiments/phase_four/exit.py table OUT
python3 -B experiments/phase_four/places.py OUT new=PATH/TO/vn2,clang -- "partition:kept full/4096"
```

`places.py` needs Linux and `lld`. It compares several compilers in one run: name each
with its `vn2` and its `clang`.
