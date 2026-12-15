# Bytes read as text: `as_text` against `from_utf8`

A timing of the built-in operation `as_text` (core, [E-AsText]; oracle
sections 16.216 and 16.218), which the author chose on 14 December 2026
for the port of `beanstalkd` (plan, phase 5). It is no kernel of the exit
of phase 4.

## What is measured

`validate.rails` has one control: it reads the bytes lent as text and
gives their number, or the number of the bytes before the first that is
part of no scalar. Compiled code calls `@vn2_utf8_prefix`, which the
compiler emits from `v2/src/codegen/utf8_prefix.ll`. Since 15 December
2026 (oracle section 16.218) it tests sixteen bytes for a high bit, then
thirty-two at a time while none has one, then sixteen once more, then one
at a time; it reads a scalar of two bytes by its first byte, and one of
three or four by its first two bytes as one number and the others by one
mask. `validate.rs` calls `std::str::from_utf8` and gives the length of
the text or `valid_up_to` of the error. Neither asks for storage.

Both read the same bytes, made scalar after scalar by one generator. A
case is a pattern and a number of bytes (16, 256, 4,096, 65,536):

- `ascii`: every scalar of one byte;
- `latin`: one scalar in eight of two bytes, the others of one;
- `cjk`: every scalar of three bytes;
- `emoji`: every scalar of four bytes;
- `mixed`: scalars of one to four bytes in equal shares;
- `late`: every scalar of one byte, and the last byte `FF`, which is part
  of no text, so the call gives `invalid` with the number before it.

Since 15 December `latin` and `mixed` are also measured at 1,048,576
bytes: every call of a run reads the same bytes, and at 65,536 bytes some
processors have learned the widths of the scalars from the calls before
(see "What the figures do not say").

`measure.py` checks the alternative and the number of every call of both
against Python's decoder, counts the allocations of one call (none), and
times the calls as `experiments/v2_measure.py` does: clang `-O3 -flto` for
the module with its C driver, rustc `-C opt-level=3`, 13 interleaved
trials, the first discarded, medians. A case of fewer bytes is called more
often, so that every run reads 131,072,000 bytes.

```sh
python3 -B experiments/bytes_as_text/measure.py VN2 RESULTS
```

## Result

The validator of oracle section 16.218, beside the one before it (`first`
below): in each session both are built from one tree and measured in turn
on one machine, two rounds each. A hosted run draws its processors, so no
session has every machine; the adopted validator was measured on six pairs
of processor and compiler (15 December 2026, rustc 1.97.1 everywhere;
Apple clang 21.0.0 on the Apple M2, where other jobs ran, load 3 to 9).
[`results/variants.csv`](results/variants.csv) has every case of every
round of every variant, and `variants/table.py` prints it as tables.

Time of a call of compiled Villanelle over the time of Rust's, first
round (the second differs by 0.05 at most; the Neoverse-N2 of the other
hosted session agrees with this one within 0.02; bold: more than 1.05):

| Case | Apple M2 | Neoverse-N2, Clang 18 | EPYC 9V45, Clang 18 | EPYC 9V45, Clang 15 | EPYC 7763, Clang 18 | EPYC 7763, Clang 15 |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| `ascii` 16 | 0.629 | 0.802 | 0.451 | 0.457 | 0.580 | 0.527 |
| `ascii` 256 | 0.677 | 0.721 | 0.421 | 0.469 | 0.500 | 0.500 |
| `ascii` 4,096 | 0.579 | 0.575 | 0.425 | 0.416 | 0.520 | 0.525 |
| `ascii` 65,536 | 0.495 | 0.567 | 0.609 | 0.666 | 0.509 | 0.501 |
| `latin` 16 | 0.964 | 0.884 | 0.665 | 0.669 | 0.819 | 0.833 |
| `latin` 256 | 0.845 | 0.901 | 0.827 | 0.837 | 0.808 | 0.806 |
| `latin` 4,096 | 0.875 | 0.925 | 0.876 | 0.887 | 0.813 | 0.831 |
| `latin` 65,536 | 1.042 | 0.862 | 0.881 | 0.851 | 0.915 | 0.947 |
| `cjk` 16 | 0.797 | 0.823 | 0.628 | 0.614 | 0.658 | 0.606 |
| `cjk` 256 | 0.765 | 0.905 | 0.774 | 0.763 | 0.756 | 0.640 |
| `cjk` 4,096 | 0.731 | 0.903 | 0.761 | 0.762 | 0.751 | 0.627 |
| `cjk` 65,536 | 0.729 | 0.894 | 0.766 | 0.761 | 0.749 | 0.625 |
| `emoji` 16 | 0.864 | 0.898 | 0.673 | 0.828 | 0.813 | 0.845 |
| `emoji` 256 | 0.861 | 0.949 | 0.885 | **1.077** | 0.981 | 0.979 |
| `emoji` 4,096 | 0.847 | 0.953 | 0.902 | **1.182** | 0.998 | 0.999 |
| `emoji` 65,536 | 0.831 | 0.942 | 0.897 | **1.178** | 1.002 | 0.999 |
| `mixed` 16 | 0.986 | 0.954 | 0.867 | 0.864 | 0.762 | 0.812 |
| `mixed` 256 | 1.018 | 0.996 | 0.840 | 0.902 | 0.877 | 0.921 |
| `mixed` 4,096 | 1.007 | 0.954 | 0.896 | 0.933 | 0.804 | 0.858 |
| `mixed` 65,536 | 0.899 | 0.885 | 0.472 | 0.818 | 0.846 | 0.857 |
| `late` 16 | 1.027 | 0.974 | 0.803 | 0.783 | 1.045 | **1.051** |
| `late` 256 | 0.869 | 0.882 | 0.642 | 0.628 | 0.699 | 0.685 |
| `late` 4,096 | 0.640 | 0.595 | 0.439 | 0.441 | 0.544 | 0.542 |
| `late` 65,536 | 0.496 | 0.577 | 0.659 | 0.643 | 0.506 | 0.503 |
| `latin` 1,048,576 | 0.961 | 0.933 | 0.931 | 0.932 | 0.924 | 0.947 |
| `mixed` 1,048,576 | 0.896 | 0.875 | 0.896 | 0.899 | 0.877 | 0.873 |
| Geometric mean | 0.804 | 0.840 | 0.704 | 0.751 | 0.753 | 0.741 |

The validator before it and this one in the same session, as the least
and the greatest of both rounds (`first` → adopted; the session of each
row is the name in `results/variants.csv`):

| Machine and session | Geometric mean | Worst | `emoji`, 256 to 65,536 | `ascii`, 256 to 65,536 | `ascii` 16 | `latin` 1,048,576 | `mixed` 1,048,576 |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| Apple M2, `apple-m2-e` | 0.94 → 0.80 | 1.08 → 1.06 | 0.99 to 1.04 → 0.83 to 0.86 | 0.89 to 1.03 → 0.49 to 0.68 | 0.63 to 0.65 → 0.63 to 0.64 | 0.93 to 0.94 → 0.96 to 0.97 | 0.88 to 0.89 → 0.89 to 0.90 |
| Neoverse-N2, Clang 18, `run-49452981396` | 0.96 → 0.84 | 1.29 → 1.00 | 1.23 to 1.29 → 0.94 to 0.95 | 0.83 to 0.90 → 0.56 to 0.72 | 0.80 → 0.80 | 0.91 to 0.92 → 0.93 to 0.94 | 0.87 → 0.87 to 0.88 |
| Neoverse-N2, Clang 18, `run-49454999071` | 0.96 → 0.84 | 1.29 → 0.99 | 1.23 to 1.29 → 0.94 to 0.95 | 0.84 to 0.89 → 0.57 to 0.73 | 0.80 → 0.80 | 0.91 to 0.92 → 0.93 | 0.87 → 0.87 |
| EPYC 9V45, Clang 18, `run-49452981396` | 0.91 → 0.70 | 1.41 → 0.93 | 1.28 to 1.41 → 0.89 to 0.91 | 0.58 to 0.92 → 0.39 to 0.61 | 0.46 to 0.48 → 0.45 to 0.46 | 0.91 to 0.92 → 0.93 | 0.92 → 0.90 |
| EPYC 9V45, Clang 15, `run-49454999071` | 0.84 to 0.85 → 0.75 | 1.19 → 1.20 | 1.08 to 1.19 → 1.08 to 1.20 | 0.61 to 1.02 → 0.42 to 0.67 | 0.53 → 0.46 to 0.47 | 0.91 to 0.92 → 0.93 to 0.94 | 0.91 → 0.90 to 0.91 |
| EPYC 7763, Clang 18, `run-49454999071` | 0.89 → 0.75 | 1.33 → 1.04 | 1.28 to 1.33 → 0.98 to 1.00 | 0.54 to 0.74 → 0.50 to 0.52 | 0.58 → 0.58 | 0.97 → 0.92 | 0.91 to 0.92 → 0.88 |
| EPYC 7763, Clang 15, `run-49452981396` | 0.84 → 0.74 | 1.17 → 1.05 | 1.13 to 1.17 → 0.98 to 1.00 | 0.56 to 0.74 → 0.50 to 0.53 | 0.53 → 0.53 | 0.94 → 0.95 | 0.89 → 0.87 to 0.88 |

- **Scalars of four bytes**, the gap that the first validator left on the
  Neoverse-N2 (1.23 to 1.29 times Rust's time): 0.94 to 0.95 there, 0.89
  to 0.91 on the EPYC 9V45 with Clang 18 (1.28 to 1.41 before), 0.98 to
  1.00 on the EPYC 7763 with either compiler (1.13 to 1.33). **On the EPYC
  9V45 with Clang 15 they take 1.08 to 1.20 times Rust's time, as before**
  (1.08 to 1.19): an open gap, below.
- Letters alone, 256 bytes and more: 0.39 to 0.73 of Rust's time on every
  machine (0.54 to 1.03 before); 16 letters take what they took, or less
  (0.45 to 0.80).
- Two cases are slower than before by more than 3% in both rounds of a
  session, both of mixed widths at 65,536 bytes. On the Apple M2 a call of
  `latin` takes 58.0 to 59.4 µs where it took 55.5 to 56.5 (sessions
  `apple-m2-d` and `apple-m2-e`, the medians of four rounds each); Rust's
  median lies between 55.7 and 61.7 µs in the same eight rounds, so the
  ratio is 0.99 to 1.06 where it was 0.91 to 0.99. On the EPYC 9V45 with
  Clang 15 `mixed` takes 0.80 to 0.82 where it took 0.57 to 0.58. At
  1,048,576 bytes `latin` moves by 0.05 less to 0.03 more and `mixed` by
  0.04 less to 0.01 more.

Nanoseconds for a byte on the Apple M2, session `apple-m2-e`, first round
of each:

| Pattern and bytes | `first` | Adopted | Rust |
| --- | ---: | ---: | ---: |
| `ascii` 65,536 | 0.029 | 0.015 | 0.031 |
| `latin` 65,536 | 0.863 | 0.886 | 0.850 to 0.942 |
| `cjk` 65,536 | 0.526 | 0.397 | 0.545 |
| `emoji` 65,536 | 0.445 | 0.376 | 0.447 to 0.452 |
| `mixed` 65,536 | 1.915 | 1.872 | 2.082 to 2.102 |
| `late` 65,536 | 0.029 | 0.015 | 0.031 |
| `latin` 1,048,576 | 1.017 | 1.046 | 1.085 to 1.089 |
| `mixed` 1,048,576 | 2.115 | 2.153 | 2.390 to 2.403 |

## What was tried

After the first validator (`variants/first.ll`) took 1.24 to 1.29 times
Rust's time for scalars of four bytes on a Neoverse-N2, both were
disassembled on a hosted Arm machine (run 49446622223): for a scalar of
four bytes the validator runs 29 instructions and takes 4 branches, and
`from_utf8` 31 instructions, 5 branches and a load from a table; yet on
that processor a scalar takes 2.01 ns in the first and 1.57 ns in the
second. The counts do not say why, and the cause was not found by
reading. Variants were timed instead. Each is a file of `variants/` that
replaces `v2/src/codegen/utf8_prefix.ll` before `vn2` is built:

```sh
cp experiments/bytes_as_text/variants/NAME.ll v2/src/codegen/utf8_prefix.ll
(cd v2 && cargo build --release --bin vn2 && cargo test --release --test as_text)
python3 -B experiments/bytes_as_text/measure.py v2/target/release/vn2 RESULTS
git checkout v2/src/codegen/utf8_prefix.ll
```

More machines showed more gaps of the first validator than the one that
began this: on a Neoverse-V3, letters at 4,096 bytes and more, with an
`FF` after them or without, take 1.35 to 1.39 times Rust's time; on an
EPYC 9V45 with Clang 18, scalars of four bytes 1.27 to 1.43 and `mixed`
at 256 and 4,096 bytes 1.15 to 1.24; on an EPYC 7763, scalars of four
bytes 1.12 to 1.17 with Clang 15 and 1.28 to 1.33 with Clang 18, where 16
letters before an `FF` take 1.15 to 1.17.

| Variant | What it changes | Measured | Verdict |
| --- | --- | --- | --- |
| `ranges` | A scalar of three or four bytes: the first two bytes as one number against the bounds of the table's row, the others by one mask, where `first` chooses two bounds for the second byte by the first and tests each later byte alone | Four bytes: Neoverse-N2 0.94 to 0.96, EPYC 9V45 0.89 to 0.91, EPYC 7763 with Clang 18 0.98 to 1.00, Apple M2 0.82 to 0.88. But the loop of letters, whose IR is that of `first`, lies 8 bytes later in the Arm code and takes longer: letters at 4,096 bytes and more 0.92 to 0.95 on the Neoverse-N2 (0.83 to 0.88) and 1.22 to 1.59 on the Neoverse-V3 (1.37 to 1.38), where `mixed` at 65,536 bytes takes 1.16 to 1.19 (0.94 to 0.96). With Clang 15 on the EPYC 7763 four bytes stay at 1.12 to 1.17 | Not adopted alone; its tests of three and four bytes are in the adopted validator |
| `branches` | The second byte by a branch on the first, as `from_utf8` does | Four bytes: 1.05 to 1.10 on the Neoverse-N2, 0.91 to 0.97 on the EPYC 9V45, 0.99 to 1.00 on the Apple M2 | Rejected: the gap stays |
| `wide` | `ranges`, and letters as sixteen, then thirty-two at a time, then sixteen once | Letters at 4,096 bytes and more: 0.82 to 0.84 on the Neoverse-V3, 0.52 to 0.54 on the EPYC 7763, 0.54 to 0.64 on the Apple M2. But 16 letters take two branches more: 0.81 to 0.82 on the Apple M2 (0.63), 0.63 and 0.68 to 0.69 on the EPYC 7763 (0.53 and 0.58), 0.64 on the Neoverse-V3 (0.55). `mixed` at 65,536 bytes on the Neoverse-V3: 1.21 to 1.24 (0.94 to 0.96) | Rejected: short text is slower |
| `wide2` | `wide` with the tests after the first sixteen in the order of `first`, so that fewer than thirty-two letters take no test more | Apple M2 only: 16 letters 0.73 to 0.74 (0.61 to 0.62), one branch taken more, since the loop of thirty-two lies between the first test and the bytes read one at a time | Rejected |
| `wide3` | `wide2` with branch weights that place the bytes read one at a time after the first sixteen | The tables above | **Adopted** (`utf8_prefix.ll` is this file with its comments) |
| `long3` | The sequences of `first` with the letters of `wide3`: a control | Four bytes as `first` on every machine (Neoverse-N2 1.28 to 1.34, EPYC 9V45 1.28 to 1.43 and 1.08 to 1.19, EPYC 7763 1.28 to 1.33 and 1.14 to 1.17); letters as `wide3` | Shows that the tests of `ranges` close the gap of four bytes, and the loop of thirty-two the gap of letters |

What the sessions show beside the verdicts:

- **Where the code lies changes its time.** The loop of letters of
  `ranges` is the IR of `first` and takes 9% longer on the Neoverse-N2
  and 15% longer on the Neoverse-V3 at 65,536 bytes; the Arm code of each
  is the same in the two hosted sessions, of which one drew the
  Neoverse-N2 and the other the Neoverse-V3. With Clang 15 the path of
  four bytes is nearly the same instructions in `ranges` and in `wide3`
  (one `lea` for an `add`, and the sense of the last branch): on the EPYC
  7763 it takes 1.12 to 1.17 in `ranges` and 0.98 to 1.00 in `wide3`, and
  on the EPYC 9V45 0.94 to 1.07 in `ranges` and 1.08 to 1.20 in `wide3`.
  Neither the IR nor the flags of the measurement (`-O3 -flto`, no
  processor named) fix where a loop begins.
- **65,536 bytes of mixed widths are learned in part.** On the Apple M2 a
  byte of `mixed` takes 0.59 ns at 4,096 bytes, 1.87 at 65,536 and 2.15
  at 1,048,576. The two largest differences between variants are at
  65,536 bytes (`mixed` on the EPYC 9V45: 0.90 in `first` and 0.45 to
  0.56 in `ranges` and `wide3` with Clang 18, 0.57 to 0.58 in `first` and
  0.80 to 0.89 in the others with Clang 15) and are not there at
  1,048,576 (0.89 to 0.94 in all).

`variants/check.c` compares a validator with the table read byte by byte
(Unicode, table 3-7): every first and second byte with sixteen chosen
third and fourth bytes after 0 to 97 letters, cut after one to six bytes,
and letters of every number to 150 at eight alignments with a byte that is
no letter, or a scalar and such a byte, at every position. Each variant,
and the validator of the tree, agrees on all 1,518,868,016 cases; with one
bound of the tree's validator moved by one (`E0 9F` begins three bytes),
40,320 differ.

```sh
sed 's/USIZE/i64/g; s/define internal fastcc i64 @vn2_utf8_prefix/define i64 @prefix/' \
    v2/src/codegen/utf8_prefix.ll > "$TMPDIR/prefix.ll"
clang -O2 experiments/bytes_as_text/variants/check.c "$TMPDIR/prefix.ll" -o "$TMPDIR/check"
"$TMPDIR/check"
```

## The first validator

The figures of the validator before 16.218 (oracle section 16.216,
`variants/first.ll`), as they were recorded on 15 December 2026 before the
variants were timed.

Apple M2, macOS, Apple clang 21.0.0, rustc 1.97.1; another project's job
was running (load 3.6). Time of a call of compiled Villanelle over the
time of Rust's ([summary](results/apple-m2/summary.csv)):

| Pattern | 16 | 256 | 4,096 | 65,536 |
| --- | ---: | ---: | ---: | ---: |
| `ascii` | 0.643 | 0.896 | 1.009 | 0.955 |
| `latin` | 0.960 | 0.852 | 0.898 | 0.936 |
| `cjk` | 0.890 | 0.960 | 0.942 | 0.948 |
| `emoji` | 0.936 | 1.053 | 1.017 | 1.018 |
| `mixed` | 0.974 | 1.014 | 1.006 | 0.869 |
| `late` | 1.030 | 1.009 | 1.077 | 0.976 |

The worst of the 24 ratios is 1.077 (`late` at 4,096 bytes) and their
geometric mean 0.948; nine are above 1. Nanoseconds for a byte at 65,536
bytes:

| Pattern | Villanelle | Rust |
| --- | ---: | ---: |
| `ascii` | 0.029 | 0.031 |
| `latin` | 0.874 | 0.933 |
| `cjk` | 0.522 | 0.550 |
| `emoji` | 0.455 | 0.447 |
| `mixed` | 1.850 | 2.129 |
| `late` | 0.030 | 0.031 |

### Hosted machines, the first validator

The same script on three hosted Linux machines (15 December 2026; the
tree of the commit that added the operation, `eb5be123`, on a branch that
also carried the workflow, which is the commit `f25de7d` of each
`environment.json`; two rounds each, of which the table has the first; the
second differs by 0.03 at most; the Arm machine's `environment.json` has
no name for its processor, which `lscpu` gave as Neoverse-N2): an AMD EPYC 9V74 with Clang
15, the same processor with Clang 18, and an Arm Neoverse-N2 with Clang
18, each with rustc 1.97.1
([Clang 15](results/epyc-9v74-clang-15/round-1/summary.csv),
[Clang 18](results/epyc-9v74-clang-18/round-1/summary.csv),
[Neoverse-N2](results/neoverse-n2-clang-18/round-1/summary.csv)).

| Case | EPYC, Clang 15 | EPYC, Clang 18 | Neoverse-N2 |
| --- | ---: | ---: | ---: |
| `ascii` 16 | 0.534 | 0.600 | 0.803 |
| `ascii` 256 | 0.630 | 0.629 | 0.885 |
| `ascii` 4,096 | 0.700 | 0.700 | 0.857 |
| `ascii` 65,536 | 0.737 | 0.739 | 0.861 |
| `latin` 16 | 0.814 | 0.916 | 0.880 |
| `latin` 256 | 0.920 | 0.967 | 0.913 |
| `latin` 4,096 | 0.872 | 0.889 | 0.928 |
| `latin` 65,536 | 0.849 | 0.861 | 0.904 |
| `cjk` 16 | 0.637 | 0.770 | 0.897 |
| `cjk` 256 | 0.626 | 0.752 | 0.984 |
| `cjk` 4,096 | 0.628 | 0.753 | 0.996 |
| `cjk` 65,536 | 0.625 | 0.751 | 0.991 |
| `emoji` 16 | 0.842 | 0.975 | 1.142 |
| `emoji` 256 | 0.864 | 1.008 | **1.242** |
| `emoji` 4,096 | 0.861 | 1.002 | **1.285** |
| `emoji` 65,536 | 0.859 | 1.001 | **1.280** |
| `mixed` 16 | 0.895 | 0.943 | 0.981 |
| `mixed` 256 | 0.957 | 1.053 | 1.026 |
| `mixed` 4,096 | 0.879 | 1.082 | 0.980 |
| `mixed` 65,536 | 0.818 | 1.042 | 0.874 |
| `late` 16 | 0.889 | 1.072 | 1.005 |
| `late` 256 | 0.771 | 0.842 | 1.004 |
| `late` 4,096 | 0.738 | 0.733 | 0.833 |
| `late` 65,536 | 0.741 | 0.739 | 0.858 |
| Geometric mean | 0.770 | 0.855 | 0.967 |

On the EPYC every ratio is below 1 with Clang 15 and at most 1.082 with
Clang 18. **On the Neoverse-N2, text in which every scalar has four bytes
takes 1.24 to 1.29 times the time of Rust's** at 256 bytes and more, in
both rounds (1.235 to 1.286 in the second), and 1.14 at 16 bytes; every
other case there is at most 1.026. The cause was not read.

## What the figures do not say

- Every call of a run reads the same bytes, so the processor learns the
  widths of the scalars where they are few: on the Apple M2 `mixed` takes
  0.59 ns for a byte at 4,096 bytes, 1.87 at 65,536 and 2.15 at 1,048,576,
  and `latin` 0.43, 0.89 and 1.05, in Rust alike (0.58, 2.08 and 2.40;
  0.49, 0.85 and 1.09). The figures of those two patterns below 1,048,576
  bytes are of bytes read before, not of bytes fresh from a socket, and
  at 65,536 bytes how much is learned differs with the processor and with
  where the code lies.
- A hosted run draws its machines: the adopted validator was measured on
  the Neoverse-N2 twice and on each of the four pairs of an EPYC and a
  compiler once, on one day; the hosted machines are shared, and the
  Apple M2 ran other jobs.
- Not measured: the adopted validator on a Neoverse-V3 and on an EPYC
  9V74, which the first validator was measured on; bytes that are
  ill-formed early, where both return after a few bytes; more than
  1,048,576 bytes; bytes that begin at an odd address (the driver's begin
  where `malloc` puts them; `check.c` compares the answers at eight
  alignments and times nothing).

## Remaining gaps and next experiments

1. **Scalars of four bytes on the EPYC 9V45 with Clang 15: 1.08 to 1.20
   times the time of `from_utf8`**, as with the first validator (1.08 to
   1.19). The same machine code takes 0.98 to 1.00 on the EPYC 7763, and
   Clang 18 on the 9V45 0.89 to 0.91. Next: one test for a scalar of four
   bytes in place of two (the range of the first two bytes and the mask of
   the other three joined in one number that is zero), which takes one
   branch from each scalar, and a reading of where Clang 15 puts the path.
2. **The Neoverse-V3 has not run the adopted validator.** `wide`, which
   has its loops and its tests of sequences, took 0.82 to 0.84 there for
   letters at 4,096 bytes and more (the first validator 1.37 to 1.38) and
   1.21 to 1.24 for `mixed` at 65,536 bytes (the first 0.94 to 0.96,
   `ranges` 1.16 to 1.19). Whether the adopted validator has that, and
   whether 1,048,576 bytes show it, is not known. Next: the same session
   when a hosted run draws that processor.
3. **Sixteen letters before an `FF`: 1.03 to 1.05** on the EPYC 7763 with
   either compiler (the first validator 1.00 to 1.01 with Clang 15 and
   1.15 to 1.17 with Clang 18) and on the Apple M2 (1.02 to 1.04 before).
4. **`latin` on the Apple M2**: a call at 65,536 bytes takes 3% to 7%
   longer than with the first validator (0.99 to 1.06 times Rust's time,
   whose own median moves by 10% there), and at 1,048,576 bytes 0.96 to
   0.97 where it was 0.93 to 0.94. A run of 16 to 31 letters is now tested
   as sixteen, thirty-two and sixteen again, where the first validator
   tested sixteen twice. Next: two tests of sixteen before the loop of
   thirty-two.
5. Where a loop lies moves its time by up to 15%, and nothing in the
   module or in the flags of the measurement fixes it. Not tried: flags
   that name the processor, which give Clang its alignment of loops.
