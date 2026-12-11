"""Run the corpus retry policy against the public settings process and real storage."""
from pathlib import Path
import os
import select
import subprocess
import sys
import tempfile

sys.path.insert(0, str(Path(__file__).resolve().parents[1]))
from test_serve import finish, serving


def ordinary(server, client, data, target, budget, outcome):
    with serving(server, data, budget, 5000) as (service, endpoint):
        run = subprocess.run([client, str(endpoint[1]), target, "ordinary"],
                             capture_output=True, timeout=8)
        assert (run.returncode, run.stdout, run.stderr) == (0, outcome, b""), run
        finish(service, endpoint, b"completed\n")


def recovered(server, client, data):
    with serving(server, data, 2, 5000) as (service, endpoint):
        proc = subprocess.Popen([client, str(endpoint[1]), "/settings", "synchronize"],
                                stdin=subprocess.PIPE, stdout=subprocess.PIPE,
                                stderr=subprocess.PIPE)
        try:
            # The handshake follows parking the real timer. Bound each read so a
            # missing close or sleep reports its observed sequence.
            events = b""
            while b"sleep " not in events or not events.endswith(b"\n"):
                assert select.select([proc.stdout], [], [], 5)[0], events
                chunk = os.read(proc.stdout.fileno(), 4096)
                assert chunk, events
                events += chunk
            assert events == b"connected\nclosed\nsleep 20\n", events
            replacement = data.with_suffix(".replacement")
            replacement.write_text('{"word":"🦊"}', encoding="utf-8")
            os.replace(replacement, data)
            output, error = proc.communicate(input=b"\n", timeout=6)
            assert (proc.returncode, output, error) == (
                0, 'connected\nclosed\nfetched 200\n{\n  "word": "🦊"\n}'.encode(), b""), (output, error)
            finish(service, endpoint, b"completed\n")
        finally:
            if proc.poll() is None:
                proc.kill()
                proc.communicate()


if __name__ == "__main__":
    server, client = sys.argv[1:]
    with tempfile.TemporaryDirectory() as work:
        data = Path(work) / "settings.json"
        data.write_text("{", encoding="utf-8")
        ordinary(server, client, data, "/unknown", 1,
                 b"connected\nclosed\nrejected 404\nUnknown endpoint")
        ordinary(server, client, data, "/settings", 2,
                 b"connected\nclosed\nsleep 20\nconnected\nclosed\nexhausted 2\nthe server answered 500")
        recovered(server, client, data)
    print("settings GET: recovered 500/200, rejected 404, exhausted 500/500")
