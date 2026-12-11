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

Build the settings executable with its file entries and loopback HTTP service.
The default entry displays the configuration.

```sh
v2/applications/settings/host/build.sh v2/target/debug/vn2 /tmp/settings
/tmp/settings --entry set -- "/tmp/my settings.json" theme dark
/tmp/settings --entry get -- "/tmp/my settings.json" theme
/tmp/settings --entry remove -- "/tmp/my settings.json" theme
/tmp/settings -- "/tmp/my settings.json"
/tmp/settings --entry serve -- "/tmp/my settings.json" 0 64 3000
```

The launcher writes the Rails emissions and the terminal outcome to standard
output. `done`, `saved` and `removed` return 0. Storage failures return 1, an
invalid key returns 2, a missing key returns 3 and an uncertain replacement
returns 4. A message on a terminal outcome uses the typed JSON field format
of the original CLI. Separate processes in the smoke exercise all five statuses,
including failed replacements at real filesystem destinations.

Use `--json` to write the execution report as a single JSON object with
`events`, the terminal `outcome` and typed `fields`. In execution order it
records the four settings host operations actually called, their typed
arguments and results, their declared effects and any Rails `emit` messages.
Keys and values appear in order in the typed map representation. Local Rails
string trimming produces no host event. The V2 storage declaration gives
`file_replace` the effect `file.write`. The original V1 manifest names that
effect `file.replace`. These reports can include the configuration's plaintext
values.

The process statuses for `main`, `get` and `serve` come
from the `↦` annotations in their final Rails contracts. The generated header
exports them as `VN2_STATUS_<CONTROL>_<OUTCOME>`. The launcher keeps the
original manifest mappings for `set` and `remove`, whose `auto` contracts
declare no statuses. The smoke rebuilds the executable after changing two
status annotations and checks the new exit codes in separate processes.

The four arguments to `serve` are the file path, port, maximum number of
connections and idle timeout in milliseconds. Use port zero to select an
available loopback port. Plain mode writes and flushes the URL when the
listener opens. JSON mode emits a single report when the entry returns.
`completed`, `idle` and `stopped` exit with status 0. Opening the listener
can return `failed` with a message and status 1. Values outside the Rails
configuration limits return `invalid_configuration` and status 2. SIGINT or
SIGTERM cancels the accept and lets active connections finish shutdown. A
second signal terminates the process with status 128 plus the signal number.

The custom build form `build.sh --entry-source MAIN.rails VN2 OUTPUT` also
accepts a source providing only the original file contracts. The serving
entry and loopback adapters are selected from the generated header.

To link a server module that imports both settings storage and the loopback
transport, run `build.sh --server MODULE.rails DRIVER.c VN2 OUTPUT`. The driver
includes `settings.h` and supplies the ready-task and cancellation callbacks.
The build emits one native-width header for both sets of C adapters. The
`loopback` Cargo feature includes the original socket host in the storage
archive so the final executable links a single Rust static library. The
combined smoke opens a socket only after reading and decoding the on-disk
configuration, checks duplicate binding, connects to its actual port and
observes client EOF after close.

The combined host records completed socket operations in the same JSON event
list as file and JSON operations. Listener and connection identities use
the frozen host's process-wide `rust:N` tokens. The selected `http_accept`
event borrows the listener's token and returns a fresh connection token on
success. `http_release` and `http_close` record their consumed owners.
Names and effects follow the Rails extern declarations. Structured reporting
is enabled per invocation; the standalone socket crate has its own Cargo
feature for these identities.

Completed receives include their selected payload, including the typed map of
headers and the UTF-8 body. Completed sends record the status, body, media
and Allow value while the generated input slots still own them. Finishes and
contingency replies record the same connection token. Requests withdrawn by
the scheduler have no selected host result. An ordinary host-selected
`cancelled` receive has a `cancelled` event. The report can contain complete
request and response bodies.
