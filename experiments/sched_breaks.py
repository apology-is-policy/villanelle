"""sched_breaks.py V2 PART PARTS: each break of the scheduler alone, and the tests that notice it.
A break that changes nothing in the text, or that no test notices, is reported; so is one that does not build."""
import pathlib, re, subprocess, sys
root, part, parts = pathlib.Path(sys.argv[1]), int(sys.argv[2]), int(sys.argv[3])
S, H, F = "task_set.ll", "task_host.ll", "first.rs"
BREAKS = [
 ("event-link", S, "unnamed:\n  ; A link does not name a task that waits for it at `await first`.\n  call fastcc void @vn2_form_event()\n", "unnamed:\n"),
 ("event-ended", S, "  ; The set of the member can be the operand of a form from now on.\n  call fastcc void @vn2_form_event()\n", ""),
 ("event-cancel", S, "pending:\n  call fastcc void @vn2_form_event()\n", "pending:\n"),
 ("event-root", F, "  %unchanged = and i1 %same, %calm\n", "  %unchanged = and i1 %same, true\n"),
 ("ready-at-the-end", S, "  %behind = icmp ult i64 %last_number, %number\n", "  %behind = icmp ne i64 %last_number, %number\n"),
 ("ready-in-front", S, "  %before = icmp ult i64 %current_number, %number\n", "  %before = icmp ult i64 %number, 0\n"),
 ("ready-last-kept", S, "last_member:\n  %last_slot = getelementptr %vn2.scheduler, ptr %scheduler, i32 0, i32 10, i32 1\n  store ptr %previous, ptr %last_slot\n", "last_member:\n"),
 ("owner-still-ready", S, "  call fastcc void @vn2_unready(ptr %scheduler, ptr %owner)\n", ""),
 ("detached-still-ready", S, "  br i1 %detached, label %drop, label %keep\n", "  br i1 false, label %drop, label %keep\n"),
 ("detach-last-kept", S, "  store ptr %previous, ptr %last_slot\n  %ready = getelementptr", "  %ready = getelementptr"),
 ("leave-tail-kept", S, "  %update = select i1 %last, ptr %tail, ptr %next_back\n", "  %nowhere = alloca ptr\n  %update = select i1 %last, ptr %nowhere, ptr %next_back\n"),
 ("no-numbers", S, "  store i64 %number, ptr %number_slot\n", "  store i64 0, ptr %number_slot\n"),
 ("offer-at-the-end", H, "  %low = phi i64 [ 0, %find ], [ %next_low, %probe ]\n", "  %low = phi i64 [ %n, %find ], [ %next_low, %probe ]\n"),
 ("offer-in-front", H, "  %high = phi i64 [ %n, %find ], [ %next_high, %probe ]\n", "  %high = phi i64 [ 0, %find ], [ %next_high, %probe ]\n"),
 ("grow-without-members", H, "  call ptr @memmove(ptr %members, ptr %old_members, i64 %bytes)\n", ""),
 ("grow-without-states", H, "  call ptr @memmove(ptr %states, ptr %old_states, i64 %bytes)\n", ""),
 ("grow-late", H, "  %over = icmp ugt i64 %total, %capacity\n", "  %over = icmp ugt i64 %n, %capacity\n"),
 ("no-room-in-front", H, "  %over = icmp ugt i64 %roots, %room\n", "  %over = icmp ugt i64 %roots, 99\n"),
 ("room-forgotten", H, "  store i64 %room, ptr %room_slot\n", ""),
 ("never-freed", H, "  call void @free(ptr %block)\n", ""),
 ("own-storage-freed", H, "  br i1 %held, label %done, label %release\n", "  br i1 false, label %done, label %release\n"),
 ("retract-none", H, "  %left_next = add i64 %left, %one\n", "  %left_next = add i64 %left, 1\n"),
 ("retract-at-members", H, "  call ptr @memmove(ptr %named, ptr %named_after, i64 %bytes)\n  ret void\n", "  ret void\n"),
 ("retract-at-states", H, "  call ptr @memmove(ptr %state, ptr %state_after, i64 %bytes)\n", ""),
 ("retract-one", H, "  %fewer = phi i64 [ %k, %deliver_form ], [ 1, %deliver_one ]\n", "  %fewer = phi i64 [ 1, %deliver_form ], [ 1, %deliver_one ]\n"),
 ("withdraw-keeps", H, "walked:\n  call fastcc void @vn2_retract(ptr %scheduler)\n", "walked:\n"),
 ("poll-keeps", F, "retract:\n  call fastcc void @vn2_retract(ptr %scheduler)\n", "retract:\n"),
 ("owner-keeps", S, "  store ptr null, ptr %wait_slot\n  call fastcc void @vn2_retract(ptr %scheduler)\n", "  store ptr null, ptr %wait_slot\n"),
 ("detach-keeps", S, "  br i1 %asked, label %retract, label %ready_ones\n", "  br i1 false, label %retract, label %ready_ones\n"),
 ("roots-after", H, "  %before = sub i64 0, %roots\n  %offered", "  %before = sub i64 1, %roots\n  %offered"),
 ("operation-first", H, "  %operation = sub i64 %position, %at\n", "  %operation = sub i64 %at, %at\n"),
 ("form-states-one", F, "  %state_slot = getelementptr ptr, ptr %states, i64 %j\n", "  %state_slot = getelementptr ptr, ptr %states, i64 0\n"),
]
TESTS = "first_native backend_slice4 promises_native cells_native host_stop_committed host_stop_view async_boundary_native".split()
where = root / "src/codegen"
kept = {f: (where / f).read_text() for f in (S, H, F)}
for name, file, old, new in BREAKS:
    if kept[file].count(old) != 1: sys.exit(f"{name}: {kept[file].count(old)} places")
if parts == 0: sys.exit(f"{len(BREAKS)} breaks, each at one place")
ONLY = sys.argv[4:]
for name, file, old, new in [b for b in BREAKS if not ONLY or b[0] in ONLY][part::parts]:
    (where / file).write_text(kept[file].replace(old, new))
    found = []
    try:
        r = subprocess.run(["cargo", "test", "--locked", "--no-fail-fast", *[x for t in TESTS for x in ("--test", t)]], cwd=root, capture_output=True, text=True, timeout=500)
        found = re.findall(r"^test (\S+) \.\.\. FAILED", r.stdout, re.M); said = "" if r.returncode == 0 or found else (r.stderr[-300:] or "?")
    except subprocess.TimeoutExpired as e:
        out = (e.stdout or b"").decode() if isinstance(e.stdout, bytes) else (e.stdout or "")
        found = re.findall(r"^test (\S+) \.\.\. FAILED", out, re.M); said = "time ran out"
    print(f"{name}: {len(found)} tests fail {' '.join(found[:4])} {said}" if found or said else f"{name}: NOTHING NOTICES IT", flush=True)
    (where / file).write_text(kept[file])
