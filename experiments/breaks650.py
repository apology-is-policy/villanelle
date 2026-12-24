"""breaks650.py V2 PART PARTS [NAME...]: each break of the long bodies alone, and what notices it (PARTS 0 only checks the places)."""
import concurrent.futures as cf, pathlib, re, subprocess, sys
root, part, parts = pathlib.Path(sys.argv[1]).resolve(), int(sys.argv[2]), int(sys.argv[3]); ONLY = sys.argv[4:]
A = "applications/beanstalkd/"; RD, IN, FR = A + "host/read.c", A + "input.rails", A + "frames.rails"
VN2 = root / "target/release/vn2"; T = root / "tests/beanstalkd"
PROGRAMS = "long_body pipelined exchange claims log_stop_io wake_command log_client one_client".split()
B = [
 ("cap-large", RD, "MOST = 262144", "MOST = 1048576"),
 ("cap-small", RD, "MOST = 262144", "MOST = 131072"),
 ("always-asks", RD, "size == sizeof shared && size < most", "size < most"),
 ("asks-when-full", RD, "size == sizeof shared && size < most", "size == sizeof shared"),
 ("ioctl-error-unseen", RD, "!ioctl(fd, FIONREAD, &waiting) && waiting > 0", "(ioctl(fd, FIONREAD, &waiting), waiting > 0)"),
 ("never-asks", RD, "!ioctl(fd, FIONREAD, &waiting) && waiting > 0", "ioctl(fd, FIONREAD, &waiting) && waiting > 0"),
 ("rest-unbounded", RD, "(size_t)waiting < most - size ? (size_t)waiting : most - size", "(size_t)waiting"),
 ("rest-all-room", RD, "(size_t)waiting < most - size ? (size_t)waiting : most - size", "most - size"),
 ("first-lost", RD, "    memcpy(data, shared, size);\n", ""),
 ("rest-over-first", RD, "take(fd, data + size, rest)", "take(fd, data, rest)"),
 ("rest-error-counts", RD, "(n = take(fd, data + size, rest)) > 0", "(n = take(fd, data + size, rest)) != 0"),
 ("rest-not-counted", RD, "        size += (size_t)n;\n", "        size += 0;\n"),
 ("no-retry", RD, "while (n < 0 && errno == EINTR && !loopback_signals_cancelled())", "while (0)"),
 ("length-is-room", RD, "(vn2_vec){data, size, room}", "(vn2_vec){data, room, room}"),
 ("room-is-length", RD, "(vn2_vec){data, size, room}", "(vn2_vec){data, size, size}"),
 ("refusal-unseen", RD, "    if (!data)\n        return VN2_QUEUE_READ_FAILED;\n", ""),
 ("reads-too-much", RD, "most < sizeof shared ? most : sizeof shared", "sizeof shared"),
 ("release-forgets-start", IN, "count := w.start + skip", "count := skip"),
 ("release-forgets-skip", IN, "count := w.start + skip", "count := w.start"),
 ("release-start-stays", IN, "│ w.start ← 0\n│ ↻ drop", "│ ↻ drop"),
 ("release-unchecked", IN, "│ ? skip > len(w.data) - w.start → ■ inconsistent\n", ""),
 ("always-copies", FR, "n < 1024 ∨", "0 < 1 ∨"),
 ("limit-one-more", FR, "n < 1024 ∨", "n ≤ 1024 ∨"),
 ("limit-one-less", FR, "n < 1024 ∨", "n < 1023 ∨"),
 ("consumed-given", FR, " ∨ w.start > 0", ""),
 ("next-given", FR, " ∨ header + n < len(buf)", ""),
 ("given-still-used", FR, "│ ■ body {long, 0}\n", "│ ■ body {long, header + n}\n"),
 ("cr-unseen", FR, "before ≠ 13 ∨ last ≠ 10", "last ≠ 10"),
 ("lf-unseen", FR, "before ≠ 13 ∨ last ≠ 10", "before ≠ 13"),
 ("next-lost", FR, "│ w.data ← tail\n", "│ w.data ← []\n"),
 ("window-start-stays", FR, "│ w.data ← tail\n│ w.start ← 0\n", "│ w.data ← tail\n"),
 ("waited-still-used", FR, "■ body {long, 0, true}", "■ body {long, 1, true}"),
 ("waited-unsaid", FR, "■ body {long, 0, true}", "■ body {long, 0, false}"),
 ("buffered-waited", FR, "{bytes, used, false}", "{bytes, used, true}"),
 ("begun-lost", FR, "input.window {clone(begun), 0}", "input.window {[], 0}"),
 ("begun-with-header", FR, "begun: &[u8] := buf[header..came]", "begun: &[u8] := buf[0..came]"),
 ("asks-for-body-only", FR, "capacity := usize(limit) + 226 - header", "capacity := usize(size) + 2"),
 ("one-short", FR, "len(part.data) < total", "len(part.data) < total - 1"),
 ("one-more", FR, "len(part.data) < total", "len(part.data) ≤ total"),
 ("trailer-in-body", FR, "total := usize(size) + 2", "total := usize(size) + 3"),
]
kept = {f: (root / f).read_text() for f in {b[1] for b in B}}
bad = [f"{n}: {kept[f].count(o)} places" for n, f, o, _ in B if kept[f].count(o) != 1]
if bad: sys.exit("\n".join(bad))
if parts == 0: sys.exit(f"{len(B)} breaks, each at one place")
def run(cmd):
    try: r = subprocess.run(cmd, cwd=T, capture_output=True, text=True, timeout=900); return r.returncode, r.stdout + r.stderr
    except subprocess.TimeoutExpired: return 1, "time ran out"
def program(p):
    code, out = run([VN2, "check", p + ".rails"])
    if code: return p, "the checker refuses: " + " ".join(out.split())[:160]
    code, out = run([VN2, "test", p + ".rails"])
    m = re.search(r"(\d+) failures", out)
    return p, "" if m and m.group(1) == "0" and not code else (m.group(0) if m else " ".join(out.split())[-160:])
def notice(file):
    if file == RD:
        code, out = run(["cargo", "test", "--locked", "--manifest-path", str(root / "Cargo.toml"), "--test", "beanstalkd_socket", "withdrawing_a_read"])
        if "test result" not in out: return "DOES NOT RUN " + out[-300:]
        hit = re.findall(r"read_test\.c:\d+[^\n]*|error:[^\n]*|left: [^\n]*|signal[^\n]*", out)
        return "" if not code else "the read test: " + (hit[0] if hit else "fails")[:140]
    with cf.ThreadPoolExecutor(4) as pool: got = [(p, s) for p, s in pool.map(program, PROGRAMS) if s]
    return "; ".join(f"{p}: {s}" for p, s in got)
for f in sorted(kept) if part == 0 and not ONLY else []:
    s = notice(f); print(f"unbroken-{pathlib.Path(f).stem}: {'FAILS ' + s if s else 'passes'}", flush=True)
for name, file, old, new in [b for b in B if not ONLY or b[0] in ONLY][part::parts]:
    (root / file).write_text(kept[file].replace(old, new))
    print(f"{name}: {notice(file) or 'NOTHING NOTICES IT'}", flush=True)
    (root / file).write_text(kept[file])
