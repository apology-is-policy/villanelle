"""breaks660.py V2 PART PARTS: each break of the search of RC60 alone, and the tests that notice it (PARTS 0 only checks the places)."""
import pathlib, re, subprocess, sys
root, part, parts = pathlib.Path(sys.argv[1]), int(sys.argv[2]), int(sys.argv[3])
FA, SE, BD, CH = "src/facts.rs", "src/facts/search.rs", "src/bdd.rs", "src/check.rs"
B = [
 ("choice-against-the-model", SE, "let holds = solver.theory_atoms[atom].holds(model);", "let holds = !solver.theory_atoms[atom].holds(model);"),
 ("tested-not-noted", SE, "            tested.push(node.var);\n", ""),
 ("chosen-alternatives-only-if-true", SE, "                    behind.chosen.push((var, holds));\n", "                    if holds { behind.chosen.push((var, holds)); }\n"),
 ("premises-not-followed", SE, "                    open.extend(used);\n", ""),
 ("excludes-the-opposite", SE, "self.solver.bdd.literal(var, !holds)", "self.solver.bdd.literal(var, holds)"),
 ("excludes-nothing-more", SE, "for (var, holds) in behind.chosen.into_iter().rev() {", "for (var, holds) in behind.chosen.into_iter().rev().skip(1) {"),
 ("empty-proof-is-an-answer", SE, "if matches!(decision, Decision::Refuted(_) | Decision::Fault(_)) {", "if !matches!(decision, Decision::Limit { .. }) {"),
 ("no-steps-for-the-proof", SE, "let half = budget / 2;", "let half = budget;"),
 ("model-without-an-end-of-nodes", SE, "self.attempt(question, &mut left, near, Some(end))", "self.attempt(question, &mut left, near, Some(end).filter(|_| false))"),
 ("lemma-only-once", SE, "self.learned[at] = self.proves();", "self.learned[at] = true;"),
 ("new-lemma-only-once", SE, "self.learned.push(self.proves());", "self.learned.push(true);"),
 ("near-the-last", SE, "Way::Model(self.model_of(question.goal).or(last))", "Way::Model(last)"),
 ("near-none", SE, "Way::Model(self.model_of(question.goal).or(last))", "Way::Model(last.filter(|_| false))"),
 ("unlike", BD, "node.high != FALSE && like(node.var)", "node.high != FALSE && !like(node.var)"),
 ("into-a-dead-end", BD, "node.low == FALSE || node.high != FALSE && like(node.var)", "node.low == FALSE || like(node.var)"),
 ("old-models-answer", FA, "let is_current = |at: usize| at >= self.models.current;", "let is_current = |_: usize| true;"),
 ("instances-are-no-premises", FA, "let premises = [structure, facts, self.instances.len()];", "let premises = [structure, facts, 0];"),
 ("facts-are-no-premises", FA, "let premises = [structure, facts, self.instances.len()];", "let _ = facts; let premises = [structure, 0, self.instances.len()];"),
 ("models-not-kept", FA, "        self.models.found.push(model);\n", "        let _ = model;\n"),
 ("models-never-current", FA, "        if self.models.premises != premises {", "        if true {"),
 ("models-survive-the-facts", FA, "        self.models = Models::default();\n", ""),
 ("omega-skips", FA, "            self.omega.formulas += 1;\n", "            self.omega.formulas += 2;\n"),
 ("omega-without-credit", FA, "let given = self.omega.credit.min(*budget);", "let given = *budget;"),
 ("omega-never-paid", SE, "            self.solver.omega.credit += made as u64;\n", "            let _ = made;\n"),
 ("omega-not-named", SE, "        self.parts.extend((0..formulas).map(Part::Structure));\n", ""),
 ("a-model-is-a-yes", CH, "        let Some(decision) = self.solver.decide_unreported(negated) else {\n            return false;", "        let Some(decision) = self.solver.decide_unreported(negated) else {\n            return true;"),
]
if len(sys.argv) > 4: B = [b for b in B if b[0] in sys.argv[4:]]  # only these
kept = {f: (root / f).read_text() for f in {b[1] for b in B}}
bad = [f"{n}: {kept[f].count(o)} places" for n, f, o, _ in B if kept[f].count(o) != 1]
if bad: sys.exit("\n".join(bad))
if parts == 0: sys.exit(f"{len(B)} breaks, each at one place")
def tests():
    try: r = subprocess.run(["cargo", "test", "--locked", "--no-fail-fast", "--lib", "--test", "written_out", "--test", "checker", "--test", "bounds", "--", "facts::", "rc60", "rc44", "rc64"], cwd=root, capture_output=True, text=True, timeout=900)
    except subprocess.TimeoutExpired: return "1 tests fail (no end within 15 minutes)"
    found = re.findall(r"^test (\S+) \.\.\. FAILED", r.stdout, re.M)
    return f"{len(found)} tests fail {' '.join(f.split('::')[-1] for f in found[:4])}" if found else "NOTHING NOTICES IT" if r.returncode == 0 else "DOES NOT BUILD " + r.stderr[-300:].replace("\n", " ")
if part == 0: print(f"unbroken: {tests()}", flush=True)
for name, file, old, new in B[part::parts]:
    (root / file).write_text(kept[file].replace(old, new)); print(f"{name}: {tests()}", flush=True); (root / file).write_text(kept[file])
