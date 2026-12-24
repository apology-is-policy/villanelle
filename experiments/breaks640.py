"""breaks640.py V2 PART PARTS [NAME...]: each break of batch 640 alone, and the tests that notice it (PARTS 0 only checks the places)."""
import os, pathlib, re, resource, subprocess, sys
# A broken program can ask for all memory, and the machine would stop with it.
# A test with a sanitizer cannot run under the limit: NOLIMIT=1.
limit = None if os.environ.get("NOLIMIT") else lambda: resource.setrlimit(resource.RLIMIT_AS, (4 << 30, 4 << 30))
root, part, parts = pathlib.Path(sys.argv[1]), int(sys.argv[2]), int(sys.argv[3]); ONLY = sys.argv[4:]
FR, FO, CG = "src/codegen/frame.rs", "src/codegen/formulas.rs", "src/codegen.rs"
h = "applications/beanstalkd/host/"; EV, WA, WR, RD, HP, MA = (h + f + ".c" for f in ("events", "wait", "write", "read", "heap", "main")); PR = "applications/beanstalkd/prompt.rails"
COMPILER = ["--lib", *[x for t in "backend_slice4 first_native promises_native async_boundary_native cells_native host_stop_committed harness backend_text_views".split() for x in ("--test", t)]]
HOST = ["--test", "beanstalkd_socket", "--test", "beanstalkd_server"]
PROMPT = ["--test", "beanstalkd_jobs", "a_ready_job_is_taken"]
B = [
 ("frame-no-edge", FR, 'if line == "ret i32 -3" {', 'if line == "never" {'),
 ("frame-any-edge", FR, "Some(number) => &points[number - 1..number],", "Some(_) => points,"),
 ("frame-not-held", FR, "pass.held[slot] || resumed(slot)", "resumed(slot)"),
 ("frame-not-live", FR, "pass.held[slot] || resumed(slot)", "pass.held[slot]"),
 ("zero-not-live", FR, "pass.held[slot] || has(&live[numbers[body]], slot)", "pass.held[slot]"),
 ("zero-not-held", FR, "pass.held[slot] || has(&live[numbers[body]], slot)", "has(&live[numbers[body]], slot)"),
 ("part-is-whole", FR, ".is_some_and(|rest| rest.starts_with(' '))", ".is_none_or(|_| true)"),
 ("element-is-whole", FR, "(self.slots[slot].0[1..] == *name).then_some(slot)", "Some(slot)"),
 ("no-elements", FR, "    pass.derive(code);\n", ""),
 ("elements-once", FR, "if self.within.len() == before {", "if before > 0 {"),
 ("results-shifted", FR, ".contains(&position)", ".contains(&(position + 1))"),
 ("reads-anywhere", FR, "(reads && position == 0)", "reads"),
 ("drop-holds", FR, 'numbered("vn2_drop_").is_some()', 'numbered("vn2_dropped_").is_some()'),
 ("call-by-register", FR, "callee != name_at(callee) || names(before)", "callee != name_at(callee) && names(before)"),
 ("write-ends-nothing", FR, "Access::Write(slot) => put(&mut set, slot, false)", "Access::Write(_) => {}"),
 ("forward", FR, "blocks[number].accesses.iter().rev()", "blocks[number].accesses.iter()"),
 ("no-zeroes", CG, ".is_none_or(|slot| needs.begins[slot])", ".is_none_or(|_| false)"),
 ("decided-by-original", FO, "asked(self, of_second)?", "asked(self, right.meaning)?"),
 ("never-always", FO, "if holds == given {", "if holds == TRUE {"),
 ("parts-mixed", FO, "Selector::And(left, right) => both(part(left), part(right)),", "Selector::And(left, right) => either(part(left), part(right)),"),
 ("named-forward", FO, "                self.name(right);\n                self.name(left);\n", "                self.name(left);\n                self.name(right);\n"),
 ("capacity-kept", CG, 'self.header_of(slice, Some("0"), "%vn2.string")', 'self.header_of(slice, None, "%vn2.string")'),
 ("rouse-idle", EV, "if (!e->waiting || e->after)", "if (e->after)"),
 ("rouse-twice", EV, "if (!e->waiting || e->after)", "if (!e->waiting)"),
 ("settled-ready", EV, "    queue_unready(e);\n    e->waiting = 0;\n", "    e->waiting = 0;\n"),
 ("heap-left-child", EV, "            child++;\n", "            ;\n"),
 ("heap-never-up", EV, "while (slot && timer->deadline <", "while (0 && timer->deadline <"),
 ("heap-drop-in-place", EV, "sift(last, timer->slot);", "put(last, timer->slot);"),
 ("end-unwatched", EV, "    if (input)\n        e.events |= EPOLLRDHUP;", "    if (input == QUEUE_END)\n        e.events |= EPOLLRDHUP;"),
 ("gone-stays", EV, "int gone = !e.events && s->ended;", "int gone = 0;"),
 ("gone-unwatched", EV, "s->output == output && !leaves)", "s->output == output && (leaves || 1))"),
 ("gone-known", EV, "s->known = !gone;", "s->known = 1;"),
 ("ended-waits", EV, "    if (s->ended) {", "    if (0) {"),
 ("bytes-as-end", EV, "s->input < input && watch", "s->input == QUEUE_NOTHING && watch"),
 ("end-forgotten", EV, "s->ended |= end;", "s->ended = end;"),
 ("report-repeats", EV, "    (void)watch(s, input, room ? 0 : s->output);", "    (void)input;"),
 ("end-dropped", EV, "(s->end.waiting && !end ? QUEUE_END : QUEUE_NOTHING)", "QUEUE_NOTHING"),
 ("one-install", EV, "fd < 0 || now == installs", "fd < 0 || installs"),
 ("hangup-unseen", EV, "int gone = (e & (EPOLLERR | EPOLLHUP)) != 0;", "int gone = 0;"),
 ("timer-of-another-run", WA, "if (!first || place(states, count, first) < count)", "if (1)"),
 ("ready-of-another-run", WA, "        if (at == count)\n            continue;", "        if (at == count)\n            return count;"),
 ("not-tried", WA, "if (!e->attempt || e->attempt(e))", "if (1)"),
 ("failed-last", WA, "    if (selected < count)\n        return selected;\n    struct queue_alarm", "    if (0)\n        return selected;\n    struct queue_alarm"),
 ("time-unseen", WA, "                timer->observed = now;\n", ""),
 ("stop-unseen", WA, "while (!loopback_signals_cancelled())", "for (;;)"),
 ("refusal-stays", WR, "    link->tried = 0;\n    return 0;", "    return 0;"),
 ("refusal-ends", WR, "queue_await_room(&link->socket) < 0)", "1)"),
 ("written-twice", WR, "    if (!link->tried) {", "    if (1) {"),
 ("chunk-keeps-room", RD, "            room = (size_t)n;\n", ""),
 ("heap-small-block", HP, "LARGE = 1 << 20", "LARGE = 1 << 14"),
 ("heap-not-started", MA, "    queue_heap_start();\n", ""),
 ("prompt-halted", PR, "│ ? q.halted → ■ none\n", ""),
 ("prompt-no-line", PR, "│ ? len(t.seats.lists.lines[slot].entries) ≠ 0 → ■ none\n", ""),
 ("prompt-cursor", PR, "│ t.seats.lists.lines[slot].cursor ← 1\n", ""),
 ("prompt-other-ledger", PR, "│ ? position ≠ usize.max ∨ book.owner ≠ key.owner → ■ inconsistent", "│ ? position ≠ usize.max → ■ inconsistent"),
 ("prompt-in-line", PR, "│ ? position ≠ usize.max ∨ book.owner ≠ key.owner → ■ inconsistent", "│ ? book.owner ≠ key.owner → ■ inconsistent"),
 ("prompt-last-wins", PR, "top ← winner", "top ← next"),
 ("prompt-paused", PR, "Δ t.service\n", "Δ schedule.suspension.active\n"),
 ("prompt-producer", PR, "activity.kind.worker", "activity.kind.producer"),
]
kept = {f: (root / f).read_text() for f in {b[1] for b in B}}
bad = [f"{n}: {kept[f].count(o)} places" for n, f, o, _ in B if kept[f].count(o) != 1]
if bad: sys.exit("\n".join(bad))
if parts == 0: sys.exit(f"{len(B)} breaks, each at one place")
for name, file, old, new in [b for b in B if not ONLY or b[0] in ONLY][part::parts]:
    (root / file).write_text(kept[file].replace(old, new)); found, said = [], ""
    tests = PROMPT if file == PR else HOST if file.startswith(h) else COMPILER
    built = subprocess.run(["cargo", "test", "--locked", "--no-run", *[t for t in tests if not t.startswith("a_ready")]], cwd=root, capture_output=True, text=True)
    if built.returncode: print(f"{name}: DOES NOT BUILD {built.stderr[-300:]!r}", flush=True); (root / file).write_text(kept[file]); continue
    try:
        r = subprocess.run(["cargo", "test", "--locked", "--no-fail-fast", *tests], cwd=root, capture_output=True, text=True, timeout=700, preexec_fn=limit, env={**os.environ, "RUST_TEST_THREADS": "3"})
        found = re.findall(r"^test (\S+) \.\.\. FAILED", r.stdout, re.M); said = "" if r.returncode == 0 or found else (r.stderr[-300:] or "?")
    except subprocess.TimeoutExpired as e:
        out = (e.stdout or b"").decode() if isinstance(e.stdout, bytes) else (e.stdout or ""); found = re.findall(r"^test (\S+) \.\.\. FAILED", out, re.M); said = "time ran out"
    print(f"{name}: {len(found)} tests fail {' '.join(found[:6])} {said}" if found or said else f"{name}: NOTHING NOTICES IT", flush=True)
    (root / file).write_text(kept[file])
