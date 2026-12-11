# Cloning borrowed text from a native C caller

The public C caller supplies a byte pointer and a length. It may return a slice
of a Villanelle literal or a slice of its own buffer. The original implementation
copies such a result into owned storage. This experiment permits sharing bytes
in an immutable linked literal when the resulting string has a trailing zero.
Every successful result carries its exact byte length and supports the existing
C release convention.

Run `python3 compare.py` in this directory to reproduce the comparison from
the measured rows. Each row gives the median of 11 timed rounds, after two
warm-up rounds. A round performs 16,384 calls and consumes every output. The
first round also checks the bytes, length and trailing zero. The timer excludes
building the catalog. Each pair uses the same iteration count and has the same
checksum. The archive retains the second and tenth ordered timings. The
individual rounds were not archived.

| Link and processor | Whole literal, copy → share | Foreign buffer | Prefix requiring a copy | Mixed C return |
| --- | ---: | ---: | ---: | ---: |
| GNU ld, AMD EPYC 7763 | 131.10 → 5.66 ns | 80.97 → 80.84 ns | 137.57 → 176.94 ns | 99.16 → 45.69 ns |
| LLD, Intel Xeon Platinum 8573C | 156.58 → 5.75 ns | 57.61 → 58.66 ns | 157.96 → 169.06 ns | 95.78 → 33.51 ns |
| Apple ld, Apple M1 | 430.42 → 4.03 ns | 82.34 → 95.64 ns | 405.33 → 437.44 ns | 236.21 → 47.12 ns |

These rows use 1,024 literals of 4,096 bytes and native Clang at `-O2
-march=native`. Linux used Clang 18.1.3 and macOS used Apple Clang 17.0.0.
The LLD cohort measured a smaller matrix. A consumer using one six-byte literal
retained seven literal bytes including its terminator. A consumer using only a
foreign string retained zero. The ordinary one-literal executable changed by
160 bytes with GNU ld, 168 with LLD and zero with Apple ld. [Complete build
and measurements](https://github.com/apology-is-policy/villanelle/actions/runs/48852258519)

The original experiment placed every literal in one object. That kept over
four megabytes live in this same one-literal workload. The revised experiment
lets the linker discard each unused literal. A first version of its clone
test read past a literal when an ordinary C caller included the terminating
zero inside the borrowed range. The corrected candidate copies such a result.
The separate native campaigns for slices three and four compared 25,656
and 69,804 compiled runs, with 32,202 and 107,252 allocations. Both recorded
zero findings. [Earlier range test](https://github.com/apology-is-policy/villanelle/actions/runs/48851610062)

The prototype rewrites the emitted LLVM layout for its designated linker. GNU
ld and LLD use the supplied linker script. Linking an ELF object without that
script uses the copying path. The default compiler on main still copies
borrowed text of unknown origin. Windows x64 exercised the copying fallback.
An actual wasm32 C link remains outside this measurement. The baseline and the
candidate both failed to link because their generated size declarations differ
from the target C interface. [Immutable driver and link
recipes](https://github.com/apology-is-policy/villanelle/tree/1e4a6b10636ca2328d6b77cc851c7667f5f78750/experiments/text_clone)
and [portable build observations](https://github.com/apology-is-policy/villanelle/actions/runs/48852020548)
