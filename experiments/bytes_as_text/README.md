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

## What the figures do not say

- Every call of a run reads the same bytes, so the processor learns the
  widths of the scalars where they are few: `mixed` takes 0.58 ns for a
  byte at 4,096 bytes and 1.85 at 65,536, and `latin` 0.43 and 0.87, in
  Rust alike (0.58 and 2.13, 0.48 and 0.93). The figures of those two
  patterns below 65,536 bytes are of bytes read before, not of bytes
  fresh from a socket.
- One machine, an Apple M2. No x86-64 machine was measured.
- Not measured: bytes that are ill-formed early, where both return after
  a few bytes; more than 65,536 bytes; bytes that begin at an odd address
  (the driver's begin where `malloc` puts them).

## Remaining gap and next experiment

No ratio above 1.08 on this machine. The next measurement is the same
script on hosted x86-64 machines, where the loads of sixteen bytes and
the order of the tests of a sequence may weigh otherwise.
