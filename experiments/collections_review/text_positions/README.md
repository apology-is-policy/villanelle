# Positions in UTF-8 text

The open language choice is what an integer position in a text represents.
Villanelle's current oracle and erased interpreter count UTF-8 bytes for
`len(string)`. This experiment measures the cost of obtaining the same slice
from positions a caller already has. It uses Rust over valid UTF-8. Villanelle
text views and editor position conversion are outside the measured path.

**Recommendation.** Use half-open byte ranges whose endpoints must be scalar
boundaries. Provide a scalar iterator that yields the scalar and its byte
position. This lets a lexer save a location as it scans and use it directly
later. Code that repeatedly receives scalar ordinals can choose an index with
a storage cost appropriate to that workload.

## Results

Median nanoseconds per random one-scalar slice on one Apple M2, with 32,768
scalars per string and 2,048 queries per trial. Each method consumes the
same scalar bytes and returns the same checksum.

| Corpus | Byte endpoints in hand | Scalar ordinal, scan | Scalar ordinal, table every 64 | Scalar ordinal, full table |
| --- | ---: | ---: | ---: | ---: |
| ASCII | 1.63 | 11,364 | 24.72 | 2.44 |
| Czech prose | 4.44 | 25,554 | 51.07 | 5.60 |
| Mixed scripts and emoji | 6.47 | 39,238 | 76.31 | 8.02 |

For the mixed corpus the UTF-8 input occupied 91,280 bytes. The sparse
index requested 4,104 bytes for 513 native offsets, and the dense index
262,152 bytes for 32,769. Median construction took 75.9 and 71.3 µs
respectively. Both builders receive the scalar count for capacity planning
and make one allocation. Table destruction is outside the construction
timing. Iterating all scalars and consuming their bytes took 3.33 ns per
scalar without either table. On 128 mixed scalars the four random-access
medians were 4.62, 136.35, 67.16 and 4.05 ns.

The Linux repeat on a Xeon 6975P-C gave the same ordering on the large
mixed corpus. With known byte endpoints a lookup took 8.00 ns. Scanning
from a scalar ordinal took 21,329 ns, a 64-scalar checkpoint took 50.32 ns
and a dense offset table took 9.75 ns. Construction took 40.8 µs for the
sparse table and 42.4 µs for the dense table. All six input checksums
matched across the two machines. [Linux repeat](https://github.com/apology-is-policy/villanelle/actions/runs/48763986391)

A caller starting with a scalar ordinal still has to find the corresponding
byte endpoints. The byte column times an already positioned caller. The scan
starts at the beginning on every query. A sequential user can retain the
iterator. An ASCII-only representation with a known ASCII flag also admits
direct lookup by ordinal. This benchmark uses the general UTF-8 path.

## Coordinates visible to a user

For `a🦊é` (the last accent is U+0301), UTF-8 scalar boundaries are
0, 1, 5, 6 and 8. The fox occupies bytes 1 through 4, and the accent
occupies bytes 6 and 7. A byte endpoint inside the fox is invalid. The
boundary between the e and its combining accent is a scalar boundary
inside one extended grapheme cluster. User-facing cursor operations may
need grapheme segmentation. [Rust string boundaries](https://doc.rust-lang.org/std/primitive.str.html#method.is_char_boundary) · [Unicode text segmentation](https://www.unicode.org/reports/tr29/)

A browser string uses UTF-16 code units. The corresponding positions
in that string are 0, 1, 3, 4 and 5. A browser client that exchanges byte
positions must convert them at the interface. [ECMAScript String type](https://tc39.es/ecma262/multipage/ecmascript-data-types-and-values.html#sec-ecmascript-language-types-string-type)

## Reproduction

From this directory, using rustc 1.97.1 and the native CPU target:

```sh
rustc --edition 2024 -D warnings -C opt-level=3 -C target-cpu=native positions.rs -o /tmp/vn2-text-positions
/tmp/vn2-text-positions
```

The driver excludes one warm-up, rotates the four lookup methods across
eleven measured trials, and prints each trial as CSV. The archived trials are `results.csv` (M2) and
`results-x86.csv` (Xeon). Inputs are
fixed by the program, including a fixed seed for the random positions.
Each method must match the independent scalar scan's checksum. For each
input the driver also checks every byte offset, including the end, against
a table of valid scalar boundaries. The timings exclude input generation
and output.
