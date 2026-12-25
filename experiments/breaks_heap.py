"""breaks_heap.py V2 PART PARTS: each break of the library's heap alone, and the tests that notice it (PARTS 0 only checks the places)."""
import pathlib, re, subprocess, sys
root, part, parts = pathlib.Path(sys.argv[1]), int(sys.argv[2]), int(sys.argv[3])
H = "library/heap.rails"
text = (root / H).read_text()
at = {n: text.index(n) for n in ("control note<", "control rise<", "control sink<", "pub control insert<", "pub control remove_at<", "pub control remove<", "pub control pop_least<")}
order = sorted(at, key=at.get)
def within(name):
    i = order.index(name); return at[name], at[order[i + 1]] if i + 1 < len(order) else len(text)
def swap_words(body, a, b): return body.replace(a, "\0").replace(b, a).replace("\0", b)
N, R, S, I, A, M, P = "control note<", "control rise<", "control sink<", "pub control insert<", "pub control remove_at<", "pub control remove<", "pub control pop_least<"
B = [
 ("note-writes-nothing", N, "│ ? slot < len(places) → places[slot] ← index\n", "│ ? slot < len(places) → places[slot] ← places[slot]\n"),
 ("note-writes-the-next", N, "places[slot] ← index", "places[slot] ← index +% 1"),
 ("note-leaves-the-last-slot", N, "slot < len(places)", "slot + 1 < len(places)"),
 ("note-ensures-nothing", N, " ⇐ len(places) = len(old(places))", ""),
 ("rise-from-the-first", R, "x := heap[start]", "x := heap[0]"),
 ("rise-stops-before-the-first", R, "║ ? k = 0 →", "║ ? k ≤ 1 →"),
 ("rise-does-not-note-at-the-first", R, "│ ║ ? k = 0 →\n│ ║ ┆ Δ note(~places, rule, x, k): noted\n", "│ ║ ? k = 0 →\n"),
 ("rise-notes-the-wrong-index-at-the-first", R, "│ ║ ? k = 0 →\n│ ║ ┆ Δ note(~places, rule, x, k): noted\n", "│ ║ ? k = 0 →\n│ ║ ┆ Δ note(~places, rule, x, start): noted\n"),
 ("rise-parent-of-the-right-child", R, "(k - 1) ÷ 2", "k ÷ 2"),
 ("rise-reads-another-parent", R, "parent := heap[p]", "parent := heap[0]"),
 ("rise-compares-turned", R, "rule.compare(x, parent)", "rule.compare(parent, x)"),
 ("rise-compares-the-start", R, "rule.compare(x, parent)", "rule.compare(heap[start], parent)"),
 ("rise-past-equals", R, "├ equal  → false", "├ equal  → true"),
 ("rise-never", R, "├ before → true", "├ before → false"),
 ("rise-always", R, "└ after  → false", "└ after  → true"),
 ("rise-does-not-note-at-rest", R, "│ ║ ? ¬up →\n│ ║ ┆ Δ note(~places, rule, x, k): noted\n", "│ ║ ? ¬up →\n"),
 ("rise-does-not-move-the-parent", R, "│ ║ heap[k] ← parent\n", ""),
 ("rise-moves-the-parent-elsewhere", R, "heap[k] ← parent", "heap[start] ← parent"),
 ("rise-does-not-note-the-parent", R, "│ ║ Δ note(~places, rule, parent, k): noted\n", ""),
 ("rise-notes-the-parent-where-it-was", R, "note(~places, rule, parent, k)", "note(~places, rule, parent, p)"),
 ("rise-loses-the-item", R, "│ ║ heap[p] ← x\n", ""),
 ("rise-one-step-only", R, "│ ║ ↑ step(p)\n", "│ ║ Δ note(~places, rule, x, p): noted\n│ ║ ? p = p → ■ settled\n│ ║ ↑ step(p)\n"),
 ("sink-from-the-first", S, "x := heap[start]", "x := heap[0]"),
 ("sink-leaves-an-only-child", S, "? k ≥ n - 1 - k →", "? k + 1 ≥ n - 1 - k →"),
 ("sink-does-not-note-at-a-leaf", S, "│ ║ ? k ≥ n - 1 - k →\n│ ║ ┆ Δ note(~places, rule, x, k): noted\n", "│ ║ ? k ≥ n - 1 - k →\n"),
 ("sink-no-right-child", S, "? right < n →", "? right < n ∧ false →"),
 ("sink-forgets-the-last-right-child", S, "? right < n →", "? right + 1 < n →"),
 ("sink-compares-children-turned", S, "rule.compare(heap[right], heap[left])", "rule.compare(heap[left], heap[right])"),
 ("sink-right-of-equals", S, "│ ║ ┆ ├ equal  → false", "│ ║ ┆ ├ equal  → true"),
 ("sink-never-right", S, "│ ║ ┆ ├ before → true", "│ ║ ┆ ├ before → false"),
 ("sink-always-right", S, "│ ║ ┆ └ after  → false", "│ ║ ┆ └ after  → true"),
 ("sink-reads-the-left-child", S, "child := heap[at]", "child := heap[left]"),
 ("sink-compares-turned", S, "rule.compare(child, x)", "rule.compare(x, child)"),
 ("sink-past-equals", S, "│ ║ ├ equal  → false", "│ ║ ├ equal  → true"),
 ("sink-never", S, "│ ║ ├ before → true", "│ ║ ├ before → false"),
 ("sink-always", S, "│ ║ └ after  → false", "│ ║ └ after  → true"),
 ("sink-does-not-note-at-rest", S, "│ ║ ? ¬down →\n│ ║ ┆ Δ note(~places, rule, x, k): noted\n", "│ ║ ? ¬down →\n"),
 ("sink-does-not-move-the-child", S, "│ ║ heap[k] ← child\n", ""),
 ("sink-moves-the-child-elsewhere", S, "heap[k] ← child", "heap[start] ← child"),
 ("sink-does-not-note-the-child", S, "│ ║ Δ note(~places, rule, child, k): noted\n", ""),
 ("sink-notes-the-child-where-it-was", S, "note(~places, rule, child, k)", "note(~places, rule, child, at)"),
 ("sink-loses-the-item", S, "│ ║ heap[at] ← x\n", ""),
 ("sink-goes-on-at-the-left", S, "↑ step(at)", "↑ step(left)"),
 ("insert-does-not-rise", I, "│ Δ rise(~heap, ~places, rule, len(heap) - 1): settled\n", ""),
 ("insert-rises-from-the-first", I, "rule, len(heap) - 1)", "rule, 0)"),
 ("insert-ensures-no-length", I, "len(heap) = len(old(heap)) + 1 ∧ ", ""),
 ("insert-ensures-no-places", I, " ∧ len(places) = len(old(places))", ""),
 ("remove-gives-the-first", A, "value := heap[index]", "value := heap[0]"),
 ("remove-leaves-the-place", A, "│ ? slot < len(places) → places[slot] ← usize.max\n", "│ ? slot < len(places) → places[slot] ← places[slot]\n"),
 ("remove-writes-another-place", A, "places[slot] ← usize.max", "places[slot] ← 0"),
 ("remove-asks-the-last-for-its-slot", A, "rule.slot(value)", "rule.slot(heap[len(heap) - 1])"),
 ("remove-puts-the-item-back", A, "heap[index] ← last", "heap[index] ← value"),
 ("remove-does-not-write-the-last", A, "│ heap[index] ← last\n", ""),
 ("remove-does-not-rise", A, "│ Δ rise(~heap, ~places, rule, index): settled\n", ""),
 ("remove-does-not-sink", A, "│ Δ sink(~heap, ~places, rule, index): settled\n", ""),
 ("remove-rises-from-the-first", A, "rise(~heap, ~places, rule, index)", "rise(~heap, ~places, rule, 0)"),
 ("remove-sinks-from-the-first", A, "sink(~heap, ~places, rule, index)", "sink(~heap, ~places, rule, 0)"),
 ("remove-at-asks-for-nothing", A, ") ⊢ index < len(heap)\n", ")\n"),
 ("remove-at-ensures-no-length", A, "len(heap) + 1 = len(old(heap)) ∧ ", ""),
 ("remove-at-ensures-no-places", A, " ∧ len(places) = len(old(places))", ""),
 ("remove-takes-another-item", M, "│ ? there ≠ slot → ■ absent\n", ""),
 ("remove-refuses-the-right-item", M, "? there ≠ slot → ■ absent", "? there = slot → ■ absent"),
 ("remove-refuses-the-last", M, "index ≥ len(heap) → ■ absent", "index + 1 ≥ len(heap) → ■ absent"),
 ("remove-refuses-the-last-slot", M, "slot ≥ len(places) → ■ absent", "slot + 1 ≥ len(places) → ■ absent"),
 ("remove-ensures-no-length", M, "■ removed {value: order.item} ⇐ len(heap) + 1 = len(old(heap)) ∧ ", "■ removed {value: order.item} ⇐ "),
 ("remove-ensures-no-places", M, "■ removed {value: order.item} ⇐ len(heap) + 1 = len(old(heap)) ∧ len(places) = len(old(places))", "■ removed {value: order.item} ⇐ len(heap) + 1 = len(old(heap))"),
 ("absent-ensures-no-length", M, "■ absent ⇐ len(heap) = len(old(heap)) ∧ ", "■ absent ⇐ "),
 ("absent-ensures-no-places", M, "■ absent ⇐ len(heap) = len(old(heap)) ∧ len(places) = len(old(places))", "■ absent ⇐ len(heap) = len(old(heap))"),
 ("pop-takes-the-last", P, "remove_at(~heap, ~places, rule, 0)", "remove_at(~heap, ~places, rule, len(heap) - 1)"),
 ("pop-leaves-one", P, "? len(heap) = 0 → ■ empty", "? len(heap) ≤ 1 → ■ empty"),
 ("pop-ensures-no-length", P, "■ item {value: order.item} ⇐ len(heap) + 1 = len(old(heap)) ∧ ", "■ item {value: order.item} ⇐ "),
 ("pop-ensures-no-places", P, "■ item {value: order.item} ⇐ len(heap) + 1 = len(old(heap)) ∧ len(places) = len(old(places))", "■ item {value: order.item} ⇐ len(heap) + 1 = len(old(heap))"),
 ("empty-ensures-no-length", P, "len(old(heap)) = 0 ∧ len(heap) = 0 ∧ ", ""),
 ("empty-ensures-no-places", P, "len(heap) = 0 ∧ len(places) = len(old(places))", "len(heap) = 0"),
 ("an-item-of-any-kind", None, "│ type item: copy\n", "│ type item\n"),
]
made, bad = {}, []
for name, where, old, new in B:
    i, j = within(where) if where else (0, len(text))
    if text[i:j].count(old) != 1 or old == new: bad.append(f"{name}: {text[i:j].count(old)} places")
    else: made[name] = text[:i] + text[i:j].replace(old, new) + text[j:]
if len(made) + len(bad) != len(B): bad.append("a name stands twice")
if bad: sys.exit("\n".join(bad))
if parts == 0: sys.exit(f"{len(B)} breaks, each at one place")
def tests():
    try: r = subprocess.run(["cargo", "test", "--locked", "--no-fail-fast", "--test", "library_heap", "--test", "library_certificates"], cwd=root, capture_output=True, text=True, timeout=900)
    except subprocess.TimeoutExpired: return "1 tests fail (no end within 15 minutes)"
    failed = re.findall(r"^test (\S+) \.\.\. FAILED", r.stdout, re.M)
    if failed:
        said = re.search(r"\[(?:U|P|O|T|L|B|M|G|W|S|K|C|E|X)\w*\]|clause: \"(\w+)\"", r.stdout)
        return f"{len(failed)} tests fail {failed} {said.group(0) if said else ''}"
    return "NOTHING NOTICES IT" if r.returncode == 0 else "NO ANSWER " + r.stderr[-300:].replace("\n", " ")
if part == 0: print(f"unbroken: {tests()}", flush=True)
for name in list(made)[part::parts]:
    (root / H).write_text(made[name]); print(f"{name}: {tests()}", flush=True); (root / H).write_text(text)
