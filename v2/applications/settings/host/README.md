# Native settings storage

The adapter implements the four extern controls in `../json_file.rails` using
the same bounded UTF-8 reads, staged file replacements and strict JSON codec
as the original settings application. Its standalone Cargo package builds a
static library. The V2 compiler and oracle keep their existing dependencies.

From the repository root, run the storage controls against a temporary directory:

```sh
cargo build --manifest-path v2/Cargo.toml --locked --bin vn2
v2/applications/settings/host/smoke.sh v2/target/debug/vn2
```

Set `SANITIZE=1` to instrument the C shim and generated Rails code with
AddressSanitizer. On Linux, `ASAN_OPTIONS=detect_leaks=1` also checks allocations
still live at exit. The smoke checks byte-for-byte JSON output, duplicate keys,
size limits, failed reads and writes, uncertain replacement, and an 81-entry
map produced by a real Rails insertion.

For another native consumer, emit its header as `settings.h` and its LLVM with
the same `vn2 --usize` width as the C host. Link the compiled LLVM, `adapter.c`
and `libvillanelle_settings_host.a` as shown in `smoke.sh`. The JSON decoder
takes ownership of its text argument on both outcomes. The encoder borrows its
map, including tree-backed maps. Drop a returned map with
`vn2_map_string_string_drop` and release any returned string with nonzero
`cap` using C `free`.
