"""Measure the frozen v1 native slow-client regression on a built settings server."""
import argparse
import hashlib
import json
from pathlib import Path
import selectors
import socket
import subprocess
import tempfile
import time


def receive(stream):
    chunks = []
    while chunk := stream.recv(65536):
        chunks.append(chunk)
    text = b"".join(chunks).decode("utf-8")
    headers, body = text.split("\r\n\r\n", 1)
    status, *fields = headers.split("\r\n")
    version, code, _ = status.split(" ", 2)
    assert version == "HTTP/1.1"
    values = {k.lower(): v.strip() for k, v in (f.split(":", 1) for f in fields)}
    assert int(values["content-length"]) == len(body.encode("utf-8"))
    assert values["connection"].lower() == "close"
    return int(code), body


def trial(binary, diagnostic):
    with tempfile.TemporaryDirectory() as tmp:
        data = Path(tmp) / "settings.json"
        process = subprocess.Popen(
            [binary, "--entry", "serve", "--", data, "0", "2", "3000"],
            stdout=subprocess.PIPE,
            stderr=subprocess.PIPE,
        )
        clock_start = time.monotonic_ns()
        try:
            with selectors.DefaultSelector() as selector:
                selector.register(process.stdout, selectors.EVENT_READ)
                assert selector.select(timeout=10), "listener startup exceeded ten seconds"
            banner = process.stdout.readline().strip().decode()
            assert banner.startswith("http://127.0.0.1:"), banner
            authority = banner.removeprefix("http://")
            address = ("127.0.0.1", int(authority.partition(":")[2]))
            request = f"GET /settings HTTP/1.1\r\nHost: {authority}\r\nContent-Length: 0\r\n\r\n".encode()
            with socket.create_connection(address, timeout=5) as slow:
                slow.sendall(request[:12])
                time.sleep(0.2)
                fast_start = time.monotonic_ns()
                with socket.create_connection(address, timeout=5) as fast:
                    fast.sendall(request)
                    fast.shutdown(socket.SHUT_WR)
                    fast_reply = receive(fast)
                fast_ms = (time.monotonic_ns() - fast_start) / 1e6
                if not diagnostic:
                    assert fast_ms < 1000, f"fast took {fast_ms:.3f} ms"
                    assert fast_reply == (200, "{}"), fast_reply
                try:
                    slow.sendall(request[12:])
                    slow.shutdown(socket.SHUT_WR)
                except OSError:
                    if not diagnostic:
                        raise
                slow_reply = receive(slow)
                if not diagnostic:
                    assert slow_reply == (200, "{}"), slow_reply
            tail, errors = process.communicate(timeout=15)
            assert process.returncode == 0 and b"completed" in tail and not errors
            with socket.socket() as finished:
                finished.settimeout(1)
                refused = finished.connect_ex(address) != 0
            assert refused and not data.exists()
            return dict(
                fast_ms=round(fast_ms, 3),
                total_ms=round((time.monotonic_ns() - clock_start) / 1e6, 3),
                fast_reply=fast_reply,
                slow_reply=slow_reply,
                reconnect_refused=refused,
                file_created=data.exists(),
                exit_code=process.returncode,
                stdout=tail.decode().strip(),
            )
        finally:
            if process.poll() is None:
                process.kill()
                process.wait(timeout=5)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("binary", type=Path)
    parser.add_argument("--trials", type=int, default=5)
    parser.add_argument("--diagnostic", action="store_true", help="collect HTTP outcomes and timings without applying the frozen regression threshold")
    args = parser.parse_args()
    assert args.trials > 0
    binary = args.binary.resolve()
    result = {
        "sha256": hashlib.sha256(binary.read_bytes()).hexdigest(),
        "diagnostic": args.diagnostic,
        "trials": [trial(binary, args.diagnostic) for _ in range(args.trials)],
    }
    print(json.dumps(result, indent=2))


if __name__ == "__main__":
    main()
