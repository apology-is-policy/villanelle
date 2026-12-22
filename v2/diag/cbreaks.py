"""Break the lines that checkpoint 8 adds to the program's main.c and run the two tests that start the program.
usage: cbreaks.py PART PARTS   (from v2/)"""
import subprocess, sys, time
P = "applications/beanstalkd/host/main.c"; part, parts = map(int, sys.argv[1:])
B = [  # name, old text (once in the file), new text
 ("an empty directory is taken", "            if (!*value)\n                return usage(stderr, 2);\n            directory = value;", "            directory = value;"),
 ("no least size", " || size < 4)", ")"), ("least size 5", "size < 4", "size < 5"),
 ("greatest size up", "2147479552", "2147479553"), ("greatest size down", "2147479552", "2147479551"),
 ("another default size", "DEFAULT_FILE_SIZE 10485760", "DEFAULT_FILE_SIZE 1048576"),
 ("a refused directory ends with 0", "lock_directory(directory) < 0) {\n        failed = 1;", "lock_directory(directory) < 0) {\n        clients = errors = 0;"),
 ("a directory that is a file", "errno == ENOENT || errno == ENOTDIR", "errno == ENOENT"),
 ("no such directory", "errno == ENOENT || errno == ENOTDIR", "errno == ENOTDIR"),
 ("a directory in use", "errno == EAGAIN || errno == EACCES", "errno == EACCES"),
 ("another error of the directory is silent", '        perror("opening or locking the log directory");', "        (void)0;"),
 ("no cause", "        fwrite(message.data, 1, message.len, stderr);\n", ""),
 ("the cause is not freed", "        if (message.cap)\n            free((void *)message.data);\n", ""),
 ("no cause at all", "        report_recovery(cause, closed);\n", "        (void)report_recovery;\n        (void)cause;\n        (void)closed;\n"),
 ("closed is read the other way", "    if (!closed)", "    if (closed)"),
 ("a lost announcement is silent", "    if (output_failed)\n        fputs(\"could not announce listener\\n\", stderr);\n", ""),
 ("a lost announcement ends with 0", "        return output_failed;", "        return 0;"),
 ("a size alone is not passed", "disk || size != DEFAULT_FILE_SIZE;", "disk;"),
 ("the directory is not used", "uint8_t disk = directory != NULL;", "uint8_t disk = 0;"),
 ("the size over TCP is the default", "vn2_call_start_configured((uint16_t)port, limit, disk, (uint32_t)size,", "vn2_call_start_configured((uint16_t)port, limit, disk, DEFAULT_FILE_SIZE,"),
 ("the size over a Unix socket is the default", "vn2_call_start_local_configured(&name, limit, disk, (uint32_t)size,", "vn2_call_start_local_configured(&name, limit, disk, DEFAULT_FILE_SIZE,"),
 ("no directory over a Unix socket", "vn2_call_start_local_configured(&name, limit, disk,", "vn2_call_start_local_configured(&name, limit, 0,"),
 ("a failed close is silent", '            perror("closing the log directory");\n', ""),
 ("a failed close ends with 0", '            perror("closing the log directory");\n            failed = 1;', '            perror("closing the log directory");'),
 ("the directory is not closed", "disk && queue_directory_close() < 0", "0 && queue_directory_close() < 0"),
]
T = [("beanstalkd_socket", "a_failed_restart_reports_the_cause_and_every_cleanup_error"), ("beanstalkd_server", "the_queue_process_checks_options_and_stops_with_an_unfinished_request")]
source = open(P).read()
def tests():
    for suite, name in T:
        r = subprocess.run(["cargo", "test", "--release", "--locked", "--test", suite, "--", "--exact", name], capture_output=True, text=True); out = r.stdout + r.stderr
        if r.returncode == 0:
            assert "1 passed" in out, out[-600:]
        else:
            told = [l for l in out.split("\n") if "error:" in l or "panicked" in l or "left:" in l or "right:" in l]
            return suite, " / ".join(told)[:300]
    return None
t = time.time(); assert (got := tests()) is None, ("without a break", got); print(f"both tests pass without a break, {time.time() - t:.0f} s", flush=True)
mine = [b for i, b in enumerate(B) if i % parts == part]; alive = 0
for name, old, new in mine:
    assert source.count(old) == 1, (name, source.count(old)); t = time.time()
    try: open(P, "w").write(source.replace(old, new)); got = tests()
    finally: open(P, "w").write(source)
    alive += got is None; print(f"{'SURVIVES' if got is None else 'caught  '} {name} | {got or ''} | {time.time() - t:.0f} s", flush=True)
print(f"{len(mine)} breaks, {len(mine) - alive} caught, {alive} survive")
