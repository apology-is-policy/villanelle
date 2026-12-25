"""gen.py SHAPE N POLICY(0|1) [SKIP]: a control with N decisions, in the core text."""
import sys
HOST = """contingent extern control undo(n: u8) ■ {done} uses log
extern control ping(n: u8) ■ {ok │ late} uses net
extern control risk(n: u8) ■ {ok │ late} faults uses net
"""
EVEN = """policy even {
  even { ping ▸ ok → even │ late → odd undo → ⊥ }
  odd { ping ▸ ok → odd │ late → even undo ▸ done → even }
}
"""
def program(shape, n, policy, skip=None):
    out = []
    if shape == "parity":  # n independent decisions; the state is the parity of the late ones
        p = """policy p {
  even { ping ▸ ok → even │ late → odd undo ▸ done → odd ■ ok → ⊥ }
  odd { ping ▸ ok → odd │ late → even undo ▸ done → even ■ no → ⊥ }
}
"""
        p = p.replace(" ■ ok → ⊥ }", " }", 1).replace("undo ▸ done → even ■ no → ⊥", "undo ▸ done → even ■ ok → ⊥")
        body = [f"⊤ ▷ a{i} : Δ ping({i%200}) ▸ ok │ late" for i in range(n)]
        body += [f"a{i}.late ▷ u{i} : Δ undo({i%200}) ▸ done" for i in range(n) if i != skip]
    elif shape == "pairs":  # each late one is undone at once
        p = "policy p { even { ping ▸ ok → even │ late → odd undo → ⊥ } odd { ping → ⊥ undo ▸ done → even ■ → ⊥ } }\n"
        body = []
        for i in range(n):
            body.append(f"⊤ ▷ a{i} : Δ ping({i%200}) ▸ ok │ late")
            if i != skip: body.append(f"a{i}.late ▷ u{i} : Δ undo({i%200}) ▸ done")
    elif shape == "calls":  # the pairs, each by a call
        p = "policy p { even { ping ▸ ok → even │ late → odd undo → ⊥ } odd { ping → ⊥ undo ▸ done → even ■ → ⊥ } }\n"
        out.append("control g(n: u8) ■ {ok │ late} uses log, net\n  ⊤ ▷ d : Δ ping(n) ▸ ok │ late\n  d.ok ▷ ■ ok\n  ⊤ ▷ ■ late\n")
        body = []
        for i in range(n):
            body.append(f"⊤ ▷ a{i} : Δ g({i%200}) ▸ ok │ late")
            if i != skip: body.append(f"a{i}.late ▷ u{i} : Δ undo({i%200}) ▸ done")
    out.append("control f() ■ {ok} uses log, net\n" + "\n".join("  " + l for l in body) + "\n  ⊤ ▷ ■ ok\n")
    if policy: out.append(p + "require f satisfies p\n")
    return HOST + "".join(out)
if __name__ == "__main__":
    s, n, p, *k = sys.argv[1:]
    print(program(s, int(n), int(p), int(k[0]) if k else None), end="")
