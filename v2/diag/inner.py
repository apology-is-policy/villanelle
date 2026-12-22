"""inner.py < module.ll : the module with the wish of a loop kept only where no other loop lies within it."""
import re, sys
text = sys.stdin.read(); lines = text.split("\n"); drop = set(); kept = dropped = 0; at = 0
while at < len(lines):
    if not lines[at].startswith("define "): at += 1; continue
    while not lines[at].rstrip().endswith("{"): at += 1
    first = at = at + 1
    while lines[at] != "}": at += 1
    label, succ, node = "", {}, {}; i = first
    while i < at:
        l = lines[i]; m = re.match(r"([\w.$-]+):", l)
        if m: label = m.group(1)
        elif re.match(r"\s+(br|switch) ", l):
            b = i
            if l.lstrip().startswith("switch "):
                while "]" not in lines[i]: i += 1
            t = " ".join(x.split(";")[0] for x in lines[b:i + 1]); succ[label] = re.findall(r"label %([\w.$-]+)", t)
            n = re.search(r"!llvm\.loop !(\d+)", t)
            if n: node[label] = (int(n.group(1)), i)
        i += 1
    if not node: continue
    entry = next(iter(succ)); pred = {}
    for b, ts in succ.items():
        for t in ts: pred.setdefault(t, set()).add(b)
    order, seen, stack = [], {entry}, [(entry, iter(succ.get(entry, [])))]
    while stack:
        b, it = stack[-1]
        for t in it:
            if t not in seen: seen.add(t); stack.append((t, iter(succ.get(t, [])))); break
        else: order.append(b); stack.pop()
    order.reverse(); num = {b: i for i, b in enumerate(order)}; dom = {entry: entry}; change = True
    while change:
        change = False
        for b in order[1:]:
            new = None
            for p in pred.get(b, ()):
                if p in dom:
                    if new is None: new = p; continue
                    x, y = p, new
                    while x != y:
                        while num[x] > num[y]: x = dom[x]
                        while num[y] > num[x]: y = dom[y]
                    new = x
            if dom.get(b) != new: dom[b] = new; change = True
    def over(a, b):
        while b != a and b != entry: b = dom[b]
        return a == b
    body = {}  # node -> blocks of the loop, and heads
    heads = {}
    for b, (n, line) in node.items():
        for h in succ[b]:
            if h in num and over(h, b):
                seen2 = body.setdefault(n, {h}); heads.setdefault(n, h); work = [b]
                while work:
                    x = work.pop()
                    if x in seen2: continue
                    seen2.add(x); work += pred.get(x, ())
    for b, (n, line) in node.items():
        if n in body and any(h != heads[n] and h in body[n] for m2, h in heads.items() if m2 != n): drop.add(line)
    kept += len({n for n in body}) - len({node[b][0] for b in node if node[b][1] in drop}); dropped += len({node[b][0] for b in node if node[b][1] in drop})
for i in drop: lines[i] = re.sub(r", !llvm\.loop !\d+", "", lines[i])
print(f"inner.py: {kept} loops keep the wish, {dropped} outer loops lose it", file=sys.stderr)
sys.stdout.write("\n".join(lines))
