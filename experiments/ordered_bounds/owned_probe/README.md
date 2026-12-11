# Generic ordered search on records with an owned identity

The C driver calls the three public searches through a Rails instantiation of `ordering.comparator` on a 32-byte row. Each source row has a rank and a separately allocated identity string. Rust borrows the exact same C rows, whose identity type has a destructor and does not implement `Copy`. The two implementations use the same search progression, with Rust's `slice::partition_point` taking a rank comparison. The compiler is the hosted release `vn2` at e35bebf. The measured library revision is 30df5a5.

From this directory on x86_64 Linux with Rust, Clang, Python, GNU ld and util-linux installed:

```sh
bash run.sh /absolute/path/to/vn2
```

All input construction, query generation, row-identity checks, string destruction and output happen outside the hot loop. The two implementations share the slice, 65,536 precomputed needles, loop and C ABI. A hidden function pointer provides each call. Every third row starts a new even rank; odd ranks are misses. On a hit, the out-pointer must equal the first equivalent source row's address and identify its original owned string. On a miss, the returned insertion index must match the independent rank formula. This check runs for every input before timing. Each timed trial checks a sum of all returned indices and borrowed-row offsets.

The runs use 128, 4,096 and 65,536 source rows. Each query group includes pseudorandom needles and a repeated hit at the middle. One warm-up is excluded. Each of eleven measured trials processes the same 65,536 needles, and the two implementations alternate execution order. The process is pinned to one logical CPU. `timings.csv` contains raw elapsed nanoseconds per trial, and `summary.csv` gives the median nanoseconds per query. `allocations.csv` comes from a second binary whose GNU ld wrappers count allocator calls and requested bytes only during the hot loop. `environment.txt` records the hosted processor and toolchains. These measurements cover this concrete rank comparator and row size. The existing `../results/v2` benchmark measures direct queries on u32.

## Library and backend comparisons

Run `bash compare.sh /absolute/path/to/vn2` for the eight-way experiment. The script rechecks the Rails examples, validates their certificates, compiles the library and reference bodies, records assembly, times the hot loop, runs allocator counting separately and regenerates the CSVs. The primary evidence is from the Intel Xeon 6975P-C runner described in environment.txt. Rust 1.100.1 uses LLVM 23.1.5. Clang 18.1.3 compiles both emitted modules and the C source using `-O3 -march=native`. Rust uses `-C opt-level=3 -C target-cpu=native`.

- `rails` is the candidate library at 30df5a5. `exit_first` uses b51ce79, with the size-one case separated before the iterative midpoint choice. `alternate.rails` contains that revision of the module. Both passed the oracle checks. The combined certificate file yielded 1,298 revalidated certificates.
- `same_clang_c` is the ordinary size/base recurrence in C. `rust_plain` implements it independently as a Rust loop. Its two unchecked indices rely on the same bound established in Rails. `rust` calls Rust's standard-library partition point. The two Rust implementations use identical allocation-bearing row representations, comparator and public ABI.
- `replay` recompiles the alternate's optimized LLVM IR with normal settings as a control. `hint` attaches `!unpredictable` to exactly three optimized 64-bit base selections before identical recompilation. `no_conversion` disables the x86 conditional-move conversion pass on the same control IR. Both are diagnostic experiments. Registered raw data for the proposed Rails language/library includes `rails` and `exit_first`.
- `predicates.rails` at 07bf819 uses named higher-order predicates. The executable refused the declaration under W14. Its exact diagnostic is preserved in predicate_check.txt; this source receives no timing.
- The seven assembly files contain the exported lower, upper and first search bodies for each tested family. baseline.asm contains both Rust variants.

The Intel runner produced the following median ns/query on 4,096 rows and randomized needles:

| Search | Initial Rails | Exit-first Rails | Same Clang C | Plain Rust | Std Rust | Hinted alternate |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| lower_bound | 75.413 | 64.567 | 66.282 | 69.892 | 17.140 | 17.361 |
| upper_bound | 67.478 | 67.264 | 65.864 | 66.460 | 20.310 | 20.400 |
| first_equal | 83.441 | 69.540 | 74.684 | 70.893 | 31.374 | 31.107 |

Across all 18 cases on this runner, hint/std ranged from 0.956× to 1.036×. The exit-first source improved nine of nine randomized medians versus the initial source. The repeated middle upper-bound query at 128, 4,096 and 65,536 rows took 7.236/9.957/11.920 ns for exit-first and 5.090/8.123/10.959 ns for the initial source. The preceding four-way AMD experiment improved all 18 medians. CPU, code placement and the number of bodies interleaved differed across these runs.

The original lower-bound loop computed the comparator's three-way tag. The exit-first loop, direct C and plain Rust compared rank and used a data-dependent conditional jump in the measured x86 bodies. Rust's standard library and the hinted alternate used a conditional move to update the base. Both unmodified Rails versions returned the correct first owner in every check. Across 144 instrumented batches covering all eight paths, the hot-loop allocator counts and requested bytes were zero.

The first two hosted series are preserved with their own raw results in results/original_amd and results/layouts_amd. The latter used the four-way script from b8ecbca. The final Intel assembly and timing study can be reproduced from the files at the root of this directory. [Final hosted run](https://github.com/apology-is-policy/villanelle/actions/runs/48747772290), [four-way source comparison](https://github.com/apology-is-policy/villanelle/actions/runs/48747405582), [original generic-vs-standard Rust run](https://github.com/apology-is-policy/villanelle/actions/runs/48746974439).
