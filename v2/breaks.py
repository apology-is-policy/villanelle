"""Break the queue's host one place at a time; run the C host tests and the admission cases on each."""
import ast, os, re, shutil, subprocess, sys
from concurrent.futures import ThreadPoolExecutor
ROOT = os.path.abspath("v2"); VN = ROOT + "/target/release/vn2"; W = os.environ.get("RUNNER_TEMP", "/tmp") + "/breaks"
BREAKS = [
 ("ra1-no-rest", "incoming.c", "return queue_rest(listener, error) ? VN2_QUEUE_ACCEPT_RETRY : VN2_QUEUE_ACCEPT_FAILED;", "return VN2_QUEUE_ACCEPT_RETRY;"),
 ("ra1-full-is-failure", "incoming.c", "    return error == EMFILE || error == ENFILE || error == ENOBUFS || error == ENOMEM;", "    (void)error;\n    return 0;"),
 ("ra1-no-emfile", "incoming.c", "error == EMFILE || error == ENFILE", "error == ENFILE"),
 ("ra1-no-enomem", "incoming.c", " || error == ENOMEM;", ";"),
 ("ra1-refusal-fails", "incoming.c", "    if (!connection)\n        return VN2_QUEUE_ACCEPT_RETRY;", "    if (!connection)\n        return VN2_QUEUE_ACCEPT_FAILED;"),
 ("ra1-no-spare", "incoming.c", "    if (room < 0)\n        return -1;\n    close(room);\n", "    if (room >= 0)\n        close(room);\n"),
 ("ra1-aborted-fails", "incoming.c", "    case ECONNABORTED:\n", ""),
 ("ra1-eperm-fails", "incoming.c", "    case EPERM:\n", ""),
 ("ra1-ebadf-passes", "incoming.c", "    case EPERM:\n", "    case EPERM:\n    case EBADF:\n"),
 ("ra1-rest-stays", "listener.c", "    link->rest.deadline = 0;\n    if (admitted)", "    if (admitted)"),
 ("ra1-report-every-rest", "listener.c", "    if (!link->reported) {", "    {"),
 ("ra1-report-once-ever", "listener.c", "    if (admitted)\n        link->reported = 0;", "    (void)admitted;"),
 ("ra1-no-clamp", "listener.c", "    if (now >= 0 && link->rest.deadline - now > QUEUE_REST)\n        link->rest.deadline = now + QUEUE_REST;\n", "    (void)now;\n"),
 ("ra1-rest-on-failed-clock", "listener.c", "    if (now < 0 || now > INT64_MAX - QUEUE_REST)\n        return 0;", "    if (now > INT64_MAX - QUEUE_REST)\n        return 0;"),
 ("ra1-rest-past-range", "listener.c", "    if (now < 0 || now > INT64_MAX - QUEUE_REST)\n        return 0;", "    if (now < 0)\n        return 0;"),
 ("ra1-longer-rest", "listener.c", "#define QUEUE_REST INT64_C(100000000)", "#define QUEUE_REST INT64_C(150000000)"),
 ("ra1-offer-socket-in-rest", "listener.c", "    return &link->rest.interest;", "    return &link->incoming;"),
 ("ra2-timers-in-poll", "wait.c", "            continue;\n        }\n        fds[open++] = *interest;", "        }\n        fds[open++] = *interest;"),
 ("ra2-wrong-entry", "wait.c", "                if (interest->fd < 0 || !fds[at++].revents)", "                nfds_t entry = at++;\n                if (interest->fd < 0 || !fds[entry].revents)"),
 ("ra3-first-ready", "wait.c", "            turn = selected + 1;", "            turn = 0;"),
 ("ra3-same-again", "wait.c", "            turn = selected + 1;", "            turn = selected;"),
 ("ra3-never-wrap", "wait.c", "                if (!found || i >= turn) {", "                (void)found;\n                if (i >= turn) {"),
]
src = open(ROOT + "/tests/beanstalkd_socket.rs").read()
calls = re.findall(r'(?:host_test|fixture)\(\s*"(\w+)",\s*&\[(.*?)\],\s*(?:(?:None|Some\("([^"]+)"\)),\s*)?"((?:[^"\\]|\\.)*)"', src, re.S)
calls = [(n, re.findall(r'"(\w+)"', s), r, ast.literal_eval('"' + e + '"')) for n, s, r, e in calls]
assert len(calls) == src.count("#[test]") - 0, (len(calls), src.count("#[test]"))
for n, path, old, new in BREAKS:
    c = open(f"{ROOT}/applications/beanstalkd/host/{path}").read().count(old); assert c == 1, (n, c)
if sys.argv[1:] == ["--look"]: print(len(calls), "C tests,", len(BREAKS), "breaks"); raise SystemExit
shutil.rmtree(W, ignore_errors=True); os.makedirs(W); os.chdir(ROOT)
SIG = "applications/settings/host/loopback/signals.c"
def emit(c):
    path, name = c; d = f"{W}/mod_{name}"; os.makedirs(d)
    for cmd, f in (("emit-c", "module.h"), ("emit-llvm", "module.ll")):
        open(f"{d}/{f}", "w").write(subprocess.run([VN, cmd, path], capture_output=True, text=True, check=True).stdout)
with ThreadPoolExecutor(4) as p:
    list(p.map(emit, [(r or "applications/beanstalkd/transport.rails", n) for n, _, r, _ in calls] + [("applications/beanstalkd/server.rails", "server")]))
def cc(args): return subprocess.run(["clang", "-std=gnu11", "-Wall", "-Wextra", "-Werror", "-Wno-override-module", "-pthread", *args], capture_output=True, text=True)
def tests(h, out):
    bad = []
    for name, sources, rails, want in calls:
        m = f"{W}/mod_{name}"
        for opt in ("-O0", "-O2"):
            b = cc([opt, "-I", m, "-I", h, *([m + "/module.ll"] if rails else []), SIG, *[f"{h}/{s}.c" for s in sources], f"tests/beanstalkd/host/{name}_test.c", "-o", f"{out}/{name}"])
            if b.returncode: bad.append(name + " (does not build)"); break
            try: r = subprocess.run([f"{out}/{name}"], capture_output=True, text=True, timeout=30)
            except subprocess.TimeoutExpired: bad.append(name + " (hung)"); break
            if r.returncode or r.stdout != want: bad.append(name); break
    return bad
def queue(h, out):
    names = re.findall(r'\$host/(\w+)\.c', open(h + "/build.sh").read())
    b = cc(["-O2", "-I", f"{W}/mod_server", f"{W}/mod_server/module.ll", SIG, *[f"{h}/{n}.c" for n in names], "-o", out + "/queue"])
    if b.returncode: return ["does not build: " + b.stderr[-200:]]
    bad = []
    for case in ("resets", "idle", "holders", "flood"):
        try: ok = subprocess.run([W + "/harness", out + "/queue", case], capture_output=True, text=True, timeout=60).returncode == 0
        except subprocess.TimeoutExpired: ok = False
        if not ok: bad.append(case)
    return bad
mods = "".join(f'#[path = "{ROOT}/applications/beanstalkd/tests/{m}.rs"]\nmod {m};\n' for m in ("admission", "observer", "process"))
open(W + "/harness.rs", "w").write("#![allow(dead_code)]\n" + mods + """fn main() {
    let a: Vec<String> = std::env::args().collect();
    for (name, case) in admission::CASES { if name == a[2] { case(std::path::Path::new(&a[1])); } }
}
""")
subprocess.run(["rustc", "--edition", "2024", "-O", W + "/harness.rs", "-o", W + "/harness"], check=True)
def one(b):
    name, path, old, new = b
    d = f"{W}/b_{name}"; h = d + "/applications/beanstalkd/host"
    shutil.copytree("applications/beanstalkd/host", h); shutil.copytree("applications/settings/host/loopback", d + "/applications/settings/host/loopback")
    if path:
        s = open(f"{h}/{path}").read(); open(f"{h}/{path}", "w").write(s.replace(old, new))
    return name, tests(h, d), queue(h, d)
base = one(("unchanged", None, "", "")); print("unchanged:", base[1:], flush=True); assert not base[1] and not base[2]
alive, invalid = [], []
with ThreadPoolExecutor(4) as p:
    for name, c, q in p.map(one, BREAKS):
        print(f"{name}: C tests {c or '-'}; process {q or '-'}{'' if c or q else '   SURVIVES'}", flush=True)
        if not (c or q): alive.append(name)
        if "does not build" in str(c) + str(q): invalid.append(name)
print("breaks", len(BREAKS), "survive", alive, "do not build", invalid)
raise SystemExit(bool(alive or invalid))
