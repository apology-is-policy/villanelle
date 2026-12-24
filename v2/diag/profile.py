"""profile.py OUT NAME=SERVER... -- CASE... : records each server under perf while load.rs runs, and prints its functions outside the kernel."""
import importlib.util, os, signal, socket, subprocess, sys, tempfile, time
from pathlib import Path
here = Path("experiments/queue_server").resolve()
spec = importlib.util.spec_from_file_location("measure", here / "measure.py"); m = importlib.util.module_from_spec(spec); spec.loader.exec_module(m)
out, *rest = sys.argv[1:]; cut = rest.index("--"); servers = dict(g.split("=", 1) for g in rest[:cut])
os.makedirs(out, exist_ok=True); load = f"{out}/load"
subprocess.run(["rustc", "--edition", "2024", "-C", "opt-level=3", str(here / "load.rs"), "-o", load], check=True)
for case in rest[cut + 1:]:
    for name, server in servers.items():
        with tempfile.TemporaryDirectory(dir="/dev/shm") as place:
            at = f"{place}/socket"; p = subprocess.Popen([server, "-l", f"unix:{at}"], stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL, preexec_fn=m.pinned(0))
            for _ in range(500):
                try:
                    with socket.socket(socket.AF_UNIX) as s: s.connect(at)
                    break
                except OSError: time.sleep(0.01)
            data = f"{out}/{case}-{name}.data"
            rec = subprocess.Popen(["perf", "record", "-q", "-e", "cpu-clock", "-F", "15000", "-p", str(p.pid), "-o", data], stderr=subprocess.DEVNULL); time.sleep(0.5)
            n = m.CASES[case] * (4 if case != "large" else 2); b = m.used(p.pid)
            done = subprocess.run([load, at, case, str(n)], preexec_fn=m.pinned(2), capture_output=True, text=True)
            a = m.used(p.pid); rec.send_signal(signal.SIGINT); rec.wait(); p.send_signal(signal.SIGTERM); p.wait()
            wall, commands = map(int, done.stdout.split()); ran = (a[0] - b[0]) / commands
            text = subprocess.run(["perf", "report", "-i", data, "--stdio", "--sort", "dso,symbol", "-F", "overhead,dso,symbol", "--percent-limit", "0.4"], capture_output=True, text=True).stdout
            rows = [l for l in text.splitlines() if l.strip() and not l.startswith("#")]
            print(f"\n== {case} {name}: {ran:.0f} ns a command on the processor")
            user = [r for r in rows if "[k]" not in r]; kern = sum(float(r.split("%")[0]) for r in rows if "[k]" in r)
            print(f"   listed in the kernel {kern:.1f}%")
            for r in user[:32]:
                share = float(r.split("%")[0]); print(f"   {share * ran / 100:7.1f} ns {share:5.1f}%  {' '.join(r.split('%')[1].split())[:110]}")
            sys.stdout.flush()
