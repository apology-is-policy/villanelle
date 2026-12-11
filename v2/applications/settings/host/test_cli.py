"""Launch a separate native process for every operation."""
import errno
import json
import os
from pathlib import Path
import subprocess
import sys
import time

binary = Path(sys.argv[1]).resolve()
work = Path(sys.argv[2]).resolve()
name = "--settings file ☃.json"
path = work / name


def run(entry, args, status, expected=None):
    command = [binary, "--entry", entry, "--", *args] if entry else [binary, "--", *args]
    p = subprocess.run(command, cwd=work, capture_output=True, timeout=15)
    assert p.returncode == status and p.stderr == b"", (p.returncode, p.stdout, p.stderr)
    if expected is not None:
        assert p.stdout == expected.encode(), (p.stdout, expected)
    return p.stdout


def field(output, outcome):
    prefix, fields = output.decode().split(" ", 1)
    assert prefix == outcome, output
    [value] = json.loads(fields)
    assert value["kind"] == "string" and value["value"], value
    return value["value"]


# The literal '--' keeps option-shaped paths, keys and values intact.
key = "--a key ☃"
value = '--v with spaces, a newline\n"and quotes"'
run(None, [name], 0, "{}\ndone\n")
assert not path.exists()
run("set", [name, key, value], 0, "saved\n")
assert json.loads(path.read_text(encoding="utf-8")) == {key: value}
run("get", [name, key], 0, value + "\ndone\n")
run(None, [name], 0, json.dumps({key: value}, ensure_ascii=False, indent=2) + "\ndone\n")
run("set", [name, key, ""], 0, "saved\n")
run("get", [name, key], 0, "\ndone\n")
run("remove", [name, key], 0, "removed\n")
run("remove", [name, key], 3, "missing\n")
run("get", [name, key], 3, "No setting has that key.\nmissing\n")
run("set", [name, "\u3000bad", "x"], 2, "invalid_key\n")
run("get", [name, ""], 2, "A key must be nonempty and have no surrounding whitespace.\ninvalid_key\n")
assert path.read_bytes() == b"{}"

bad = b'{"a":"one","a":"two"}'
path.write_bytes(bad)
assert "duplicate key: a" in field(run("set", [name, key, value], 1), "invalid_file")
assert path.read_bytes() == bad
path.write_bytes(b"{" + b" " * (1 << 20))
run("get", [name, "a"], 1, "The settings file exceeds 1 MiB.\nfailed\n")
run("remove", [name, key], 1, "too_large\n")
path.write_bytes(b'{"a":"x\\u0000y"}')
run("get", [name, "a"], 0, "x\0y\ndone\n")
assert "os error" in field(run("set", ["absent/file", "a", "b"], 1), "storage_failed")
for extra in (["--entry", "set", "--", name, "a"], ["--entry", "unknown", "--", name],
              ["--entry", "get", "--", name, b"\xff"]):
    p = subprocess.run([binary, *extra], cwd=work, capture_output=True, timeout=10)
    assert p.returncode == 1 and p.stdout == b"" and p.stderr, (p.returncode, p.stderr)
    if extra[-1] == b"\xff":
        assert b"UTF-8" in p.stderr

# Guarantee that load has opened the original file before changing what rename
# will find. The storage adapter, filesystem and rename error are all real.
def uncertain(entry, args, source, json_output=False):
    mode = ["--json"] if json_output else []
    dest = work / ("fifo-" + entry + ("-json" if json_output else ""))
    os.mkfifo(dest)
    p = subprocess.Popen([binary, *mode, "--entry", entry, "--", dest, *args], cwd=work,
                         stdout=subprocess.PIPE, stderr=subprocess.PIPE)
    try:
        until = time.monotonic() + 10
        while True:
            try:
                fd = os.open(dest, os.O_WRONLY | os.O_NONBLOCK)
                break
            except OSError as e:
                if e.errno != errno.ENXIO or p.poll() is not None or time.monotonic() > until:
                    raise
                time.sleep(0.01)
        with os.fdopen(fd, "wb") as writer:
            dest.unlink()
            dest.mkdir()
            writer.write(source)
        out, err = p.communicate(timeout=10)
        assert p.returncode == 4 and err == b"", (p.returncode, out, err)
        assert dest.is_dir()
        if json_output:
            report = json.loads(out)
            assert report["outcome"] == "commit_uncertain", report
            [message] = report["fields"]
            assert message["kind"] == "string" and "os error" in message["value"]
            events = report["events"]
            assert [e["operation"] for e in events] == [
                "file_read", "json_decode", "json_encode", "file_replace"]
            assert events[-1] == {"kind": "primitive", "operation": "file_replace",
                "arguments": [events[0]["arguments"][0], events[-2]["fields"][0], events[0]["arguments"][1]],
                "outcome": "commit_uncertain", "fields": [message], "effects": ["file.write"]}
        else:
            assert "os error" in field(out, "commit_uncertain")
    finally:
        if p.poll() is None:
            p.kill()
            p.wait()


for json_output in (False, True):
    uncertain("set", ["a", "b"], b"{}", json_output)
    uncertain("remove", ["a"], b'{"a":"b"}', json_output)
assert not list(work.glob(".tellur-file-*"))
print("settings CLI: real file process cycle, Unicode, OS errors and statuses 0/1/2/3/4")
