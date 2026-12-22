"""Break the lines that the new cases of tests/endpoints.rs hold, and run the test that starts the program.
usage: ebreaks.py   (from v2/)"""
import re, subprocess, time
MAIN, SERVER = "applications/beanstalkd/host/main.c", "applications/beanstalkd/server.rails"
B = [  # name, file, old text, which occurrence, new text, what the failure must name
 ("the default of a server without a log (Unix socket)", SERVER, "live.memory(max_job_bytes, 10485760)", 1, "live.memory(max_job_bytes, 10485761)"),
 ("another default size in the program", MAIN, "DEFAULT_FILE_SIZE 10485760", 0, "DEFAULT_FILE_SIZE 1048576"),
 ("the size over a Unix socket is the default", MAIN, "vn2_call_start_local_configured(&name, limit, disk, (uint32_t)size,", 0, "vn2_call_start_local_configured(&name, limit, disk, DEFAULT_FILE_SIZE,"),
 ("no directory over a Unix socket", MAIN, "vn2_call_start_local_configured(&name, limit, disk,", 0, "vn2_call_start_local_configured(&name, limit, 0,"),
]
def test():
    r = subprocess.run(["cargo", "test", "--release", "--locked", "--test", "beanstalkd_server", "--", "--exact", "the_queue_process_checks_options_and_stops_with_an_unfinished_request"], capture_output=True, text=True); out = r.stdout + r.stderr
    if r.returncode == 0:
        assert "1 passed" in out, out[-600:]; return None
    return " / ".join(l for l in out.split("\n") if "error:" in l or "panicked" in l or "assertion" in l or "left:" in l or "right:" in l)[:400]
t = time.time(); assert (got := test()) is None, ("without a break", got); print(f"the test passes without a break, {time.time() - t:.0f} s", flush=True)
alive = wrong = 0
for name, path, old, which, new in B:
    source = open(path).read(); at = [m.start() for m in re.finditer(re.escape(old), source)]; assert len(at) == (2 if path == SERVER else 1), (name, len(at)); i = at[which]; t = time.time()
    try: open(path, "w").write(source[:i] + new + source[i + len(old):]); got = test()
    finally: open(path, "w").write(source)
    alive += got is None; wrong += got is not None and "endpoints.rs" not in got
    print(f"{'SURVIVES' if got is None else 'caught  '} {name} | {got or ''} | {time.time() - t:.0f} s", flush=True)
print(f"{len(B)} breaks, {alive} survive, {wrong} caught elsewhere than in endpoints.rs"); raise SystemExit(bool(alive or wrong))
