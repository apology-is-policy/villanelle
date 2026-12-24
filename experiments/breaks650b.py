"""breaks650b.py V2 PART PARTS: each break of the bounds alone, and the tests that notice it (PARTS 0 only checks the places)."""
import pathlib, re, subprocess, sys
root, part, parts = pathlib.Path(sys.argv[1]), int(sys.argv[2]), int(sys.argv[3])
BO, SE, CH, RE = "src/bounds.rs", "src/facts/search.rs", "src/check.rs", "src/reads.rs"
B = [
 ("ends-not-exchanged", BO, "if times.is_negative()", "if false && times.is_negative()"),
 ("least-is-greatest", BO, "|(a, b)| a.min(b)", "|(a, b)| a.max(b)"),
 ("greatest-is-least", BO, "|(a, b)| a.max(b)", "|(a, b)| a.min(b)"),
 ("bases-not-compared", BO, "value.base != near[0].base", "false && value.base != near[0].base"),
 ("types-never-asked", BO, "value.base != near[0].base", "value.base != near[0].base || true"),
 ("type-says-as-much", BO, "is_none_or(|ty| low > ty)", "is_none_or(|ty| low >= ty)"),
 ("one-value-needs-a-fact", BO, "if values.len() < 2 {", "if values.is_empty() {"),
 ("no-low", BO, "        if let Some(low) = low {", "        if let Some(low) = low.filter(|_| false) {"),
 ("no-high", BO, "        if let Some(high) = high {", "        if let Some(high) = high.filter(|_| false) {"),
 ("first-history-only", BO, "for (there, value) in values {", "for (there, value) in &values[..1] {"),
 ("names-not-followed", BO, "let known = self.bounds.near.get(id).map(|(_, near)| near.clone());", "let known: Option<Near> = None;"),
 ("literal-one-more", BO, "Some(Int::from_u64(length as u64))", "Some(Int::from_u64(length as u64 + 1))"),
 ("literal-unread", BO, "Some(Int::from_u64(length as u64))", "Some(Int::from_u64(length as u64)).filter(|_| false)"),
 ("usize-is-constant", BO, "ty != Some(IntType::Usize)", "true"),
 ("histories-not-followed", BO, "follows = self.bdd.and(follows, *on);", "let _ = on;"),
 ("proof-without-values", BO, "premises.extend(self.given.get(&term).into_iter().flatten());", ""),
 ("proof-not-followed", BO, "open.extend(mentioned.filter(|term| seen.insert(**term)));", "let _ = mentioned.filter(|term| seen.insert(**term)).count();"),
 ("proof-without-bounds", BO, "if let Some(stated) = self.stated.get(&term) {", "if let Some(stated) = self.stated.get(&term).filter(|_| false) {"),
 ("proof-from-all", SE, "if !of_a_term && !from.contains(&at) {", "if false && !of_a_term && !from.contains(&at) {"),
 ("length-not-given", CH, '        self.solver\n            .bounds\n            .given_by(len_new_id, self.solver.facts.len());\n', ""),
 ("bounds-never-stated", CH, "            solver.state_bound(id, premise);\n", ""),
 ("bounds-after-the-question", CH, "        while let Some((id, premise)) = solver.next_bound() {", "        while let Some((id, premise)) = None::<(usize, Formula)> {"),
 ("far-refutation", SE, "if far < 2 || far == usize::MAX {", "if far < 2000 || far == usize::MAX {"),
 ("near-stops-early", SE, "near = middle + 1,", "near = far,"),
 ("near-keeps-first", SE, "                    far = middle;\n", "                    far = middle; near = far;\n"),
 ("near-by-usize", SE, "if term != self.solver.usize_max_term {", "if true {"),
 ("near-no-steps", SE, "distances[next] = distances[at] + 1;", "distances[next] = distances[at];"),
 ("not-asked", SE, "self.solver.bound_of(term).into_iter()", "self.solver.bound_of(term).filter(|_| false).into_iter()"),
 ("push-two", CH, "=> Some(len_old.add(&one)),", "=> Some(len_old.add(&one).add(&one)),"),
 ("pop-none", CH, "                Some(len_old.sub(&one))\n", "                Some(len_old.clone())\n"),
 ("append-alone", CH, "len_other_id.map(|other| len_old.add(&LinearTerm::var(other)))", "len_other_id.map(|_| len_old.clone())"),
 ("components-unbounded", RE, "        self.bound(own, &parts);\n", ""),
 ("names-unbounded", RE, "        self.bound(id, &values);\n", ""),
]
kept = {f: (root / f).read_text() for f in {b[1] for b in B}}
bad = [f"{n}: {kept[f].count(o)} places" for n, f, o, _ in B if kept[f].count(o) != 1]
if bad: sys.exit("\n".join(bad))
if parts == 0: sys.exit(f"{len(B)} breaks, each at one place")
def tests():
    r = subprocess.run(["cargo", "test", "--locked", "--no-fail-fast", "--lib", "--test", "bounds", "--test", "reads", "--", "rc64", "a_chain_of_conditional"], cwd=root, capture_output=True, text=True, timeout=1200)
    found = re.findall(r"^test (\S+) \.\.\. FAILED", r.stdout, re.M)
    return f"{len(found)} tests fail {' '.join(f.split('::')[-1] for f in found[:4])}" if found else "NOTHING NOTICES IT" if r.returncode == 0 else "DOES NOT BUILD " + r.stderr[-300:].replace("\n", " ")
if part == 0: print(f"unbroken: {tests()}", flush=True)
for name, file, old, new in B[part::parts]:
    (root / file).write_text(kept[file].replace(old, new)); print(f"{name}: {tests()}", flush=True); (root / file).write_text(kept[file])
