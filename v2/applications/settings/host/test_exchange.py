"""Exercise the generated settings exchange, its socket and its on-disk configuration."""
import json
from pathlib import Path
import socket
import subprocess
import sys
import tempfile


def request(executable, path, make_request):
    server = subprocess.Popen([executable, path], stdout=subprocess.PIPE, stderr=subprocess.PIPE)
    try:
        authority = server.stdout.readline().decode("ascii").strip()
        address, port = authority.split(":")
        assert address == "127.0.0.1"
        with socket.create_connection((address, int(port)), timeout=5) as peer:
            peer.sendall(make_request(authority))
            peer.shutdown(socket.SHUT_WR)
            with peer.makefile("rb") as response:
                wire = response.read()
        out, err = server.communicate(timeout=10)
        assert (server.returncode, out, err) == (0, b"", b""), (server.returncode, out, err)
        return wire
    finally:
        if server.poll() is None:
            server.kill()
        server.communicate()


def http(executable, path, method, target, status, expected, media, *, body="", allow="", host=None):
    data = body.encode()
    def frame(authority):
        return (
            f"{method} {target} HTTP/1.1\r\nHost: {host or authority}\r\n"
            f"Content-Type: application/json\r\nContent-Length: {len(data)}\r\n\r\n"
        ).encode("ascii") + data

    expected_bytes = expected.encode()
    headers = (
        f"HTTP/1.1 {status}\r\nContent-Length: {len(expected_bytes)}\r\nContent-Type: {media}\r\n"
        "Connection: close\r\nCache-Control: no-store\r\nX-Content-Type-Options: nosniff\r\n"
    )
    if allow:
        headers += f"Allow: {allow}\r\n"
    actual = request(executable, path, frame)
    wanted = (headers + "\r\n").encode() + (b"" if method == "HEAD" else expected_bytes)
    assert actual == wanted, (actual, wanted)


def check(executable, path):
    plain = "text/plain; charset=utf-8"
    encoded = "application/json"
    http(executable, path, "GET", "/settings", "200 OK", "{}", encoded)
    assert not path.exists()
    edit = '{"key":"theme","value":"雪"}'
    http(executable, path, "PUT", "/settings", "200 OK", '{"saved":true}', encoded, body=edit)
    saved = path.read_bytes()
    assert json.loads(saved) == {"theme": "雪"}
    http(executable, path, "POST", "/lookup", "200 OK", '{\n  "value": "雪"\n}', encoded,
         body='{"key":"theme"}')
    http(executable, path, "HEAD", "/settings", "405 Method Not Allowed", "Method not allowed",
         plain, allow="GET, PUT")
    http(executable, path, "PUT", "/settings", "403 Forbidden", "Host must match the listening address",
         plain, host="wrong", body='{"key":"theme","value":"overwritten"}')
    assert path.read_bytes() == saved
    http(executable, path, "POST", "/remove", "200 OK", '{"removed":true}', encoded,
         body='{"key":"theme"}')
    assert json.loads(path.read_bytes()) == {}
    http(executable, path, "POST", "/lookup", "404 Not Found", "Setting not found", plain,
         body='{"key":"theme"}')
    assert request(executable, path, lambda authority: b"") == b""


if __name__ == "__main__":
    with tempfile.TemporaryDirectory() as directory:
        check(sys.argv[1], Path(directory) / "settings.json")
    print("settings exchange: eight real clients, exact HTTP bytes, persisted edits and EOF")
