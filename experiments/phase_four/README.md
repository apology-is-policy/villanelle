# The kernels of phase 4 on Linux

Phase 4 of the [plan](../../docs/redesign-plan.md) ends when the compiled code of
every kernel under `experiments/` takes at most 1.2 times as long as the same
algorithm and representation in optimized Rust (the author's choice of
3 December 2026). Until 22 December 2026 that was measured on one Apple M2 only. This
directory has the measurement on Linux, what it found (finding RB38 of the
[review](../../docs/v2/review.md)), and the two tools.

- `exit.py` runs each kernel's own `measure.py` and tabulates the cases that the exit
  rests on. The program is linked once.
- `places.py` times chosen cases with the code at four places, 0, 16, 32 and 48 bytes
  modulo 64, since a loop's speed can depend on where a linker puts it (RB37).

## Result

Run [51131233108](https://github.com/apology-is-policy/villanelle/actions/runs/51131233108)
of 22 December 2026: twelve GitHub-hosted machines, Clang 18.1.3, Rust 1.97.1, seven
rounds of each case. Each cell has the geometric mean of the ratios to Rust and the
worst one. The number of machines stands under the processor.

| Kernel | Cases | EPYC 7763 (5) | EPYC 9V74 (1) | Xeon 6975P-C (3) | Xeon 8370C (1) | Neoverse-N2 (2) |
| --- | ---: | --- | --- | --- | --- | --- |
| `ordered_bounds` | 75 | 0.80, 1.10 | 0.81, 1.13 | 0.87, 1.01 | 0.82, 1.02 | 0.67, 0.97 |
| `first_match` | 16 | 0.65, 0.82 | 0.64, 0.81 | 0.87, 0.99 | 0.83, 1.18 | 0.91, 1.01 |
| `owned_fold` | 10 | 1.00, 1.18 | 1.02, 1.18 | 1.02, **1.23** | 1.04, 1.16 | 1.02, 1.18 |
| `partition` | 7 | 0.75, 0.97 | 0.72, 1.01 | 0.84, 1.16 | 0.73, 0.97 | 0.77, 1.01 |
| `stable_ordering` | 9 | 0.99, **1.21** | 1.01, 1.15 | 0.97, 1.15 | 0.97, 1.09 | 0.93, 1.04 |
| `sequence_storage` | 4 | 0.72, 1.05 | 0.71, 1.05 | 0.74, 1.06 | 0.77, 0.99 | 0.88, 1.12 |
| `ordered_maps` | 36 | 0.67, 1.15 | 0.66, 1.19 | 0.69, 0.99 | 0.70, 1.16 | 0.69, 0.94 |
| `coroutines` | 20 | 0.32, 0.87 | 0.33, 0.75 | 0.33, 0.77 | 0.33, 0.77 | 0.38, 1.00 |

Two of the 2,124 ratios are over 1.2, each on one machine of several of its kind:

- `owned_fold`, `overflow-2/256`, 1.234 on one of three Xeon 6975P-C. It is a call
  that ends at its second value and takes 2.2 nanoseconds.
- `stable_ordering`, `same sorted/1024`, 1.209 on one of five EPYC 7763. It is one walk
  over 1,024 records, and its time depends on the place of the code in both languages:
  over the five machines our mean of four places is 0.97 to 1.17 times Rust's.

[Every case](exit.csv).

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

## The sort of reversed records, open

`stable_ordering` on 1,024 records in reverse order (`same reverse/1024`) took 1.31 to
1.34 times Rust's time on three EPYC 9V45, one link each (`51068905224`,
`51124800669`). None of the twelve machines above has that processor. One of the next
ten had it, and there the mean of four places is 1.23. On the other AMD and Intel
processors it is 1.01 to 1.18.

The cause is in our loops. A merge pass walks to the end of a run and then computes
several addresses from that end. A pass of LLVM just before code generation (loop
strength reduction) gives the walk a running value for each of those addresses. The
loop has 15 instructions, where Rust's has 9. The loops that merge and insert have such
values too.

With that pass switched off for our module alone (`-Wl,-mllvm,-disable-lsr`), means of
four places over Rust's, Clang 18, run
[51133238662](https://github.com/apology-is-policy/villanelle/actions/runs/51133238662):

| Processor (machines) | reverse | without the pass | mixed | without | random | without |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| EPYC 9V45 (1) | **1.23** | 1.06 | 1.06 | 0.89 | 1.06 | 0.97 |
| EPYC 9V74 (2) | 1.17, 1.18 | 0.97, 0.98 | 1.01 | 0.88 | 0.98, 0.99 | 0.97, 0.98 |
| EPYC 7763 (2) | 1.10 | 0.99 | 0.95, 0.96 | 0.89 | 1.00 | 0.94 |
| Xeon 8573C (1) | 1.01 | 0.86 | 0.91 | 0.79 | 0.97 | 0.91 |
| Xeon 6975P-C (4) | 1.01 | 0.85 | 0.92 | 0.78 | 0.91 | 0.85 |

Clang 22 gives the same picture ([every place and machine](sort.csv)). A host compiles
the module with its own flags, so the flag is no repair. The next experiment is to
write the end of a loop so that the pass leaves the loop alone, and to time every
kernel and the library's sort with it.

## Not measured

- The Apple M2 since `take` changed. Its results in the kernels' own directories are of
  2 to 9 December 2026. Of two hosted Apple machines one was cancelled. The other is
  virtual, and its trials of one case lie up to three times apart in both languages, so
  nothing is taken from them (`51132600731`).
- The Xeon 8370C and the EPYC 9V45 at four places for `partition` and the rotation with
  the weights.

## Reproducing

```sh
python3 -B experiments/phase_four/exit.py run PATH/TO/vn2 OUT
python3 -B experiments/phase_four/exit.py table OUT
python3 -B experiments/phase_four/places.py OUT new=PATH/TO/vn2,clang -- "partition:kept full/4096"
```

`places.py` needs Linux and `lld`. It compares several compilers in one run: name each
with its `vn2` and its `clang`.
