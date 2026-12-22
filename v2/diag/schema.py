"""Put every break of the lines a change adds to the Rust sources into one program, switched by the environment.
usage: schema.py REPO BASE HEAD OUT.json [SKIP.json] FILE...     (rewrites the files in place; the work tree holds HEAD)
A break is a number. `VN2_MUT=N` turns it on at run time (module `mutant`). SKIP.json lists numbers to leave out: breaks
that do not compile. Numbers do not depend on SKIP."""
import json, re, subprocess, sys
TOK = re.compile(r"""(?P<ws>\s+)|(?P<com>//[^\n]*|/\*.*?\*/)|(?P<str>b?r(?P<h>\#*)".*?"(?P=h)|b?"(?:\\.|[^"\\])*")|(?P<chr>b?'(?:\\(?:u\{[^}]*\}|x..|.)|[^'\\])')|(?P<life>'\w+)|(?P<id>r\#\w+|[A-Za-z_]\w*)|(?P<num>\d[\w]*(?:\.\d\w*)?)|(?P<op><<=|>>=|\.\.=|\.\.\.|=>|->|::|&&|\|\||==|!=|<=|>=|\+=|-=|\*=|/=|%=|\^=|&=|\|=|<<|>>|\.\.|.)""", re.S)
OPEN, CLOSE = {"(": ")", "[": "]", "{": "}"}, {")", "]", "}"}
BOOL = {"is_some", "is_none", "is_empty", "contains", "contains_key", "any", "all", "starts_with", "ends_with", "is_ok", "is_err", "insert", "eat"}
CLOS = {"any", "all", "filter", "find", "position", "retain", "is_some_and", "is_none_or", "take_while", "skip_while", "rposition"}
NOSTMT = {"let", "return", "use", "fn", "struct", "enum", "impl", "trait", "break", "continue", "pub", "if", "match", "for", "while", "loop", "const", "static", "type", "mod", "unsafe", "extern", "else", "macro_rules", "where"}
def lex(s):
    out, i, line = [], 0, 1
    while i < len(s):
        m = TOK.match(s, i); k = m.lastgroup if m.lastgroup != "h" else "str"; t = m[0]
        if m["str"] is not None: k = "str"
        if k not in ("ws", "com"): out.append((t, k, i, m.end(), line))
        line += t.count("\n"); i = m.end()
    return out
class File:
    def __init__(self, path, text, added):
        self.path, self.s, self.added, self.t = path, text, added, lex(text); t = self.t; n = len(t)
        self.mate = [None] * n; st = []
        for i, x in enumerate(t):
            if x[1] == "op" and x[0] in OPEN: st.append(i)
            elif x[1] == "op" and x[0] in CLOSE: j = st.pop(); assert OPEN[t[j][0]] == x[0], (path, x); self.mate[i] = j; self.mate[j] = i
        assert not st; self.stop = n
        for i in range(n - 6):
            if [x[0] for x in t[i:i + 7]] == ["#", "[", "cfg", "(", "test", ")", "]"] and t[i + 7][0] == "mod": self.stop = i; break
        self.found = []; self.seen = set(); self.done = set()
    def v(self, i): return self.t[i][0] if 0 <= i < len(self.t) else ""
    def endop(self, i): return self.t[i][1] in ("id", "num", "str", "chr") and self.v(i) not in ("return", "in", "if", "match", "while", "else", "move") or self.v(i) in (")", "]", "}", "?")
    def right(self, i, stops):
        """The end (exclusive) of the expression from token i."""
        while i < self.stop:
            x = self.t[i]
            if x[1] == "op":
                if x[0] in CLOSE: return i
                if x[0] in stops: return i
                if x[0] == "{" and "{" in stops: return i
                if x[0] in OPEN: i = self.mate[i]
            elif x[0] in stops and x[1] == "id": return i
            i += 1
        return i
    def add(self, kind, a, b, pre, suf):
        """Tokens a..b (exclusive end) are wrapped."""
        if a >= b or a >= self.stop: return
        line = self.t[a][4]; key = (a, b, kind)
        if key in self.seen or not any(l in self.added for l in range(line, self.t[b - 1][4] + 1)): return
        if kind != "drop" and line not in self.added and self.t[b - 1][4] not in self.added: return
        if kind == "flip" and any(k[0] == a and k[1] == b and k[2] == "flip" for k in self.seen): return
        self.seen.add(key); self.found.append(dict(kind=kind, a=self.t[a][2], b=self.t[b - 1][3], line=line, last=self.t[b - 1][4], pre=pre, suf=suf, code=re.sub(r"\s+", " ", self.s[self.t[a][2]:self.t[b - 1][3]])[:160]))
    def flip(self, a, b): self.add("flip", a, b, "crate::mutant::flip(@, ", ")")
    def cond(self, a, b):
        """Split at the top level && and ||, and flip each part that is no `let`."""
        parts, i, s = [], a, a
        while i < b:
            x = self.t[i]
            if x[1] == "op" and x[0] in OPEN: i = self.mate[i] + 1; continue
            if x[0] == "&&" and i > s or x[0] == "||" and i > s and self.endop(i - 1): parts.append((s, i)); s = i + 1; self.done.add(i)
            i += 1
        parts.append((s, b))
        for p, q in parts:
            if self.v(p) != "let": self.flip(p, q)
    def left(self, i):
        while i > 0:
            x = self.t[i - 1]
            if x[1] == "op":
                if x[0] in CLOSE:
                    if x[0] == "}" and self.v(i) not in (".", "?"): return i
                    i = self.mate[i - 1]; continue
                if x[0] in OPEN or x[0] in (",", ";", "=", "=>", "&&", "||", "|", "+=", "-="): return i
            elif x[0] in ("return", "if", "while", "match", "in", "else", "break", "let", "move"): return i
            i -= 1
        return i
    def scan(self):
        t = self.t; pat = self.patterns()
        for i in range(self.stop):
            x, k = t[i][0], t[i][1]
            if k == "id" and x in ("if", "while"):
                j = self.right(i + 1, {"{", "=>"} if x == "if" else {"{"}); self.cond(i + 1, j)
            elif k == "op" and x in ("&&", "||") and i and self.endop(i - 1) and i not in pat and i not in self.done:
                a = i
                while True:
                    a = self.left(a)
                    if self.v(a - 1) in ("&&", "||") and a >= 2 and self.endop(a - 2): a -= 1
                    else: break
                b = i
                while True:
                    b = self.right(b + 1, {"&&", "||", ",", ";", "=>", "{", "else"})
                    if self.v(b) not in ("&&", "||"): break
                if self.v(a - 1) not in ("if", "while"): self.cond(a, b)
            elif k == "op" and i not in pat and (x in ("==", "!=", "<=", ">=") or x in ("<", ">") and self.s[t[i][2] - 1] in " \n" and self.s[t[i][3]] == " "):
                a, b = self.left(i), self.right(i + 1, {"&&", "||", ",", ";", "=>", "{", "else", "|"})
                if self.v(a) != "let": self.flip(a, b)
            elif k == "id" and x in CLOS and self.v(i - 1) == "." and self.v(i + 1) == "(" and self.v(i + 2) in ("|", "move"):
                j = i + 2 + (self.v(i + 2) == "move") + 1
                while self.v(j) != "|": j = self.mate[j] + 1 if self.v(j) in OPEN else j + 1
                e = self.mate[i + 1]
                if self.v(e - 1) == ",": e -= 1
                if self.v(j + 1) != "{": self.cond(j + 1, e)
            elif k == "id" and x in ("true", "false") and i not in pat and self.v(i - 1) in ("(", ",", "=", ":", "{", "=>", ";", "}") and self.v(i + 1) in (")", ",", ";", "}"): self.flip(i, i + 1)
            elif k == "op" and x in ("+", "-") and self.v(i + 1) == "1" and i and self.endop(i - 1): self.add("one", i + 1, i + 2, "crate::mutant::one(@, ", ")")
            elif k == "id" and x == "let" and self.v(i - 1) not in ("if", "while", "&&", "("):
                e = self.right(i + 1, {";"}); q = self.right(i + 1, {"=", ";"})
                if self.v(e) == ";" and self.v(q) == "=" and self.v(e - 1) == ")":
                    m = self.mate[e - 1]
                    if self.v(m - 1) in BOOL and self.v(m - 2) == ".": self.cond(q + 1, e)
            elif k == "id" and x == "fn" and t[i][4] in self.added:
                o = self.right(i + 1, {"{", ";"})
                if self.v(o) != "{": continue
                sig = self.s[t[i][2]:t[o][2]]; c = self.mate[o]; ret = re.search(r"->\s*(.*?)\s*$", sig.replace("\n", " ")); ret = ret[1] if ret else ""
                if ret == "bool" and c > o + 1: self.add("flip", o + 1, c, "crate::mutant::flip(@, {", "})")
                give = "None" if ret.startswith("Option<") else "Ok(())" if ret.startswith("Result<(),") else "Ok(None)" if ret.startswith("Result<Option<") else None
                if give and c > o + 1: self.add("give " + give, o + 1, o + 2, "if crate::mutant::off(@) { return " + give + "; } ", "")
            if (i == 0 or self.v(i - 1) in ("{", "}", ";")) and x not in NOSTMT and (k == "id" or x == "*") and i not in pat:
                e = self.right(i, {";", ",", "=>"})
                if self.v(e) == ";": self.add("drop", i, e + 1, "if crate::mutant::keep(@) { ", " }")
        return self.found
    def patterns(self):
        """The tokens inside the patterns of match arms and of let; also note arms that a guard can turn off."""
        pat, t = set(), self.t
        for i in range(self.stop):
            if t[i][1] != "id": continue
            if t[i][0] == "match":
                o = self.right(i + 1, {"{"})
                if self.v(o) != "{": continue
                c = self.mate[o]; j = o + 1; arms = []
                while j < c:
                    while self.v(j) == "#": j = self.mate[j + 1] + 1
                    e = self.right(j, {"=>"}); g = self.right(j, {"=>", "if"}); pat.update(range(j, g)); arms.append((j, e, g))
                    if self.v(e + 1) == "{" and self.v(self.mate[e + 1] + 1) not in (".", "?"): j = self.mate[e + 1] + 1
                    else: j = self.right(e + 1, {","})
                    if self.v(j) == ",": j += 1
                rest = [a for a in arms if a[1] == a[0] + 1 and a[1] == a[2] and (self.v(a[0]) == "_" or re.match(r"[a-z]", self.v(a[0])))]
                if rest:
                    for a, e, g in arms:
                        if e == g and (a, e, g) not in rest: self.add("no arm", a, e, "", " if crate::mutant::keep(@)")
            elif t[i][0] == "let": pat.update(range(i + 1, self.right(i + 1, {"=", ";", "{"})))
            elif t[i][0] == "matches" and self.v(i + 1) == "!":
                q = self.right(i + 3, {","}); pat.update(range(q + 1, self.right(q + 1, {"if"})))
        return pat
def main():
    a = sys.argv[1:]; repo, base, head, out = a[:4]; a = a[4:]; skip = set()
    if a[0].endswith(".json"): skip = set(json.load(open(a[0]))); a = a[1:]
    git = lambda *x: subprocess.run(["git", "-C", repo, *x], capture_output=True, text=True, check=True).stdout
    every, n = [], 0
    for path in a:
        added = set()
        for m in re.finditer(r"^@@ -\S+ \+(\d+)(?:,(\d+))? @@", git("diff", "-U0", base, head, "--", path), re.M): added.update(range(int(m[1]), int(m[1]) + int(m[2] or 1)))
        text = git("show", f"{head}:{path}"); f = File(path, text, added); found = sorted(f.scan(), key=lambda b: (b["a"], -b["b"])); ins = []
        for b in found:
            n += 1; b["n"], b["file"] = n, path
            if n in skip: continue
            ins.append((b["a"], 1, -b["b"], n, b["pre"].replace("@", str(n)))); ins.append((b["b"], 0, -b["a"], -n, b["suf"].replace("@", str(n))))
            every.append({k: b[k] for k in ("n", "file", "line", "last", "kind", "code")})
        ins.sort(); res, at = [], 0
        for p, _, _, _, s in ins: res.append(text[at:p]); res.append(s); at = p
        res.append(text[at:]); open(f"{repo}/{path}", "w").write("".join(res))
    json.dump(every, open(out, "w"), ensure_ascii=False, indent=0); print(len(every), "breaks")
if __name__ == "__main__": main()
