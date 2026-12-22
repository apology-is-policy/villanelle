"""barrier.py IN.ll OUT.ll : hides the integer loop locals from LLVM on each edge that leaves a loop (experiment for RB38)."""
import re, sys
L = open(sys.argv[1]).read().split('\n')
out, i, made = [], 0, 0
LAB = re.compile(r'^([\w.]+):')
while i < len(L):
    if not L[i].startswith('define '):
        out.append(L[i]); i += 1; continue
    j = i
    while L[j] != '}': j += 1
    body = L[i + 1:j]
    blocks, order, cur = {}, [], None
    for l in body:
        m = LAB.match(l)
        if m: cur = m[1]; blocks[cur] = []; order.append(cur)
        elif cur is not None: blocks[cur].append(l)
    if not order:
        out += L[i:j + 1]; i = j + 1; continue
    succ = {b: [t for l in blocks[b] if re.match(r'\s*(br|switch|i\d+ .*label)', l) for t in re.findall(r'label %([\w.]+)', l)] for b in order}
    pred = {b: [] for b in order}
    for b in order:
        for t in succ[b]: pred[t].append(b)
    seen, reach = set(), [order[0]]
    while reach:
        b = reach.pop()
        if b in seen: continue
        seen.add(b); reach += succ[b]
    dom = {b: set(seen) for b in seen}; dom[order[0]] = {order[0]}
    change = True
    while change:
        change = False
        for b in order:
            if b not in seen or b == order[0]: continue
            ps = [dom[p] for p in pred[b] if p in seen]
            new = set.intersection(*ps) | {b}
            if new != dom[b]: dom[b] = new; change = True
    loops = {}
    for b in seen:
        for h in succ[b]:
            if h in dom[b]:
                inside, work = {h}, [b]
                while work:
                    x = work.pop()
                    if x in inside: continue
                    inside.add(x); work += [p for p in pred[x] if p in seen]
                loops.setdefault(h, set()).update(inside)
    slots = {m[1] for l in body if (m := re.match(r'\s*%(slot_\d+) = alloca i64$', l))}
    front = {}
    for h, inside in loops.items():
        # the slots that the branches back to this head write: the loop's own locals
        own = {m[1] for b in inside if h in succ[b] for l in blocks[b] if (m := re.match(r'\s*store i64 .*, ptr %(slot_\d+)$', l))} & slots
        for b in inside:
            for t in succ[b]:
                if t not in inside and all(p in inside for p in pred[t]): front.setdefault(t, set()).update(own)
    out.append(L[i])
    for l in body:
        out.append(l)
        m = LAB.match(l)
        if m and m[1] in front:
            for s in sorted(front[m[1]]):
                made += 1
                out += [f'  %hide{made}.a = load i64, ptr %{s}', f'  %hide{made}.b = call i64 asm "", "=r,0"(i64 %hide{made}.a) nounwind willreturn readnone', f'  store i64 %hide{made}.b, ptr %{s}']
    out.append('}'); i = j + 1
open(sys.argv[2], 'w').write('\n'.join(out)); print(made, 'values hidden', file=sys.stderr)
