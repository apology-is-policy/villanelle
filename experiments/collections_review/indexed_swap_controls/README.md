# Checked public exchange of owning rows

The source and C/Rust driver are in the adjacent `indexed_swap` directory. Every
call accepts a mutable vector and two arbitrary indices, returning the selected
outcome. Each 32-byte row owns a unique heap string. Both compilers run the same
sequence of 262,144 requests at each of three lengths with five distributions.
The harness checks all original string pointers, their contents, the permutation,
the complete position-weighted outcome sum, allocation count, requested bytes,
frees and vector identity after every trial. All input construction, index
generation, reference permutations and verification are outside the timed loop.

## LLVM controls

`before-split.ll` is the output for the public Rails file at compiler commit
`d24ed20d37a8fdbde43caa035e2563672a7ec2dc`. The two operand forms have
the same lowering as regular control calls. The six controls compare three
bounds-dispatch shapes. Each shape uses either two typed loads and stores
or three nonoverlapping copies of the real element stride through stack
storage. Only the valid, distinct branch moves the two owners. The byte-copy
variants include padding and introduce no allocator call.

On x86-64 Linux, run the seven-entry comparison with the before-split compiler:

```sh
python3 run.py /path/to/vn2 /tmp/checked-swap-controls
```

All seven functions run in one process on the same logical CPU. Each function
occupies each of seven timing positions four times over 28 measured trials.
There are 2,940 raw measurements. On AMD EPYC 7763, splitting the bounds
outcome from the distinct-index test while retaining typed transfers took
0.702 to 0.851 times the matched Rust time. The 4,096-row random and adjacent
ratios were 0.806 and 0.781. The original ratios were 1.095 and 1.097 on
that runner. All 2,940 samples allocated and freed nothing in the hot loop.
At this row width, both typed variants used two 16-byte segments for each
source and destination. The byte-copy variants and Rust used 32-byte moves
with an extra stack store and load for the saved row. Logical traffic
through the two vector slots is 64 bytes read and 64 bytes written per
nontrivial swap. The unchanged and rejected paths move zero row bytes.

## Paired public calls

`paired.py` compares compiler-emitted LLVM before and after the split with
the original two-entry harness. Each executable contains its one native Rails
entry and the Rust entry. Both use the unmodified C and Rust sources.
Two repetitions per binary use old, new, new, old order, totalling 22
measured trials per implementation, 1,320 measurements per host.
To reproduce, build the compiler with the production split candidate and
run from this directory:

```sh
mkdir -p /tmp/swap-emitted
vn2 emit-llvm ../indexed_swap/exchange.rails --usize 64 > /tmp/swap-emitted/exchange.ll
vn2 emit-c ../indexed_swap/exchange.rails --usize 64 > /tmp/swap-emitted/exchange.h
python3 paired.py /tmp/swap-emitted /tmp/checked-swap-paired
```

The paired Intel 4,096-row split-only random and adjacent ratios varied
from 1.078/1.096 to 1.216/1.281 between repetitions. On AMD the same Rust
function varied markedly between the two executable layouts. The paired
measurements therefore do not establish that the split alone closes either
Intel gap. On AMD the production split used the same optimized code as
the original. `new` in the paired files names that split-only candidate.

## Fixed executable and paired ratios

`fixed.py` leaves the Rust function and call site at the same address for
all six Rails controls. It aligns each candidate entry to 128 bytes and
retains the original alternating two-entry loop. It runs each candidate
twice, visiting the six candidates in reverse order on the second pass.
Each case contains 24 within-trial Rails/Rust ratios. Raw timing rows include
the trial identifier and allocation counts. Each of three hosts recorded
4,320 hot samples.

`production` is the split-only control in these files. `phi` is a distinct
control supplying the bounds miss, successful equal pair and successful move
as explicit incoming outcomes at a single join. It preserves the same two
typed loads and two typed stores and requires no temporary storage. The
identical outcomes, owners and allocator checks run on every trial.

On Intel Xeon 6975P-C the typed join took 1.106 and 1.135 times Rust for
4,096-row random and adjacent pairs respectively. On the two AMD EPYC
7763 runs the corresponding ratios were 0.900/0.870 and 0.925/0.916. All
45 median cases across these hosts fell within 1.2 times Rust, with range
0.810 to 1.168. In the Intel run, the plain split used 1.192 and 1.280
times Rust for the 4,096-row cases, and checking all misses ranged from
1.289 to 1.305. Typed join miss times ranged from 1.144 to 1.168.
Wider byte-copy candidates improved several small-row exchanges on Intel,
while consuming more time in several miss and large-row cases. The typed
join keeps the native representation and handles structs with padding.

```sh
python3 fixed.py /tmp/swap-controls-fixed
python3 production_fixed.py /tmp/swap-controls-production after-phi.ll
```

The second command independently reconstructs the typed join control,
compiles it with the same target flags as the fresh production LLVM and
compares the object code bytes before timing the production function.

The production compiler is commit `123b59462c84e13465f0fda10e88a6810f01e6ef`.
Its focused gate completed five public-swap tests, two native swap tests and
two native guard tests. Padded rows preserve their u8 marker, the string
allocation and the distinct vector allocation. The bounds miss and valid
self-index touch no row. Both usize widths ran at O0 and O2. A separate
public-sort replay at `ab049450aa817b1fc1cfb1bda81b5eaed7c8ed52`
made 352 public calls and compared every comparator operand identity and
every final owner across ordinary checked and guarded sorting.

The freshly emitted function matched the independently constructed typed
join control byte for byte on two AMD hosts, with 30 of 30 case medians
within 1.2 times Rust. The 4,096 random/adjacent ratio pairs measured
0.963/0.956 and 0.935/0.919. Each host's 4,320 raw samples are included.
The two assemblers use their normal target settings selected by
`-march=native`. These comparisons measure individual checked calls.
The separate complete-sort measurement covers the run scanner, movement,
schedule, comparisons and scratch allocations together.

The reproduction workflows are `48758292188` for LLVM controls,
`48759121326` for split-only paired calls, `48760435692` for the
fixed-executable study, and `48760834150` for the production compiler
and its fixed-executable replication.

The original two-entry harness, compiled without forcing function alignment,
then exercised the production compiler output on two additional AMD hosts
in workflow `48761295319`. All 30 cases met the threshold. In particular
the median within-trial 4,096 random/adjacent ratio pairs were 0.977/0.909
and 0.859/0.828. The reference permutation, tag sum, every owner pointer and
the absence of hot allocations were checked in each sample. In paired result
directories, `summary.csv` contains ratios of pooled medians. The
`paired-ratios.csv` values instead compare the two functions within the same
trial before taking a median across repeated trials.

A final Intel Xeon 6975P-C ordinary two-entry check in `48761534433`
compared the unaligned production function and the independently constructed
join using `clang -O3 -march=graniterapids`. The two text sections have
SHA-256 `8a9b1243efcabedf947adae55f416cef6e4b43d4a518ba693710ebfeee1a3485`.
In the unmodified harness, 14 of 15 production medians were within 1.2
times Rust. At 4,096 rows, random took 1.193 times Rust and adjacent took
1.227 times Rust, comparing implementations within each trial. The old
ratios were 1.168 and 1.265 on that run. Ordinary Intel adjacent exchange
therefore remains above the target. Its two slot loads and stores still
use two 16-byte segments for each 32-byte owner, while Rust uses 32-byte
copies with a stack save. The fixed-executable improvement alone does
not close the remaining gap.

## Comparing movement while keeping the checked outcome

Workflow `48762085697` evaluated six possible transfers in ordinary public
executables. Every experiment retains the validated outcome join. A proposal
marked `mixed` saves the left typed value in SSA, copies the full right
object into its distinct valid destination with one LLVM memcpy sized by the
target's true stride, then stores the saved typed value in its new slot.
The operation has no source-level calls, no heap requests and no artificial
drop. On 32-byte unpadded Intel rows the compiler uses precisely two 32-byte
register loads and two stores. There is no stack save. The alternative
whole-object through-stack copy and the two-temporary formulations used an
extra 32-byte stack store and load on the same targets.

On the first two Xeon 6975P-C hosts, 4,096 random/adjacent ratio pairs
for the mixed method were 0.974/0.975 and 0.924/0.923. The AMD EPYC
9V74 host had 1.301 and 1.495 times Rust in the 128- and 4,096-element
self-only cases. The native candidate `846920aebeab7523c0ce331178a9fd89a2bb2a6a`
passed focused tests for the original allocation pointers of both owning
fields, a distinct u8 before struct padding, equal indices, bounds misses,
a hidden tail prefix, fault cleanup and every final resource release at both
widths and optimization levels. Actual production-entry code matched the
independent object code in `48762519042`. Its three Intel replicas met
45/45 public-call cases for the original unpadded owning row. No generic
transfer has been selected from that single row shape.

```sh
python3 movement.py /tmp/swap-movement
python3 mixed_production.py /tmp/swap-movement-production mixed.ll
python3 layout_source.py /path/to/candidate/vn2 /tmp/swap-layout-source
python3 layout_timing.py /tmp/swap-layout-source /tmp/swap-layout-timing
```

The layout test in `48762844576` compiled the public Rails file separately
for an unpadded 32-byte owning row, a 32-byte row with a u8 and seven bytes
of padding before its string, a 64-byte owning row, and a 128-byte owning
row. The matching Rust types have the same layouts, the same owned strings
and a real destructor. After every trial the driver checks every added field
and every original string pointer. It measures the prior typed load/store
lowering by reversing the single mixed-transfer hunk in emitted LLVM.
Ordinary compilation gave identical u8, i32 and usize entry bytes on Intel
and AMD. For f64, one register pair changed from floating to integer moves.
Scalar performance was not timed.

| Host and workload | Typed join / Rust | Mixed transfer / Rust |
| --- | ---: | ---: |
| Xeon 6975P-C, 4,096 unpadded 32-byte, adjacent | 1.269 | 0.988 |
| Xeon 6975P-C, 4,096 unpadded 64-byte, adjacent | 1.255 | 1.009 |
| Xeon 6975P-C, 4,096 padded 32-byte, random | 1.185 | 1.207 |
| Xeon 6975P-C, 4,096 128-byte, all misses | 1.158 | 1.358 |
| EPYC 9V74, 4,096 unpadded 32-byte, adjacent | 1.006 | 0.845 |
| EPYC 9V74, 4,096 unpadded 32-byte, all misses | 0.649 | 1.288 |
| EPYC 9V74, 4,096 unpadded 64-byte, random | 0.659 | 0.904 |
| EPYC 9V74, 4,096 padded 32-byte, random | 1.074 | 0.932 |

Across both hosts, 114 of 120 typed join medians and 113 of 120 mixed-transfer
medians were within 1.2 times Rust. The supported recommendation is to retain
the typed movement and its explicitly joined outcomes at `123b594`. The
isolated Intel adjacent gap remains open. The raw matrices record all 34,320
measured rows for the six movement controls, their ordinary emitted-code
replication and four-layout comparison. A default for all aggregates would
also have to account for padding, row width, hit distribution and CPU.
