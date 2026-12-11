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

## Run the application

Build a native executable with the four Rails entries. Each command accepts
one file path. The default entry displays the configuration.

```sh
v2/applications/settings/host/build.sh v2/target/debug/vn2 /tmp/settings
/tmp/settings --entry set -- "/tmp/my settings.json" theme dark
/tmp/settings --entry get -- "/tmp/my settings.json" theme
/tmp/settings --entry remove -- "/tmp/my settings.json" theme
/tmp/settings -- "/tmp/my settings.json"
```

The launcher writes the Rails emissions and the terminal outcome to standard
output. `done`, `saved` and `removed` return 0. Storage failures return 1, an
invalid key returns 2, a missing key returns 3 and an uncertain replacement
returns 4. A message on a terminal outcome uses the typed JSON field format
of the original CLI. Separate processes in the smoke exercise all five statuses,
including failed replacements at real filesystem destinations.

The original launcher's `--json` execution report, including file and output
events, is a separate application-port checkpoint. The current native command
uses the plain terminal format. The process statuses for `main` and `get` mirror
the annotations in `main.rails`; the generated C header exposes the outcome
tags. Carrying the annotations through to the header would let the launcher
follow a future status edit automatically.

To link a server module that imports both settings storage and the loopback
transport, run `build.sh --server MODULE.rails DRIVER.c VN2 OUTPUT`. The driver
includes `settings.h` and supplies the ready-task and cancellation callbacks.
The build emits one native-width header for both sets of C adapters. The
`loopback` Cargo feature includes the original socket host in the storage
archive so the final executable links a single Rust static library. The
combined smoke opens a socket only after reading and decoding the on-disk
configuration, checks duplicate binding, connects to its actual port and
observes client EOF after close.
