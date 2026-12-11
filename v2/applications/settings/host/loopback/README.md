# Loopback transport

The Rails module `../../loopback_http.rails` exposes a listener as an opaque
resource and returns its bound authority. The native adapter uses the listener
mechanism of the frozen settings host. It binds a nonblocking IPv4 socket
to `127.0.0.1` and asks the OS for the actual port. Port 0 selects an ephemeral
port. A successful call transfers one listener to its caller, which consumes
it with `release`. A bind error returns a message.

Run `smoke.sh /path/to/vn2` to check the Rails contracts and exercise both
native optimization levels. The C program connects to the returned authority,
checks that a second bind there fails, releases the first listener and binds
the same port again. Set `SANITIZE=1` to instrument the C and generated Rails
with AddressSanitizer.

The async `accept_cancellable` entry borrows its listener. Its adapter runs
the original nonblocking Rust accept operation from
`library/host/loopback_http_accept.rs`. When several waits are parked, the C
host polls the bound sockets to the earliest idle deadline and completes a
ready request. Withdrawing a parked request releases its state and preserves
the listener and any unaccepted peer. An accepted connection transfers to its
caller, which can close it through the public Rails entry.

The native tests connect to the younger of two live listeners, check idle
and invalid timeouts, cancel a task-set member and cancel an entry through a
scheduler callback. They observe EOF at the real clients after close. The
embedding program supplies the ready-task and cancellation callbacks. The
current waiting hook handles the listener and connection operations.

`receive_cancellable` uses the frozen polled HTTP/1.1 receiver and its pinned
`httparse` dependency. The selected request returns an owned method, target,
header map and UTF-8 body. The client test checks a body containing an embedded
NUL, duplicate reception on one connection, peer EOF, cancellation and all
selected header values through the generated C accessors. The native listener
and synchronous close now call the original shared implementations directly.

Responses and normal connection completion use the original polled send and
finish operations. A blocked send waits for writable readiness. A selected
finish releases its connection after the bounded drain. A withdrawn finish
leaves the resource in its original ownership slot for the compiled runtime
to release. The native peer compares complete GET, HEAD and method-disallowed
responses with their expected HTTP bytes and observes EOF.
