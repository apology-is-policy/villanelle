"""Compare selected transport outcomes in the real combined host's JSON report."""
import json
from pathlib import Path
import subprocess
import sys

binary = Path(sys.argv[1]).resolve()
run = subprocess.run([binary], check=True, capture_output=True, timeout=30)
assert not run.stderr and run.stdout.count(b"\n") == 1
report = json.loads(run.stdout)
assert report["outcome"] == "completed" and report["fields"] == []


def text(s):
    return {"kind": "string", "value": s}


def number(n):
    return {"kind": "u32", "value": n}


def opaque(ty, n):
    return {"kind": "opaque", "value": {"ty": ty, "token": f"rust:{n}"}}


def event(name, args, outcome, fields, effects):
    return {"kind": "primitive", "operation": name, "arguments": args, "outcome": outcome,
            "fields": fields, "effects": effects}


groups = []
for item in report["events"]:
    if item["operation"] == "http_listen":
        groups.append([])
    groups[-1].append(item)

read, write = ["net.read"], ["net.write"]
outcomes = ["request", "malformed", "headers_too_large", "body_too_large", "unsupported_transfer",
            "unsupported_expectation", "timed_out", "cancelled", "disconnected",
            "withdrawn", "fault"]
assert len(groups) == len(outcomes)
for i, (events, selected) in enumerate(zip(groups, outcomes)):
    listener = opaque("http_listener", 2*i)
    connection = opaque("http_connection", 2*i+1)
    addr = events[0]["fields"][1]
    assert addr["kind"] == "string" and addr["value"].startswith("127.0.0.1:")
    expected = [
        event("http_listen", [number(0)], "listening", [listener, addr], ["net.listen"]),
        event("http_accept", [listener, number(2000)], "accepted", [connection], ["net.accept"]),
        event("http_release", [listener], "released", [], []),
    ]
    if selected == "withdrawn":
        # The second receive proves the first actually started. Only the
        # second has a selected host result and belongs in the report.
        expected.extend([
            event("http_receive", [connection], "failed", [text("request reception already started")], read),
            event("http_close", [connection], "closed", [], []),
        ])
    elif selected == "fault":
        expected.append(event("http_connection.release", [connection], "released", [], []))
    elif selected == "request":
        contents = text("A\0☃")
        headers = {"kind": "construct", "value": {"ty": "map<String,String>", "name": "map",
            "fields": [text("content-length"), text("5"), text("host"), addr, text("x-trace"), text("yes")]}}
        expected.append(event("http_receive", [connection], selected,
                              [text("POST"), text("/trace"), headers, contents], read))
        expected.append(event("http_receive", [connection], "failed",
                              [text("request reception already started")], read))
        args = [contents, text("text/plain; charset=utf-8"), text("GET, HEAD")]
        expected.append(event("http_send", [connection, number(201), *args], "failed",
                              [text("unsupported response status")], write))
        expected.append(event("http_send", [connection, number(200), *args], "sent", [], write))
        expected.append(event("http_reply_failure", [connection], "unavailable", [], write))
        expected.append(event("http_finish", [connection], "closed", [], write))
    else:
        fields = [text("HTTP/1.1 required")] if selected == "malformed" else []
        expected.append(event("http_receive", [connection], selected, fields, read))
        if selected == "malformed":
            expected.append(event("http_reply_failure", [connection], "sent", [], write))
        elif selected == "disconnected":
            failure = events[4]["fields"][0]["value"]
            assert failure
            expected.append(event("http_reply_failure", [connection], "failed", [text(failure)], write))
        expected.append(event("http_close", [connection], "closed", [], []))
    assert events == expected, (selected, events)

print("combined data report: 10 receive alternatives, NUL and Unicode, typed headers, send, finish and all fallback outcomes, withdrawal and fault release")
