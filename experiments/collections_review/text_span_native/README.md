# Checked UTF-8 ranges and scalar boundaries

The C driver calls the public Rails consumer in `v2/tests/backend_text_views/ranges.rails`. Its `range` control forwards to `text_slice` in the imported standard text module. Its `at_boundary` control evaluates `is_scalar_boundary`. The two Rust exports use the same C signatures and call `str::get(first..end)` and `str::is_char_boundary`. All 16 medians on these workloads were within 1.2× matched Rust.

The compiler and library are at `1be43c7cdbea877b5d3a6cb99e03c1a8336ee895`; the benchmark at `5c2899ac` adds the three measurement sources. Both runs replayed 46 checker certificates. X86 used an Intel Xeon 6975P-C, ARM a Neoverse-N2. Both used Linux, Clang 18.1.3 and rustc 1.97.1 (LLVM 22.1.6). Clang used `-O3 -march=native`; Rust used `-C opt-level=3 -C target-cpu=native -C panic=abort`. Both ran with 64-bit usize. The CI artifacts retain the generated LLVM, public C header, executable disassembly and compiler versions. [X86 run](https://github.com/apology-is-policy/villanelle/actions/runs/48834880624) · [ARM run](https://github.com/apology-is-policy/villanelle/actions/runs/48835233269)

Run from the repository root on Linux with Clang, GNU binutils and the pinned Rust toolchain installed.

```sh
cargo build --locked --release --bin vn2 --manifest-path v2/Cargo.toml
experiments/collections_review/text_span_native/measure.sh "$PWD/v2/target/release/vn2" results
```

The driver generates 8,192 deterministic position pairs per workload. Before timing it compares each returned tag and boundary bit. Every successful range must equal the original byte pointer plus the requested offset and have the expected byte length. It warms both implementations, then alternates their order for 17 trials of 524,288 calls per operation. The checksum reads every result. Each trial counts linked malloc, realloc and free calls and requested bytes; all counts were zero. Generated code for the public checked range inspects at most the two boundary bytes and writes the pointer and length on success. It copies no input text bytes. Counts exclude argument construction, compilation, startup and output.

ASCII inputs contain 4,096 letters. The UTF-8 inputs repeat an ASCII letter, a two-byte scalar, a four-byte scalar and NUL. The valid workloads sample ordered positions on scalar starts. The mixed workload samples unordered byte positions, including positions past the end. The empty workload includes zero, one and the greatest usize. The valid count reports the corresponding successful ranges or true predicate results in the 8,192-position set. Times are medians in nanoseconds per call, and the ratio divides the Rails median by the Rust median.

| Machine | Workload | Operation | Valid | Rails ns | Rust ns | Rails/Rust |
| --- | --- | --- | ---: | ---: | ---: | ---: |
| x86_64 | ascii_valid | slice | 8192 | 2.086 | 1.964 | 1.062 |
| x86_64 | ascii_valid | boundary | 8192 | 1.071 | 1.283 | 0.835 |
| x86_64 | utf8_valid | slice | 8192 | 2.086 | 1.850 | 1.127 |
| x86_64 | utf8_valid | boundary | 8192 | 1.081 | 1.303 | 0.830 |
| x86_64 | utf8_mixed | slice | 1027 | 5.583 | 5.401 | 1.034 |
| x86_64 | utf8_mixed | boundary | 4064 | 1.128 | 1.337 | 0.843 |
| x86_64 | empty_edges | slice | 1365 | 1.693 | 1.979 | 0.856 |
| x86_64 | empty_edges | boundary | 2730 | 1.497 | 1.718 | 0.871 |
| aarch64 | ascii_valid | slice | 8192 | 2.290 | 2.375 | 0.964 |
| aarch64 | ascii_valid | boundary | 8192 | 1.770 | 1.770 | 1.000 |
| aarch64 | utf8_valid | slice | 8192 | 2.287 | 2.373 | 0.964 |
| aarch64 | utf8_valid | boundary | 8192 | 1.780 | 1.780 | 1.000 |
| aarch64 | utf8_mixed | slice | 1027 | 5.224 | 4.994 | 1.046 |
| aarch64 | utf8_mixed | boundary | 4064 | 1.806 | 1.806 | 1.000 |
| aarch64 | empty_edges | slice | 1365 | 2.333 | 2.680 | 0.870 |
| aarch64 | empty_edges | boundary | 2730 | 1.965 | 1.867 | 1.052 |

Raw trials are in [x86_64.csv](x86_64.csv) and [aarch64.csv](aarch64.csv).
