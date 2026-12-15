# Bytes read as text: `as_text` against `from_utf8`

A timing of the built-in operation `as_text` (core, [E-AsText]; oracle
section 16.216), which the author chose on 14 December 2026 for the port
of `beanstalkd` (plan, phase 5). It is no kernel of the exit of phase 4.

## What is measured

`validate.rails` has one control: it reads the bytes lent as text and
gives their number, or the number of the bytes before the first that is
part of no scalar. Compiled code calls `@vn2_utf8_prefix`, which the
compiler emits from `v2/src/codegen/utf8_prefix.ll`: it tests sixteen
bytes at a time while none has its high bit, then one at a time, and
reads a scalar of several bytes by its first byte. `validate.rs` calls
`std::str::from_utf8` and gives the length of the text or `valid_up_to`
of the error. Neither asks for storage.

Both read the same bytes, made scalar after scalar by one generator. A
case is a pattern and a number of bytes (16, 256, 4,096, 65,536):

- `ascii`: every scalar of one byte;
- `latin`: one scalar in eight of two bytes, the others of one;
- `cjk`: every scalar of three bytes;
- `emoji`: every scalar of four bytes;
- `mixed`: scalars of one to four bytes in equal shares;
- `late`: every scalar of one byte, and the last byte `FF`, which is part
  of no text, so the call gives `invalid` with the number before it.

`measure.py` checks the alternative and the number of every call of both
against Python's decoder, counts the allocations of one call (none), and
times the calls as `experiments/v2_measure.py` does: clang `-O3 -flto` for
the module with its C driver, rustc `-C opt-level=3`, 13 interleaved
trials, the first discarded, medians. A case of fewer bytes is called more
often, so that every run reads 131,072,000 bytes.

```sh
python3 -B experiments/bytes_as_text/measure.py VN2 \
    experiments/bytes_as_text/results/apple-m2
```

## Result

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

### Hosted machines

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
  widths of the scalars where they are few: `mixed` takes 0.58 ns for a
  byte at 4,096 bytes and 1.85 at 65,536, and `latin` 0.43 and 0.87, in
  Rust alike (0.58 and 2.13, 0.48 and 0.93). The figures of those two
  patterns below 65,536 bytes are of bytes read before, not of bytes
  fresh from a socket.
- Four machines, each measured once or twice on one day; the hosted ones
  are shared, and the Apple M2 ran another job.
- Not measured: bytes that are ill-formed early, where both return after
  a few bytes; more than 65,536 bytes; bytes that begin at an odd address
  (the driver's begin where `malloc` puts them).

## Remaining gap and next experiment

One gap: scalars of four bytes on the Neoverse-N2, 1.24 to 1.29 times the
time of `from_utf8`. On the other three machines the same case takes 0.84
to 1.05 times. The next experiment reads the code that Clang 18 makes of
the four-byte path of `@vn2_utf8_prefix` for that processor beside that
of Rust, which tests the second byte by the pair of the first two bytes
where the validator chooses two bounds by the first, and times the path
written Rust's way.
