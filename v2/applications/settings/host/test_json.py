"""Check the execution report against independent expectations at the native process boundary."""
import json
from pathlib import Path
import subprocess
import sys

binary = Path(sys.argv[1]).resolve()
work = Path(sys.argv[2]).resolve()
path = "--json"
file = work / path


def text(s):
    return {"kind": "string", "value": s}


def mapping(pairs):
    fields = [text(s) for pair in sorted(pairs) for s in pair]
    return {"kind": "construct", "value": {"name": "map", "ty": "map<String,String>", "fields": fields}}


def primitive(name, arguments, outcome, fields, effects=()):
    return {"kind": "primitive", "operation": name, "arguments": arguments,
            "outcome": outcome, "fields": fields, "effects": list(effects)}


def emit(message):
    return {"kind": "emit", "message": message}


def observe(entry, args, status, filename=path):
    options = ["--json"]
    if entry:
        options += ["--entry", entry]
    proc = subprocess.run([binary, *options, "--", filename, *args], cwd=work,
                          capture_output=True, timeout=15)
    assert proc.returncode == status and proc.stderr == b"", (proc.returncode, proc.stderr)
    return json.loads(proc.stdout)


def expect(entry, args, status, outcome, events):
    assert observe(entry, args, status) == {"outcome": outcome, "fields": [], "events": events}


limit = {"kind": "u32", "value": 1048576}


def read(outcome, fields):
    return primitive("file_read", [text(path), limit], outcome, fields, ["file.read"])


def encoded(values, data):
    return primitive("json_encode", [mapping(values)], "encoded", [text(data)])


def decoded(data, values):
    return primitive("json_decode", [text(data)], "decoded", [mapping(values)])


def replaced(data):
    return primitive("file_replace", [text(path), text(data), limit], "replaced", [], ["file.write"])


expect(None, [], 0, "done", [read("missing", []), encoded([], "{}"), emit("{}")])
expect("set", [" invalid", "value"], 2, "invalid_key", [])
expect("get", [""], 2, "invalid_key", [emit("A key must be nonempty and have no surrounding whitespace.")])
value = 'a\n"☃'
pairs = [("key", value)]
data = json.dumps(dict(pairs), ensure_ascii=False, indent=2)
expect("set", ["key", value], 0, "saved", [read("missing", []), encoded(pairs, data), replaced(data)])
assert file.read_text(encoding="utf-8") == data
expect("get", ["key"], 0, "done", [read("read", [text(data)]), decoded(data, pairs), emit(value)])
expect("remove", ["absent"], 3, "missing", [read("read", [text(data)]), decoded(data, pairs)])
expect("remove", ["key"], 0, "removed", [read("read", [text(data)]), decoded(data, pairs),
                                           encoded([], "{}"), replaced("{}")])
# The trace snapshots the decoded input before the map is mutated, including NULs
# and the full, tree-backed map that the host returned.
many = [(f"{i:03}", "x\0y" if i == 51 else f"v{i}") for i in reversed(range(81))]
source = json.dumps(dict(many))
file.write_text(source)
remaining = [(k, v) for k, v in many if k != "051"]
after = json.dumps(dict(sorted(remaining)), ensure_ascii=False, indent=2)
expect("remove", ["051"], 0, "removed", [read("read", [text(source)]), decoded(source, many),
                                          encoded(remaining, after), replaced(after)])
assert json.loads(file.read_text()) == dict(remaining)

invalid = '{"duplicate":"x","duplicate":"y"}'
file.write_text(invalid)
report = observe("set", ["k", "v"], 1)
[field] = report["fields"]
assert field["kind"] == "string" and "duplicate key: duplicate" in field["value"], field
assert report == {"outcome": "invalid_file", "fields": [field], "events": [
    read("read", [text(invalid)]), primitive("json_decode", [text(invalid)], "invalid", [field])]}
assert file.read_text() == invalid
file.write_bytes(b" " * (1 + 1048576))
expect("get", ["k"], 1, "failed", [read("too_large", []), emit("The settings file exceeds 1 MiB.")])
missing_parent = "absent-parent/no-file.json"
failure = observe("set", ["key", value], 1, missing_parent)
[reason] = failure["fields"]
assert reason["kind"] == "string" and "os error" in reason["value"]
assert failure == {"outcome": "storage_failed", "fields": [reason], "events": [
    primitive("file_read", [text(missing_parent), limit], "missing", [], ["file.read"]),
    encoded(pairs, data),
    primitive("file_replace", [text(missing_parent), text(data), limit], "write_failed", [reason], ["file.write"])]}
print("settings JSON: 11 complete process reports with typed fields, ordered host calls and effects")
