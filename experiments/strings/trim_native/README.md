# Unicode trim with an owned result

The Rails control borrows an existing valid UTF-8 string and returns an owned, trimmed string through its generated public 64-bit C ABI. The Rust control takes the same descriptor, runs standard-library `str::trim`, and returns a fresh buffer in the same representation. Both allocate and copy the retained bytes and a trailing NUL for nonempty results. An empty result has zero capacity.

## Reproduce

Run on x86-64 Linux with Rust 1.97.1, Clang, GNU binutils, Python 3.10 or later, and util-linux. The experiment source is under `experiments/strings/trim_native`. The measured compiler revision is `2e8e2311bbe43416fcf160a2ae6bb81f1e3ef081`. The following commands start at the repository root.

```sh
cargo +1.97.1 build --locked --release --manifest-path v2/Cargo.toml --bin vn2
compiler=$PWD/v2/target/release/vn2
cd experiments/strings/trim_native
bench_dir=$(mktemp -d)
mkdir "$bench_dir/emitted"
"$compiler" format trim.rails --check
"$compiler" check --certificates trim.rails > "$bench_dir/emitted/cert"
"$compiler" validate "$bench_dir/emitted/cert"
"$compiler" emit-llvm trim.rails --usize 64 > "$bench_dir/emitted/trim.ll"
"$compiler" emit-c trim.rails --usize 64 > "$bench_dir/emitted/trim.h"
RUSTUP_TOOLCHAIN=1.97.1 python3 run.py "$bench_dir/emitted" "$bench_dir/measured"
```

The harness compiles generated LLVM with `clang -O3 -march=native` and the Rust static library with `-C opt-level=3 -C target-cpu=native`. It links both into one C executable. Each implementation runs on the same logical CPU, through the same indirect-call, observation and output-free loop. Input setup, compilation and process launch are outside the timer. Trials include allocator accounting and output release. GNU link-time wrappers count malloc/calloc/realloc calls, requested bytes and nonnull frees. Logical payload bytes copied are the verified result lengths. The experiment does not instrument physical cache or bus traffic.

Each workload uses 32 prebuilt inputs, one warmup, and 14 measured trials per implementation. The order alternates each trial. The two whitespace-only workloads use 8,192 calls per trial, the rest 32,768. Every distinct sample undergoes a full independent byte and terminator comparison before timing. Each timed trial verifies its position-weighted digest of returned lengths and content, outcome tags, and exact allocation totals. The harness checks every input byte again after all trials. Unicode samples include multi-byte whitespace at their edges and a decomposed character, an emoji, a NUL and nonbreaking space inside the retained text.

## Measurements

The first runner reported Intel(R) Xeon(R) 6975P-C. The second reported AMD EPYC 7763 64-Core Processor. Each ran 392 timed batches and 11,468,800 calls including both implementations. The table shows median nanoseconds per public call and the median within-trial Rails/Rust ratio. Absolute times and ratios are rounded independently. Raw trials, compiler versions and disassemblies are under `first/` and `second/`. Both runners used the same generated IR, header and certificate in `emitted/`.

| Workload | Retained bytes | First Rails ns | First Rust ns | Ratio | Second Rails ns | Second Rust ns | Ratio |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| empty | 0 | 2.108 | 2.369 | 0.890 | 3.704 | 4.320 | 0.974 |
| ascii_plain_16 | 16 | 12.570 | 12.246 | 1.023 | 20.795 | 20.005 | 1.042 |
| ascii_plain_256 | 256 | 13.417 | 13.365 | 1.004 | 20.681 | 20.607 | 0.991 |
| ascii_plain_4096 | 4096 | 49.541 | 49.755 | 0.996 | 86.610 | 86.584 | 0.992 |
| ascii_leading_16 | 32 | 24.604 | 22.750 | 1.083 | 33.584 | 30.730 | 1.095 |
| ascii_trailing_16 | 32 | 25.031 | 19.577 | 1.278 | 33.839 | 29.494 | 1.142 |
| ascii_both_16 | 32 | 36.999 | 30.398 | 1.211 | 45.875 | 39.894 | 1.142 |
| ascii_only_256 | 0 | 144.625 | 145.325 | 0.995 | 261.900 | 182.330 | 1.435 |
| unicode_plain | 32 | 12.700 | 12.050 | 1.054 | 20.339 | 19.645 | 1.019 |
| unicode_leading_8 | 32 | 24.262 | 30.223 | 0.798 | 32.792 | 39.158 | 0.835 |
| unicode_trailing_8 | 32 | 23.878 | 27.897 | 0.855 | 31.768 | 37.593 | 0.845 |
| unicode_both_8 | 32 | 34.609 | 46.611 | 0.735 | 43.696 | 56.788 | 0.769 |
| unicode_only_256 | 0 | 326.096 | 540.198 | 0.604 | 391.812 | 612.815 | 0.635 |
| mixed_interior_4096 | 4096 | 67.801 | 71.499 | 0.948 | 116.321 | 122.631 | 0.945 |

Both implementations had the same allocation traffic on every workload. They made zero allocations and frees for empty and all-whitespace results. They made one allocation and one free otherwise, requesting 17, 33, 257 or 4,097 bytes for the corresponding 16-, 32-, 256- or 4,096-byte results.

## Generated code and remaining gap

Clang 18.1.3 inlined the width classifier and trim loop into the public Rails entry on both CPUs. The assembly tests the byte sign and the ASCII control interval and space. For other bytes it compares bounded two- and three-byte encodings. Rust 1.97.1 (LLVM 22.1.6) decodes non-ASCII scalar values, then consults its Unicode whitespace table for the relevant ranges. Both generated programs call memcpy and store one trailing zero for a nonempty result. The public Rails entry and the Rust reference both return the output descriptor through the caller's pointer.

With no surrounding whitespace the 16-, 256- and 4,096-byte ASCII copies took 0.991–1.042 times Rust across these CPUs. For mixed Unicode whitespace at both ends the measured ratios were 0.735 and 0.769. For 256 Unicode whitespace scalars they were 0.604 and 0.635. The 4,096-byte mixed interior with Unicode at its edges measured 0.948 and 0.945. Here the short-body ASCII suffix is a reproducible gap on both machines (1.278 and 1.142). An all-ASCII-whitespace input was close on Intel (0.995) and slower on AMD (1.435). All three of the slower short ASCII edge cases cost the same single 33-byte output allocation as Rust. The all-whitespace case allocated nothing in either implementation.

The generated Rails ASCII loops update an index by the width delivered by the shared scalar-classification path and compute the remaining span for multi-byte cases. Rust's backwards ASCII loop decrements the end pointer directly. A next experiment is a bounded pointer-based ASCII prefix/suffix loop with fallback to the current Unicode classifier. Measure it with the same input families on both CPU models and recheck all 25 Unicode whitespace scalars before adopting it. The reported timings apply to the qualified Unicode repair. The pointer-based follow-up remains unmeasured.

The archived LLVM and C header omit the emitter’s final blank line. The unmodified outputs can be reproduced from the source above. Their SHA-256 digests are:

- `trim.h` — `f01c94248d9709eaa9236ec857aa20d4d647624ed8ae6e985d5b64fd1675f148`
- `trim.ll` — `c4c33fa0ae6e2ce91ff8d5f6cc08cdefc6375459929f55f35a8e2c95e5c088e2`
