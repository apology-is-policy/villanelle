# Moving owning rows during a stable sort

These are operation-level prototypes. The Villanelle programs use the existing core operations. The checked-swap, packed-plan, range-rotation and guarded shorter-run merge candidates are executable Rust models. None establishes a whole-sort performance gate.

```sh
rustc --edition 2021 -D warnings -C opt-level=3 -C target-cpu=native candidates.rs -o candidates
./candidates > candidates.csv 2> ownership.txt

vn2 test samples.rails
vn2 check samples.rails --certificates > cert.txt
vn2 validate cert.txt
vn2 check refused.rails                   # expected diagnostic O3
vn2 emit-llvm samples.rails > module.ll
vn2 emit-c samples.rails > module.h
bash measure.sh                           # Ubuntu x86_64, Clang on PATH
bash match.sh                             # same C inputs for emitted Rails and Rust
```

The Villanelle executable comes from commit e35bebf. The native driver gives each row a separate owned string, instruments allocator requests and the emitted bulk copy/move functions, checks every identity and requires the live-byte balance to return to zero. The requested-byte peak models the live requested storage after each allocator call. It does not measure allocator internals or RSS. Bulk bytes count only calls in emitted IR. The driver's `extend` admits a separate owned row and can grow its output.

The Rust models use 32-byte rows with an owning String. Every candidate in a trial gets the same keys and identities in fresh allocations. Input construction, scratch reservation, result verification and freeing all occur outside the timed interval. The operation reads the keys, moves row descriptors, and preserves each allocation. The `extend` prototypes operate on an existing row at the end of the range, as run extension does. Do not equate that input convention to the Villanelle driver's separate value. The intrinsic Rust stable sort is a reference for processing two existing runs. It is not the selected Powersort baseline.

The optimized timed kernels do not increment the counters. The counting instantiations report program-level record bytes written, including both destinations of a swap and each move into or out of scratch. These figures are distinct from the Villanelle driver’s bulk-byte counters and from hardware memory traffic. Scratch-used excludes the input, refers to live storage the operation touches, and omits the divide-and-rotate control stack (logarithmic). The two buffered prototypes pre-reserve exactly floor(n/2) records before timing. A run with two already ordered halves touches no scratch. The standard library’s internal movement counts are blank.

Each data point has twelve timed samples after one warm-up, rotates the order of the four algorithms, and checks every output. The CSV gives the median and two order statistics of batch means in nanoseconds per operation. The runner was an x86_64 Intel Xeon 6975P-C. Compiler versions and CPU details are in host.txt. The `Guarded` candidate fills the gap on any unwinding comparison. The other merge candidates invoke comparators only between fully initialized rotations. The interrupt test injects all 17,546 possible individual comparison failures in these cases across all split positions at lengths 0, 1, 2, 3, 7, 18 and 33 for three input patterns. It verifies all row identities, the untouched sentinel prefix/suffix, and exactly-once destruction. Rust unwinding is an ownership proxy for the proposed primitive, not evidence for Villanelle cancellation or fault rules.

[Hosted reproduction and unabridged logs](https://github.com/apology-is-policy/villanelle/actions/runs/48744938011).

## Decision evidence

The checked swap baseline suffices to reverse a strict descent and to extend a run stably. For a 32-row run with a middle insertion, linear and binary placement found the same position in 14 and 5 comparisons. Both adjacent-swap versions took 22 ns and wrote 832 bytes of rows. A contiguous shift took 10 ns and wrote 448 bytes with either search. A change to the already benchmarked insertion policy is a separate choice.

Four merge models give different movement contracts. Guarded merge moves the shorter run into already reserved storage, compares the pending heads (or ends for a shorter right run), and fills the contiguous gap. The guard owns the exact restoration on interruption. Buffered range rotation makes all comparisons with a fully occupied input. It uses binary cuts, moves the shorter block for each rotation to the same reserved buffer, and recursively merges both parts. Swap-only rotation reverses each of the two blocks and then their union. Packed planning compares before moving, records a direction bit for each destination, stores a prefix rank and visited mask per 64 rows, and executes the permutation in cycles of exchanges. The prototype uses 24 bytes per group of 64 on x86_64. When that rounded size exceeds half the input's record bytes, its generic bound requires the rotation fallback used by the model. The recorded row-write counter for the packed model excludes the metadata. Besides one initialization per group, it updates one visited mask per destination. Rust uses native popcount for prefix lookup. The present Villanelle prelude provides no such primitive.

At 2,048 interleaved rows (two equally long runs), the guarded merge took 2,575 ns, buffered divide-and-rotate 10,725 ns, swap-only divide-and-rotate 12,338 ns, and the packed plan 12,511 ns. Their logical row write bytes were 98,048, 439,776, 577,920 and 129,664. The live scratch used was respectively 32,768, 16,224, zero and 768 bytes. The two element-buffer kernels each reserved 32,768 bytes before the batch. The table in candidates.csv also includes sorted, disjoint, irregular and duplicate keys, asymmetric splits, and lengths from 32 to 8,192. The raw counters supplement the timings. They count descriptor writes, with a different unit from the IR bulk-call and allocator counters in native.txt.

The separate matched.csv clocks real Villanelle and Rust through one C ABI. Each input comes from the same C allocation and key/identity generator. Heap strings have the same layout, nonzero capacity and identity ownership in both languages. Each result must return exactly the incoming allocation pointer for each ID. The timing excludes setup, identity checks and release; it includes scratch allocation or output resizing inside each isolated call. It uses Clang and rustc at -O3 with native CPU features. At 128 rows, existing Villanelle reversal took 447,394 ns vs 87 ns for Rust indexed swaps. Stable extension, including growth for its separate incoming value, took 5,192 ns vs 859 ns using a Rust linear search and shift. The smaller-left and smaller-right Villanelle merges took 5,007 and 4,041 ns. Guarded Rust took 89 and 178 ns. The three alternative Rust models are alongside in matched.csv. No full-sort or representation decision follows from a whole-sort timing that has yet to be run.
