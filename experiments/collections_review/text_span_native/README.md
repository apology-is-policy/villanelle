# Checked UTF-8 ranges and scalar boundaries

The C driver calls the public Rails consumer in `v2/tests/backend_text_views/ranges.rails`. Its `range` control forwards to `text_slice` in the imported standard text module. Its `at_boundary` control evaluates `is_scalar_boundary`. The two Rust exports use the same C signatures and call `str::get(first..end)` and `str::is_char_boundary`. The original Intel and ARM runs met the 1.2× target on all 16 cases. A second pair of runs added an AMD system, where two checked-range workloads missed the target.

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


## Replay after the owned-clone correction

The same commands and inputs ran with the owned-clone fix at `00b5fe3ddacb61598c622b12259e50d6fb36d2ca`, using harness revision `8fbbbce3`. Both runs again counted zero allocation calls, requested bytes and frees in the hot operations. The two Neoverse runs each met the target on all eight cases. On the AMD EPYC 9V74 the checked range took 1.366× Rust on valid UTF-8 and 1.316× on mixed positions. Its scalar-boundary operation stayed within the target on all four workloads. The emitted AMD range tests zero, bounds and a masked byte at both positions. Rust branches directly on a signed byte comparison at the two in-bounds positions. Each executable also has a different code layout. These observations motivate a controlled predicate comparison. [AMD run](https://github.com/apology-is-policy/villanelle/actions/runs/48837213054) · [ARM run](https://github.com/apology-is-policy/villanelle/actions/runs/48837212991)

| Machine | Workload | Operation | Rails ns | Rust ns | Rails/Rust |
| --- | --- | --- | ---: | ---: | ---: |
| EPYC 9V74 | ascii_valid | slice | 3.881 | 3.860 | 1.006 |
| EPYC 9V74 | ascii_valid | boundary | 2.803 | 3.151 | 0.889 |
| EPYC 9V74 | utf8_valid | slice | 3.883 | 2.842 | 1.366 |
| EPYC 9V74 | utf8_valid | boundary | 2.819 | 3.167 | 0.890 |
| EPYC 9V74 | utf8_mixed | slice | 4.947 | 3.758 | 1.316 |
| EPYC 9V74 | utf8_mixed | boundary | 3.199 | 3.197 | 1.001 |
| EPYC 9V74 | empty_edges | slice | 2.630 | 3.384 | 0.777 |
| EPYC 9V74 | empty_edges | boundary | 3.499 | 3.153 | 1.110 |
| Neoverse-N2 | ascii_valid | slice | 2.287 | 2.374 | 0.964 |
| Neoverse-N2 | ascii_valid | boundary | 1.770 | 1.770 | 1.000 |
| Neoverse-N2 | utf8_valid | slice | 2.286 | 2.374 | 0.963 |
| Neoverse-N2 | utf8_valid | boundary | 1.780 | 1.781 | 1.000 |
| Neoverse-N2 | utf8_mixed | slice | 5.197 | 5.101 | 1.019 |
| Neoverse-N2 | utf8_mixed | boundary | 1.805 | 1.805 | 1.000 |
| Neoverse-N2 | empty_edges | slice | 2.285 | 2.678 | 0.853 |
| Neoverse-N2 | empty_edges | boundary | 1.867 | 1.867 | 1.000 |

Raw trials are in [epyc_clone.csv](epyc_clone.csv) and [arm_clone.csv](arm_clone.csv).

## Signed-byte scalar-start predicate

The compiler at `f715d85e` branches on position zero, reads a byte only when the position is below the length, and compares the signed byte with −64. The previous compiler at `00b5fe3d` masks the byte. The checked range tests both endpoints through this predicate. Each implementation first passed the native and library text-range tests. On empty text, the only successful position is zero and neither form reads a byte.

Each runner built both native compilers, compiled their public consumer and linked both objects with the same Rust object. The three implementations rotated through all three call positions equally often across 18 timed trials. The raw measurements contain 1,296 rows. Every successful span returned the original byte pointer plus the requested offset and its expected length. Every trial reported zero malloc calls, realloc calls, requested bytes and frees. [Controlled run](https://github.com/apology-is-policy/villanelle/actions/runs/48839094659) · [Raw trials](predicate_comparison.csv)

Each cell gives the candidate/Rust ratio followed by the previous/Rust ratio. Both ratios divide medians of the same 18 trials on the same host. The hot workload, compiler options and Rust exports are listed above.

| Workload | Operation | Intel 8573C | AMD 9V74 | Neoverse-N2 |
| --- | --- | ---: | ---: | ---: |
| ascii_valid | slice | 0.878 / 1.006 | 0.803 / 1.009 | 0.880 / 0.965 |
| ascii_valid | boundary | 1.205 / 1.205 | 1.072 / 0.921 | 1.000 / 1.000 |
| utf8_valid | slice | 0.880 / 1.001 | 1.015 / 1.174 | 0.879 / 0.964 |
| utf8_valid | boundary | 1.195 / 1.196 | 1.140 / 1.139 | 1.000 / 1.000 |
| utf8_mixed | slice | 1.063 / 1.261 | 0.877 / 0.871 | 0.964 / 0.970 |
| utf8_mixed | boundary | 1.185 / 1.193 | 0.819 / 0.883 | 1.000 / 1.000 |
| empty_edges | slice | 0.839 / 0.879 | 0.885 / 1.225 | 0.837 / 0.869 |
| empty_edges | boundary | 0.999 / 0.999 | 0.843 / 1.378 | 0.999 / 1.000 |

All 12 checked-range comparisons met the 1.2× target on this build. Valid ASCII and valid UTF-8 checked slices ran 8.8–20.4% faster than the preceding implementation. Both implementations measured 1.205× Rust for the Intel ASCII boundary predicate. The two original AMD range misses varied with the executable and host run. On this three-way replay the previous version reached 1.174× on valid UTF-8 and 0.871× on mixed positions. The signed-byte candidate reached 1.015× and 0.877× respectively.

For an independent replay, build the previous compiler in a worktree at `00b5fe3d`. From that worktree emit the consumer module with `v2/target/release/vn2 emit-llvm v2/tests/backend_text_views/ranges.rails > previous.ll`. From the candidate checkout, run the two commands above and add the absolute path to `previous.ll` as the third argument to `measure.sh`. The script renames the previous module's defined public symbols before linking. Its disassembly includes all three exported implementations.

## Reversed object placement

The replay at `6345511c` linked each compiled native object both before and after the same Rust object. It ran the complete 18-trial sequence for each link order, on Intel 6975P-C, Intel 8370C and Neoverse-N2. The command with a previous module as its third argument now writes both `raw.csv` and `previous_first/raw.csv`. Each candidate run validated 53 certificates for the range consumer. The prior clone replay also validated 53. A native test also issued the zero and past-end requests with a null empty input. [Placement replay](https://github.com/apology-is-policy/villanelle/actions/runs/48839937982) · [2,592 raw trials](predicate_placements.csv)

| Processor | First object | Candidate within 1.2× Rust | Previous within 1.2× Rust | Checked range candidate/Rust | Valid ASCII and UTF-8 checked range candidate/previous |
| --- | --- | ---: | ---: | ---: | ---: |
| Neoverse-N2 | candidate | 8/8 | 8/8 | 0.852–0.929 | 0.899–0.909 |
| Neoverse-N2 | previous | 8/8 | 8/8 | 0.829–0.942 | 0.910–0.911 |
| Intel 6975P-C | candidate | 8/8 | 7/8 | 0.904–0.962 | 0.841–0.848 |
| Intel 6975P-C | previous | 8/8 | 8/8 | 0.791–1.020 | 0.897–0.970 |
| Intel 8370C | candidate | 8/8 | 8/8 | 0.824–1.029 | 0.808–0.862 |
| Intel 8370C | previous | 8/8 | 8/8 | 0.865–0.984 | 0.927–0.980 |

Across the two controlled studies, the candidate met 1.2× Rust on 36/36 checked ranges and 35/36 scalar predicates. The previous compiler met 34/36 and 33/36 respectively. Valid ASCII and UTF-8 ranges improved over the previous compiler in all 18 measurements, by 2.0–20.4%. For mixed requests on the Intel 8370C with the previous object first, the candidate took 1.055× the previous compiler and 0.973× Rust. Candidate ASCII predicate on the first AMD run cost 1.164× the previous compiler and 1.072× Rust. In the first Intel 8573C run the candidate and previous predicate both took 1.205× Rust for ASCII. The AMD runner participated in the original three-way comparison with the candidate object first.

The exported checked-range machine code shrank from 108 to 70 bytes on both initial x86 systems and from 136 to 96 bytes on Neoverse-N2. Sizes run from the entry through the last return, excluding inter-function alignment. Candidate and Rust ASCII boundary predicates occupied 41 bytes and 18 instructions on x86. Their interior fast paths each used one signed memory comparison. On Neoverse-N2 both occupied 76 bytes. All measurements used 64-bit usize. The semantic tests exercised 32-bit and 64-bit usize at both optimization levels. The checked-range results support using the signed-byte implementation. The Intel predicate timing remains above the target in one measured configuration.
