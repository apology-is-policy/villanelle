"""Two ordinary loopback clients, using the frozen V1 fast-before-slow observation."""
import csv
import os
import select
import socket
import subprocess
import sys
import tempfile
import time
from pathlib import Path


def request(target, authority):
    return f"GET {target} HTTP/1.1\r\nHost: {authority}\r\nConnection: close\r\n\r\n".encode("ascii")


def response(stream, code, body):
    with stream.makefile("rb") as reader:
        text = reader.read()
    header, separator, content = text.partition(b"\r\n\r\n")
    assert separator and len(content) == len(body), text
    status, *fields = header.split(b"\r\n")
    assert status.split()[1] == str(code).encode() and content == body, text
    headers = dict(field.lower().split(b": ", 1) for field in fields)
    assert int(headers[b"content-length"]) == len(body)
    return code


def trial(binary, mode, target, delayed, root):
    child = subprocess.Popen([binary, mode, str(root / "settings.json")],
                             stdout=subprocess.PIPE, stderr=subprocess.PIPE, text=True)
    try:
        assert select.select([child.stdout], [], [], 4)[0], "no listener announcement"
        authority = child.stdout.readline().strip()
        address, port = authority.split(":")
        assert address == "127.0.0.1"
        endpoint = (address, int(port))
        with socket.create_connection(endpoint, timeout=4) as slow:
            full = request(target, authority)
            slow.sendall(full[:12])
            time.sleep(0.2)
            with socket.create_connection(endpoint, timeout=4) as fast:
                start = time.monotonic_ns()
                fast.sendall(request("/settings", authority))
                fast.shutdown(socket.SHUT_WR)
                ready = bool(select.select([fast], [], [], delayed)[0])
                if ready:
                    response(fast, 200, b"{}")
                    fast_ms = (time.monotonic_ns() - start) / 1e6
                release_ms = (time.monotonic_ns() - start) / 1e6
                slow.sendall(full[12:])
                slow.shutdown(socket.SHUT_WR)
                if not ready:
                    response(fast, 200, b"{}")
                    fast_ms = (time.monotonic_ns() - start) / 1e6
                expected = {"/settings": (200, b"{}"), "/study-fault": (500, b"Internal server error"),
                            "/study-after-write": (404, b"already sent")}
                slow_status = response(slow, *expected[target])
        trailing, stderr = child.communicate(timeout=4)
        assert child.returncode == 0 and trailing.strip() == "drained and released", (child.returncode, trailing, stderr)
        with socket.socket() as test:
            test.settimeout(1)
            assert test.connect_ex(endpoint) != 0, "listener still open after release"
        return (mode, target, int(ready), round(release_ms, 3), round(fast_ms, 3), slow_status, 200)
    finally:
        if child.poll() is None:
            child.kill()
            child.wait()


def main():
    binary = os.path.abspath(sys.argv[1])
    out = csv.writer(sys.stdout, lineterminator="\n")
    out.writerow(("member", "first_target", "fast_before_slow_suffix", "slow_suffix_ms",
                  "fast_complete_ms", "slow_status", "fast_status"))
    with tempfile.TemporaryDirectory() as name:
        root = Path(name)
        (root / "settings.json").write_text("{}")
        observations = []
        for target in ("/settings", "/study-fault", "/settings"):
            for mode in ("await", "nested", "split", "async-boundary"):
                row = trial(binary, mode, target, 1.15, root)
                out.writerow(row)
                sys.stdout.flush()
                observations.append(row)
        after_write = trial(binary, "async-boundary", "/study-after-write", 1.15, root)
        out.writerow(after_write)
        observations.append(after_write)
        for row in observations:
            if row[0] != "nested":
                assert row[2] == 1 and row[4] < 1000, row
            else:
                assert row[2] == 0 and row[4] >= 1000, row


if __name__ == "__main__":
    main()
