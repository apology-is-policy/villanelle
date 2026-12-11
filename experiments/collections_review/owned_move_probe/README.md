# Moving owning rows during a stable sort

These are operation-level prototypes. The Villanelle programs use the existing core operations. The checked-swap, range-rotation and guarded shorter-run merge candidates are executable Rust models. None establishes a whole-sort performance gate.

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
```

The Villanelle executable comes from commit e35bebf. The native driver gives each row a separate owned string, instruments allocator requests and the emitted bulk copy/move functions, checks every identity and requires the live-byte balance to return to zero. The requested-byte peak models the live requested storage after each allocator call. It does not measure allocator internals or RSS. Bulk bytes count only calls in emitted IR. The driver's `extend` admits a separate owned row and can grow its output.

The Rust models use 32-byte rows with an owning String. Every candidate in a trial gets the same keys and identities in fresh allocations. Input construction, scratch reservation, result verification and freeing all occur outside the timed interval. The operation reads the keys, moves row descriptors, and preserves each allocation. The `extend` prototypes operate on an existing row at the end of the range, as run extension does. Do not equate that input convention to the Villanelle driver's separate value. The intrinsic Rust stable sort is a reference for processing two existing runs. It is not the selected Powersort baseline.

The optimized timed kernels do not increment the counters. The counting instantiations report program-level record bytes written, including both destinations of a swap and each move into or out of scratch. These figures are distinct from the Villanelle driver’s bulk-byte counters and from hardware memory traffic. Scratch-used excludes the input, refers to live storage the operation touches, and omits the divide-and-rotate control stack (logarithmic). The two buffered prototypes pre-reserve exactly floor(n/2) records before timing. A run with two already ordered halves touches no scratch. The standard library’s internal movement counts are blank.

Each data point has twelve timed samples after one warm-up, rotates the order of the four algorithms, and checks every output. The CSV gives the median and two order statistics of batch means in nanoseconds per operation. The runner was an x86_64 Intel Xeon 6973P-C. Compiler versions and CPU details are in host.txt. The `Guarded` candidate fills the gap on any unwinding comparison. The other merge candidates invoke comparators only between fully initialized rotations. The interrupt test injects every possible individual comparison failure across all split positions at lengths 0, 1, 2, 3, 7, 18 and 33 for three input patterns. It verifies all row identities, the untouched sentinel prefix/suffix, and exactly-once destruction. Rust unwinding is an ownership proxy for the proposed primitive, not evidence for Villanelle cancellation or fault rules.

[Hosted reproduction and unabridged logs](https://github.com/apology-is-policy/villanelle/actions/runs/48744111457).
