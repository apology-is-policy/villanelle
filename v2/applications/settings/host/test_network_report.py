"""Inspect typed arguments, effects and identity in the combined native report."""
import json
from pathlib import Path
import subprocess
import sys

binary, cwd = (Path(arg).resolve() for arg in sys.argv[1:])
process = subprocess.run([binary, "--json"], cwd=cwd, capture_output=True, check=True, timeout=15)
assert not process.stderr and process.stdout.count(b"\n") == 1
report = json.loads(process.stdout)
assert report["outcome"] == "completed" and report["fields"] == []


def number(value):
    return {"kind": "u32", "value": value}


def text(value):
    return {"kind": "string", "value": value}


def opaque(kind, token):
    return {"kind": "opaque", "value": {"ty": kind, "token": f"rust:{token}"}}


def primitive(name, args, outcome, fields, effects):
    return {"kind": "primitive", "operation": name, "arguments": args, "outcome": outcome,
            "fields": fields, "effects": effects}


events = report["events"]
assert [e["operation"] for e in events] == [
    "file_read", "file_read", "json_decode", "file_read", "json_decode", "http_listen",
    "file_read", "json_decode", "http_listen", "http_accept", "http_accept", "http_accept",
    "http_release", "http_close", "http_listen", "http_release",
], events
network = [e for e in events if e["operation"].startswith("http_")]
listener, next_listener = opaque("http_listener", 0), opaque("http_listener", 2)
connection = opaque("http_connection", 1)
first, second = (network[i]["fields"][1]["value"] for i in (0, 7))
for authority in (first, second):
    addr, port = authority.split(":")
    assert addr == "127.0.0.1" and 0 < int(port) <= 65535
error = network[1]["fields"][0]["value"]
assert error
expected = [
    primitive("http_listen", [number(0)], "listening", [listener, text(first)], ["net.listen"]),
    primitive("http_listen", [number(int(first.split(":")[1]))], "failed", [text(error)], ["net.listen"]),
    primitive("http_accept", [listener, number(0)], "failed", [text("idle timeout outside 1..60000 ms")], ["net.accept"]),
    primitive("http_accept", [listener, number(1)], "idle", [], ["net.accept"]),
    primitive("http_accept", [listener, number(2000)], "accepted", [connection], ["net.accept"]),
    primitive("http_release", [listener], "released", [], []),
    primitive("http_close", [connection], "closed", [], []),
    primitive("http_listen", [number(0)], "listening", [next_listener, text(second)], ["net.listen"]),
    primitive("http_release", [next_listener], "released", [], []),
]
assert network == expected, network
print("combined network report: nine exact socket events, three distinct resource tokens, ordered storage")
