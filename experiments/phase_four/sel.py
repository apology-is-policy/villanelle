"""sel.py MODE IN.ll OUT.ll: hide exit values selectively.
none: nothing; all: the blanket form (barrier.py); given: only a value that the leaving block itself stores to an out parameter of the control; step: only a variable every closing branch changes by a constant; both: given and step."""
import re, sys
mode, src, dst = sys.argv[1:4]
L = open(src).read().split("\n")
out, i, made, sites = [], 0, 0, []
LAB = re.compile(r"^([\w.]+):")
while i < len(L):
    if not L[i].startswith("define "):
        out.append(L[i]); i += 1; continue
    j = i
    while L[j] != "}": j += 1
    name = re.search(r"@([\w.$]+)", L[i])[1]
    body = L[i + 1:j]
    blocks, order, cur = {}, [], None
    for l in body:
        m = LAB.match(l)
        if m: cur = m[1]; blocks[cur] = []; order.append(cur)
        elif cur is not None: blocks[cur].append(l)
    if not order:
        out += L[i:j + 1]; i = j + 1; continue
    succ = {b: [t for l in blocks[b] if re.match(r"\s*(br|switch|i\d+ .*label)", l) for t in re.findall(r"label %([\w.]+)", l)] for b in order}
    seen, reach = set(), [order[0]]
    while reach:
        b = reach.pop()
        if b in seen: continue
        seen.add(b); reach += succ[b]
    pred = {b: [] for b in order}
    for b in seen:
        for t in succ[b]: pred[t].append(b)
    dom = {b: set(seen) for b in seen}; dom[order[0]] = {order[0]}
    change = True
    while change:
        change = False
        for b in order:
            if b not in seen or b == order[0]: continue
            new = set.intersection(*[dom[p] for p in pred[b]]) | {b}
            if new != dom[b]: dom[b] = new; change = True
    loops, closing = {}, {}
    for b in seen:
        for h in succ[b]:
            if h in dom[b]:
                inside, work = {h}, [b]
                while work:
                    x = work.pop()
                    if x in inside: continue
                    inside.add(x); work += pred[x]
                loops.setdefault(h, set()).update(inside); closing.setdefault(h, set()).add(b)
    slots = {m[1] for l in body if (m := re.match(r"\s*%(slot_\d+) = alloca i64$", l))}
    defs = {m[1]: m[2] for l in body if (m := re.match(r"\s*%([\w.]+) = (.*)$", l))}
    def stepped(s, b):
        ok = False
        for l in blocks[b]:
            m = re.match(r"\s*store i64 (\S+), ptr %" + s + "$", l)
            if m:
                d = defs.get(m[1].lstrip("%"), "")
                a = re.match(r"(?:add|sub)(?: nuw| nsw)* i64 %([\w.]+), \d+$", d)
                ok = bool(a and re.match(r"load i64, ptr %" + s + r"\b", defs.get(a[1], "")))
        return ok
    def given(s, b):
        loaded = {n for l in blocks[b] if (m := re.match(r"\s*%([\w.]+) = load i64, ptr %" + s + r"$", l)) for n in [m[1]]}
        return any((m := re.match(r"\s*store i64 %([\w.]+), ptr %out_", l)) and m[1] in loaded for l in blocks[b])
    front = {}
    for h, inside in loops.items():
        own = {m[1] for b in closing[h] for l in blocks[b] if (m := re.match(r"\s*store i64 .*, ptr %(slot_\d+)$", l))} & slots
        if mode in ("step", "both"): own = {s for s in own if all(stepped(s, b) for b in closing[h])}
        for b in inside:
            for t in succ[b]:
                if t not in inside and all(p in inside for p in pred[t]):
                    got = {s for s in own if mode not in ("given", "both") or given(s, t)}
                    if got: front.setdefault(t, set()).update(got)
    if mode == "none": front = {}
    out.append(L[i])
    for l in body:
        out.append(l)
        m = LAB.match(l)
        if m and m[1] in front:
            for s in sorted(front[m[1]]):
                made += 1; sites.append(f"{name}:{m[1]}:{s}")
                out += [f"  %hide{made}.a = load i64, ptr %{s}", f"  %hide{made}.b = call i64 asm \"\", \"=r,0\"(i64 %hide{made}.a) nounwind willreturn readnone", f"  store i64 %hide{made}.b, ptr %{s}"]
    out.append("}"); i = j + 1
open(dst, "w").write("\n".join(out)); print(mode, made, " ".join(sites), file=sys.stderr)
