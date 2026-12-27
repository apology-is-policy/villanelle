"""Run the public settings entry with ordinary loopback clients and process signals."""
import argparse
from contextlib import contextmanager
import json
import os
from pathlib import Path
import select
import signal
import shutil
import socket
import subprocess
import tempfile
import time


def arguments(binary, data, port, budget, idle, structured=False):
    return [binary, *(["--json"] if structured else []), "--entry", "serve", "--",
            data, str(port), str(budget), str(idle)]


def invocation(binary, data, port, budget, idle, structured=False):
    return subprocess.run(arguments(binary, data, port, budget, idle, structured),
                          capture_output=True, timeout=8)


@contextmanager
def serving(binary, data, budget, idle):
    proc = subprocess.Popen(arguments(binary, data, 0, budget, idle),
                            stdout=subprocess.PIPE, stderr=subprocess.PIPE)
    try:
        assert select.select([proc.stdout], [], [], 5)[0], "no address while service is listening"
        line = proc.stdout.readline().decode("ascii").rstrip("\n")
        prefix = "http://127.0.0.1:"
        assert line.startswith(prefix), (line, proc.poll())
        port = int(line[len(prefix):])
        assert line == f"{prefix}{port}" and 0 < port <= 65535, line
        yield proc, ("127.0.0.1", port)
    finally:
        if proc.poll() is None:
            proc.kill()
        proc.communicate()


def finish(proc, endpoint, expected):
    out, err = proc.communicate(timeout=6)
    assert (proc.returncode, out, err) == (0, expected, b""), (proc.returncode, out, err)
    with socket.socket() as check:
        check.settimeout(1)
        assert check.connect_ex(endpoint) != 0, "listener still open after completion"


def request(endpoint, target):
    return (f"GET {target} HTTP/1.1\r\nHost: {endpoint[0]}:{endpoint[1]}\r\n"
            "Connection: close\r\n\r\n").encode("ascii")


def reply(stream, status, body, media):
    with stream.makefile("rb") as wire:
        answer = wire.read()
    expected = (f"HTTP/1.1 {status}\r\nContent-Length: {len(body)}\r\nContent-Type: {media}\r\n"
                "Connection: close\r\nCache-Control: no-store\r\nX-Content-Type-Options: nosniff\r\n"
                "\r\n").encode("ascii") + body
    assert answer == expected, (answer, expected)


def put_fields(binary, data):
    original = '{ "雪": "old",  "keep": "čaj" }\n'.encode()
    data.write_bytes(original)
    rejected = [
        ('{"key":"雪"}', b"Expected exactly two string fields: key and value"),
        ('{"other":"x","value":"updated"}', b"Missing key field"),
        ('{"key":"雪","other":"x"}', b"Missing value field"),
    ]
    with serving(binary, data, len(rejected) + 1, 3000) as (proc, endpoint):
        def put(document, status, expected, media):
            body = document.encode("utf-8")
            headers = (f"PUT /settings HTTP/1.1\r\nHost: {endpoint[0]}:{endpoint[1]}\r\n"
                       f"Content-Type: application/json\r\nContent-Length: {len(body)}\r\n\r\n")
            with socket.create_connection(endpoint, timeout=5) as peer:
                peer.sendall(headers.encode("ascii") + body)
                peer.shutdown(socket.SHUT_WR)
                reply(peer, status, expected, media)

        for document, diagnostic in rejected:
            put(document, "400 Bad Request", diagnostic, "text/plain; charset=utf-8")
            assert data.read_bytes() == original, document

        put('{"value":"","key":"雪"}', "200 OK", b'{"saved":true}', "application/json")
        assert json.loads(data.read_bytes()) == {"雪": "", "keep": "čaj"}
        finish(proc, endpoint, b"completed\n")


def clients(binary, data, slow_target, slow_status, slow_body, slow_media, tail):
    with serving(binary, data, 2, 3000) as (proc, endpoint):
        full = request(endpoint, slow_target)
        with socket.create_connection(endpoint, timeout=5) as slow:
            slow.sendall(full[:12])
            time.sleep(0.2)
            start = time.monotonic_ns()
            with socket.create_connection(endpoint, timeout=5) as fast:
                fast.sendall(request(endpoint, "/settings"))
                fast.shutdown(socket.SHUT_WR)
                reply(fast, "200 OK", b"{}", "application/json")
            elapsed_ms = (time.monotonic_ns() - start) / 1e6
            assert elapsed_ms < 1000, elapsed_ms
            slow.sendall(full[12:])
            slow.shutdown(socket.SHUT_WR)
            reply(slow, slow_status, slow_body, slow_media)
        finish(proc, endpoint, tail)
    return elapsed_ms


def cancelled(binary, data, signum):
    with serving(binary, data, 8, 30000) as (proc, endpoint):
        with socket.create_connection(endpoint, timeout=5) as waiting:
            waiting.sendall(b"GET /setting")
            time.sleep(0.2)
            start = time.monotonic()
            proc.send_signal(signum)
            reply(waiting, "503 Service Unavailable", b"Service is shutting down",
                  "text/plain; charset=utf-8")
            assert time.monotonic() - start < 5
        finish(proc, endpoint, b"stopped\n")


def second_signal(binary, data):
    with serving(binary, data, 8, 30000) as (proc, endpoint):
        proc.send_signal(signal.SIGSTOP)
        _, status = os.waitpid(proc.pid, os.WUNTRACED)
        assert os.WIFSTOPPED(status)
        proc.send_signal(signal.SIGINT)
        proc.send_signal(signal.SIGTERM)
        proc.send_signal(signal.SIGCONT)
        out, err = proc.communicate(timeout=5)
        assert proc.returncode in (130, 143) and not out and not err, (proc.returncode, out, err)
        with socket.socket() as check:
            check.settimeout(1)
            assert check.connect_ex(endpoint) != 0


def reports(binary, data):
    for pos, bad in [(0, "4294967296"), (1, "-1"), (2, ""), (0, " 0"),
                     (0, "0 "), (1, "+"), (2, "0x1"), (2, "１２")]:
        values = ["0", "1", "3"]
        values[pos] = bad
        got = invocation(binary, data, *values)
        assert (got.returncode, got.stdout) == (1, b""), got
        assert b"invalid U32 argument" in got.stderr, got
    for values in [(65536, 1, 1), (0, 0, 1), (0, 1000001, 1), (0, 1, 0),
                   (0, 1, 60001), (4294967295, 1, 1)]:
        got = invocation(binary, data, *values, structured=True)
        assert (got.returncode, got.stderr) == (2, b""), got
        report = json.loads(got.stdout)
        assert (report["outcome"], report["fields"], report["events"]) == (
            "invalid_configuration", [], []), report
    got = invocation(binary, data, "+000", "01", "0005", structured=True)
    assert (got.returncode, got.stderr) == (0, b""), got
    report = json.loads(got.stdout)
    assert report["outcome"] == "idle" and report["fields"] == [], report
    events = report["events"]
    assert [e.get("operation", e["kind"]) for e in events] == [
        "http_listen", "emit", "http_accept", "http_release"], events
    authority = events[0]["fields"][1]["value"]
    assert events[1]["message"] == f"http://{authority}" and authority.startswith("127.0.0.1:")
    assert events[2]["outcome"] == "idle" and events[3]["outcome"] == "released", events
    with socket.socket() as occupied:
        occupied.bind(("127.0.0.1", 0))
        occupied.listen()
        got = invocation(binary, data, occupied.getsockname()[1], 1, 500, structured=True)
    assert (got.returncode, got.stderr) == (1, b""), got
    report = json.loads(got.stdout)
    assert report["outcome"] == "failed" and report["fields"][0]["value"], report
    assert [(e["operation"], e["outcome"]) for e in report["events"]] == [
        ("http_listen", "failed")], report


def faulting_service(work, compiler):
    # The production source supervises both send and cleanup. Bound the changes
    # to one test endpoint and one successful 404 response in the temporary copy.
    host = Path(__file__).resolve().parent
    app = work / "faulting-service"
    app.mkdir()
    for name in ("main.rails", "server.rails", "http.rails", "loopback_http.rails",
                 "settings.rails", "json_file.rails"):
        shutil.copyfile(host.parent / name, app / name)
    path = app / "server.rails"
    source = path.read_text(encoding="utf-8")
    route = "│ ■ Δ http.route(path, authority, method, target, headers, body)"
    send = "│ ■ Δ await transport.send(~connection, status, body, media, allow): sent │ failed"
    assert source.count(route) == source.count(send) == 1
    fault_before = '│ ? target = "/before-send" → fault "before response"'
    source = source.replace(route, fault_before + "\n" + route)
    source = source.replace(send, """│ Δ await transport.send(~connection, status, body, media, allow): sent │ failed → ■
│ ? status = 404 → fault "after response"
│ ■ sent""")
    status = "invalid_configuration ↦ 2"
    assert source.count(status) == 1
    source = source.replace(status, "invalid_configuration ↦ 41")
    path.write_text(source, encoding="utf-8")
    subprocess.run([compiler, "format", path, "--write"], check=True)
    binary = app / "settings"
    subprocess.run([host / "build.sh", "--entry-source", app / "main.rails", compiler, binary], check=True)
    return binary


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("binary", type=Path)
    parser.add_argument("--compiler", type=Path, help="build the before/after-send fault cases")
    args = parser.parse_args()
    binary = args.binary.resolve()
    assert b"--entry serve" in subprocess.check_output([binary, "--help"])
    with tempfile.TemporaryDirectory() as work:
        data = Path(work) / "--settings ☃.json"
        reports(binary, data)
        put_fields(binary, Path(work) / "put.json")
        with serving(binary, data, 1, 20) as (proc, endpoint):
            finish(proc, endpoint, b"idle\n")
        times = [clients(binary, data, "/settings", "200 OK", b"{}", "application/json",
                         b"completed\n") for _ in range(3)]
        cancelled(binary, data, signal.SIGTERM)
        cancelled(binary, data, signal.SIGINT)
        second_signal(binary, data)
        if args.compiler:
            found = shutil.which(str(args.compiler))
            assert found, f"compiler unavailable: {args.compiler}"
            fault_binary = faulting_service(Path(work), Path(found).resolve())
            changed = invocation(fault_binary, data, 65536, 1, 1)
            assert (changed.returncode, changed.stdout, changed.stderr) == (
                41, b"invalid_configuration\n", b""), changed
            client_cases = [
                ("/before-send", "500 Internal Server Error", b"Internal server error", b"before response"),
                ("/missing", "404 Not Found", b"Unknown endpoint", b"after response"),
            ]
            for target, status, body, diagnostic in client_cases:
                clients(fault_binary, data, target, status, body, "text/plain; charset=utf-8",
                        diagnostic + b"\ncompleted\n")
        assert not data.exists()
    print("ready client completed before the slow suffix (ms):", ", ".join(f"{n:.3f}" for n in times))


if __name__ == "__main__":
    main()
