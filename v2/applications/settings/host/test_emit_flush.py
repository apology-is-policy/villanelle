"""Observe generated Rails output while a subsequent real file read still blocks."""
import errno
import json
import os
from pathlib import Path
import select
import shutil
import subprocess
import sys
import time

host = Path(__file__).resolve().parent
compiler = Path(sys.argv[1]).resolve()
work = Path(sys.argv[2]).resolve() / "emit-flush"
work.mkdir()
for name in ("json_file.rails", "settings.rails", "http.rails", "loopback_http.rails", "server.rails"):
    shutil.copyfile(host.parent / name, work / name)

source = (host.parent / "main.rails").read_text(encoding="utf-8")
load = "│ Δ settings.load(path)"
assert source.count(load) == 1
entry = work / "main.rails"
entry.write_text(source.replace(load, '│ emit("waiting for input")\n' + load), encoding="utf-8")
binary = work / "settings"
subprocess.run([host / "build.sh", "--entry-source", entry, compiler, binary], check=True)

for structured in (False, True):
    fifo = work / ("json.pipe" if structured else "plain.pipe")
    os.mkfifo(fifo)
    args = [binary, *(["--json"] if structured else []), "--", fifo]
    p = subprocess.Popen(args, stdout=subprocess.PIPE, stderr=subprocess.PIPE)
    try:
        # The writer opens only after Rails has emitted and entered file_read.
        deadline = time.monotonic() + 10
        while True:
            try:
                fd = os.open(fifo, os.O_WRONLY | os.O_NONBLOCK)
                break
            except OSError as err:
                if err.errno != errno.ENXIO or p.poll() is not None or time.monotonic() > deadline:
                    raise
                time.sleep(0.01)
        with os.fdopen(fd, "wb") as writer:
            readable, _, _ = select.select([p.stdout], [], [], 0)
            if structured:
                assert not readable, "JSON emitted partial output before completion"
            else:
                assert readable, "plain emit stayed buffered while file_read was waiting"
                assert os.read(p.stdout.fileno(), 4096) == b"waiting for input\n"
            writer.write(b"{}")
        out, err = p.communicate(timeout=10)
        assert p.returncode == 0 and err == b"", (p.returncode, out, err)
        if structured:
            report = json.loads(out)
            assert out.count(b"\n") == 1 and report["outcome"] == "done" and report["fields"] == []
            assert [event.get("operation", event.get("message")) for event in report["events"]] == [
                "waiting for input", "file_read", "json_decode", "json_encode", "{}"
            ], report
        else:
            assert out == b"{}\ndone\n", out
    finally:
        if p.poll() is None:
            p.kill()
            p.wait()
print("plain Rails emit arrived before the FIFO read completed; JSON produced one final report")
