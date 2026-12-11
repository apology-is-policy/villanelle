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
