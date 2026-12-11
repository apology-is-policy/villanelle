# A module-local immutable literal region in generated code

This private candidate concatenates each V2 module’s interned text literals, including their terminating zeros, into one address-significant LLVM constant. Each existing literal name is an alias for its offset. The emitted clone helper checks both an unsigned offset and the available extent before reading the end byte. A nonempty span inside the table shares storage when followed by a zero. Other spans go through the ordinary independent copy. The external C owner and span descriptors keep their existing layouts.

The ordinary C tests supply a checked slice of a true generated literal, a foreign range ending immediately at a guard page, and a C callback that chooses between those two origins. They check exact outcomes, byte ownership, zero termination, empty representation, allocation count and requested bytes at both supported widths and optimization levels under AddressSanitizer. Mutation controls bypassing the terminator test and the range guard each fail. The baseline and candidate build on CP100 source at `20c20d26`. [Generated C comparisons and controls](https://github.com/apology-is-policy/villanelle/actions/runs/48849047767) · [strict run](https://github.com/apology-is-policy/villanelle/actions/runs/48848515850).

## Native costs

With 1,024 literals of 4,096 bytes each, the optimized C consumer calls the relevant public V2 entry 16,384 times per timed sample. Two warm-ups precede eleven timed samples. Every owner contributes to a checked checksum and is released when owning.

| Native host | Case | CP100 ns | Region ns |
| --- | --- | ---: | ---: |
| x86-64 Xeon 6975P-C | Whole literal | 145.58 | 3.49 |
| x86-64 | Foreign text | 36.63 | 36.59 |
| x86-64 | Unterminated literal prefix | 145.61 | 163.63 |
| x86-64 | Literal suffix | 146.08 | 4.89 |
| x86-64 | C return, alternating origin | 76.67 | 21.43 |
| arm64 Apple M1 | Whole literal | 326.48 | 3.97 |
| arm64 | Foreign text | 82.15 | 90.76 |
| arm64 | Unterminated literal prefix | 427.67 | 496.16 |
| arm64 | Literal suffix | 399.96 | 5.80 |
| arm64 | C return, alternating origin | 235.60 | 60.97 |

The same link retaining only one six-byte literal grew from 15,984 to 4,210,288 bytes on x86-64, and from 33,552 to 4,260,624 bytes on arm64. The x86-64 relocatable object shrank from 4,384,816 to 4,261,304 bytes, while its generated text grew from 37,600 to 37,833 bytes. The arm64 object shrank from 4,281,544 to 4,266,528 bytes and its text grew from 19,220 to 19,476 bytes. A smaller relocatable object therefore carried a substantial cost for consumers that used only one string. Retain the current production copy for the general target until independently collectible literal atoms can satisfy the link and lifetime requirements. [Raw timing and size matrices](results).

On Linux the usual native campaigns accepted all 300 programs per slice. Slice 3 made 32,202 allocations over 25,656 compiled runs (12,828 oracle runs). Slice 4 made 107,252 allocations over 69,804 compiled runs (34,902 oracle runs). Both reported zero findings. Source-level input generation and ownership rules were unchanged. The earlier workflow also ran a draft negative test, which failed on an earlier ownership assertion before reaching its intended guard-page control. The corrected two-platform focused run above exercises that whole foreign range first. [Native campaign logs](https://github.com/apology-is-policy/villanelle/actions/runs/48848502217).

## Reproduction

Build the candidate in this checkout and the reference compiler in an independent CP100 checkout. The driver invokes the existing frontend, certificate validator, C header and LLVM emitters, followed by Clang, the platform’s linker, and the actual generated executable.

```sh
cargo build --locked --manifest-path v2/Cargo.toml --bin vn2
python3 experiments/text_clone/native/run.py /path/to/cp100/vn2 v2/target/debug/vn2 /tmp/clone-native
cd v2
cargo run --release --locked -- fuzz --slice 3 --seed 1 --count 300 --native --seconds 10 --out /tmp/clone-s3
cargo run --release --locked -- fuzz --slice 4 --seed 1 --count 300 --native --seconds 10 --out /tmp/clone-s4
```

Per-module bounds recognize only storage in the originating module. The experiment measures linked native executables on Linux and macOS. Separately unloadable libraries, Wasm, COFF, a private provenance field in the real emitter and final executable layout for other linkers remain outside these measurements.
