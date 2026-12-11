# Whole scalar walks with an inferred UTF-8 width

The public Rails control in `walk.rails` accumulates both the byte position and the value of every Unicode scalar. The proposed change removes the width-versus-remaining comparison from the native scalar step. End detection, handling of interior byte positions and the individual byte loads remain intact. The original source is `89ffd3c02a5353cf95c8cce175f891e0ffc535c1`. Its complete 64-bit LLVM for this consumer has SHA-256 `23b4618526cf59ccd524cd3dcb8de6d63fd21c2e0b3ff4dda7f15fd8d43b8b39`. The candidate has SHA-256 `8106f93571dbc1b3ceabc8189d6ea9861b41865730c26ce07d0bad089e3fe18b`. The comparison asserts that the change in the consumer's LLVM consists solely of replacing the five width-check instructions with a direct edge. Each emitter revalidates the consumer's 18 certificates.

## Why the width fits

A valid UTF-8 string consists of complete scalar encodings. A checked substring starts and ends at scalar boundaries, so it too consists of complete scalar encodings. Once a byte is known to be in the span, ASCII takes the one-byte path, and a continuation takes the finished path. Every remaining byte starts a multibyte encoding. For that scalar, the emitter's width equals the distance to the next boundary, and that boundary lies within the span. Therefore the width fits in the bytes remaining. This argument applies to each owned or shared string passed to the low-level scalar step, including checked substrings. The C boundary relies on its existing valid-text contract. [E-Text](https://github.com/apology-is-policy/villanelle/blob/6c96aee2c0375fbc6d90dddb076eec6db9f2284b/docs/v2/core.md#L910) and [UTF-8 byte grammar](https://www.rfc-editor.org/rfc/rfc3629#section-4).

`proof.py` independently checks the emitter's first-byte classification and all continuation bytes for every scalar. `v2/tests/text_ranges/step.core` proves that a returned next boundary lies strictly after the requested position and no later than the end. `width.core` proves the arithmetic implication using the certificate kernel. `missing_next_bound.core` drops the upper bound. Its four-byte step in a three-byte span witnesses a failed arithmetic obligation without forming or accessing any such string.

## Paired measurements

The Rust comparator uses `str::char_indices` through the same borrowed C ABI and returns the same 64-bit checksum. Each corpus checks the observation against an independent accumulation over `str::chars` and UTF-8 widths. The native clocks cover 48 calls per sample, with explicitly consumed results. All six method orders rotate evenly across six warm-up and 18 measured rounds. Two executables reverse the positions of the two Villanelle functions. Clang uses `-O3 -march=native`. Rust 1.100.1 uses `-Copt-level=3 -Ctarget-cpu=native`. Inputs, verification and I/O are outside the measurement.

Separate generated modules count entries into the first through fourth byte-load blocks, the found block and the finished block. On the input of all 1,112,064 scalars, both implementations executed 1,112,064 first, 1,111,936 second, 1,110,016 third and 1,048,576 fourth byte loads. Each visited found 1,112,064 times and finished once, for 4,382,592 source bytes and a digest of 40,668,561,424,397,376. Empty input executed only the finished path and returned zero. These counters describe demanded bytes at the LLVM level. The ordinary optimized objects have no allocation or copy imports. There is no owning temporary, allocated workspace or copied output string in the loop. Each top-level call writes one eight-byte digest.

The backend's exhaustive native qualification reads every scalar and every interior position, checks exact-width page ends protected by an inaccessible page, the empty span, a bounded substring, and the 32-bit upper offset range. Both emitters run this with AddressSanitizer at both integer widths and at `-O0` and `-O2`. A changed continuation bit in the older focused control fails the expected scalar-value comparison. [Original whole-loop measurement](https://github.com/apology-is-policy/villanelle/actions/runs/48837062030) and [scalar decoder control](https://github.com/apology-is-policy/villanelle/actions/runs/48836674503).

In the raw CSV, `timing` rows give workload, round, implementation, elapsed nanoseconds, repetitions and scalars per call. `work` rows give workload, number of input bytes, observed digest, visits to the four byte reads, found visits and finished visits. To reproduce, use the two commits in the run links, then execute `bash experiments/text_step_fits_study/run.sh` from the repository root with `RUNNER_TEMP` set to a writable temporary directory. To recompute per-scalar medians and ratios from any saved files, run `python3 experiments/text_step_fits_study/report.py experiments/text_step_fits_study/measurements/*.csv`.

## Results using ordinary compiler placement

Each entry reports the smallest and largest ratio of per-workload median times across both link orders and all retained runs on that CPU. The mixed corpus contains ASCII and multibyte scalars. The random corpus draws uniformly among Unicode scalar values. All six timed workloads are included in the 1.2× count. These figures reflect this digest consumer and the listed toolchains. [First paired run](https://github.com/apology-is-policy/villanelle/actions/runs/48839687675) and [three-platform replication with the width proof](https://github.com/apology-is-policy/villanelle/actions/runs/48840311371).

| CPU | Candidate/original, ASCII | Candidate/original, five other corpora | Candidate/Rust, five other corpora | Cases at or below 1.2× Rust, original → candidate | Native function size, original → candidate |
| --- | ---: | ---: | ---: | ---: | ---: |
| Intel Xeon 6975P-C, Clang 18.1.3 | 1.001–1.019 | 0.783–0.884 | 1.317–1.473 | 4/24 → 4/24 | 280 → 219 B |
| Arm Neoverse V3, Clang 18.1.3 | 0.942–1.005 | 0.705–0.894 | 1.174–1.596 | 1/12 → 3/12 | 252 → 216 B |
| Apple M1 virtual, Apple Clang 17 | 1.002–1.096 | 0.743–1.032 | 1.000–1.273 | 4/24 → 19/24 | 248 → 212 B |

The change reduces the median on 49 of 50 non-ASCII comparisons. On the first Apple run, mixed was 1.032× the original in one layout and 0.872× with the link order reversed. The independently scheduled repeat measured 0.879× and 0.873×. The two Intel schedules both showed an ASCII slowdown of about 1.9% in one layout. Even with the change, only 26/60 rows meet 1.2× Rust. On Intel the general step still tests for a continuation at a caller-supplied index. It also chooses the head mask before each continuation-stage branch and forms the scalar through dependent shifts. The optimized Rust walk advances a pointer from a known boundary, branches on width and composes longer scalars with independent shifts. These assembly differences suggest separate follow-up experiments. The general operation must still return finished when called at an arbitrary interior position.

## Code-placement control

The placement experiment compiles the saved, qualified LLVM into assembly and changes only the padding immediately before each function. The linker must put the two native entry points at the same residue modulo 128 bytes before any timing is accepted. Four placements use residues 0, 16, 32 and 48. Rust and both native methods return the same observed checksums and exercise the same work counters as before. [Placement-control run](https://github.com/apology-is-policy/villanelle/actions/runs/48840920485).

| CPU | ASCII, candidate/original | Other corpora, candidate/original | Other corpora, candidate/Rust |
| --- | ---: | ---: | ---: |
| AMD EPYC 7763 | 1.0000–1.0024 | 0.700–0.907 | 1.097–1.412 |
| Arm Neoverse N2 | 0.9999–1.0002 | 0.762–0.856 | 1.320–1.460 |

The two Linux placement runners use different CPU models from the ordinary-layout runs. In particular these results do not resolve the reproducible, layout-specific Intel ASCII difference.
