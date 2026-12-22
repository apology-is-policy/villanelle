"""loopbreaks.py SHARD SHARDS : breaks codegen::loops::hidden one place at a time; the unit tests and the test of the kernels must see each."""
import subprocess, sys
P = "v2/src/codegen/loops.rs"; src = open(P).read()
B = [
 ("a load of any width", 'Some((width.as_str(), slot))', 'Some((load.unwrap().split_once(", ptr ").unwrap().0, slot))'),
 ("a load of any slot", 'load.and_then(|load| load.split_once(", ptr ")) == Some((width.as_str(), slot))', 'load.and_then(|load| load.split_once(", ptr ")).is_some_and(|l| l.0 == width.as_str() || l.1 == slot)'),
 ("no sub", 'let steps = [format!("add i{bits} "), format!("sub i{bits} ")];', 'let steps = [format!("add i{bits} "), format!("add i{bits} ")];'),
 ("mul counts", 'format!("sub i{bits} ")]', 'format!("mul i{bits} ")]'),
 ("a step that is no number", 'loads(from, slot) && step.parse::<u64>().is_ok()', 'loads(from, slot) && !step.is_empty()'),
 ("a count from another value", 'loads(from, slot) && step.parse::<u64>().is_ok()', '!from.is_empty() && step.parse::<u64>().is_ok()'),
 ("every width stored", 'let written = format!("store i{bits} ");', 'let written = format!("store i{} ", if bits == 32 { 64 } else { bits });'),
 ("not the last line", '(block.start..block.end)\n                .filter_map(|at| Some((at, lines[at]', '(block.start + 1..block.end)\n                .filter_map(|at| Some((at, lines[at]'),
 ("one closing branch is enough", 'closing.iter().all(|&block| {', 'closing.iter().any(|&block| {'),
 ("a closing block need not write", 'own.peek().is_some() && own.all(', 'own.all('),
 ("one write is enough", 'own.peek().is_some() && own.all(', 'own.peek().is_some() && own.any('),
 ("a block inside the loop", '!inside.contains(&index)\n', 'true\n'),
 ("a block that nothing leads to", '&& !before[index].is_empty()\n', ''),
 ("one path from the loop is enough", 'before[index].iter().all(|from| inside.contains(from))', 'before[index].iter().any(|from| inside.contains(from))'),
 ("any place written", 'to.starts_with("%out_")\n                        && ', ''),
 ("a value not of the slot", 'loads(value, slot) && counts(slot))', 'counts(slot))'),
 ("not counted", 'loads(value, slot) && counts(slot))', 'loads(value, slot))'),
 ("one name for all", 'stops += 1;', ''),
 ("the store keeps its value", 'out.push_str(&line.replacen(value, &stop, 1));', 'out.push_str(line);'),
 ("the first block is no start", 'let mut met = BTreeSet::from([0]);', 'let mut met = BTreeSet::new();'),
 ("blocks are met again", 'if met.insert(target) {\n                next.push(target);\n            }', 'if met.insert(target) && target != 1 {\n                next.push(target);\n            }'),
 ("the loop without its head", 'let mut inside = BTreeSet::from([head]);', 'let mut inside = BTreeSet::new();'),
 ("the loop is its closing blocks", 'next.extend(&before[block]);', ''),
 ("not in emit_llvm", None, ("Ok(loops::hidden(&out, usize_bits))", "Ok(out)")),
 ("not in the harness", None, ("Ok(loops::hidden(&count_allocations(&out), usize_bits))", "Ok(count_allocations(&out))")),
]
shard, shards = map(int, sys.argv[1:])
def test():
    a = subprocess.run("cd v2 && cargo test --locked --lib loops 2>&1 && cargo test --locked --test loop_alignment_native 2>&1", shell=True, capture_output=True, text=True)
    out = a.stdout
    if "error[" in out or "could not compile" in out: return "DOES NOT COMPILE: " + "; ".join(l for l in out.splitlines() if l.startswith("error"))[:200]
    return "caught by " + ", ".join(sorted({l.split()[1].split("::")[-1] for l in out.splitlines() if l.startswith("test ") and l.endswith("FAILED")})) if a.returncode else "SURVIVES"
if shard == 0: print("unbroken:", test(), flush=True)
for i, (name, a, b) in enumerate(B):
    if i % shards != shard: continue
    if a is None: q = "v2/src/codegen.rs"; t = open(q).read(); assert t.count(b[0]) == 1; n = t.replace(*b)
    else:
        q, t = P, src; head, sep, tail = src.partition("#[cfg(test)]"); assert head.count(a) == 1, (name, head.count(a)); n = head.replace(a, b) + sep + tail
    if n == t: print(f"{name}: NOTHING CHANGED", flush=True); continue
    open(q, "w").write(n)
    try: print(f"{name}: {test()}", flush=True)
    finally: open(q, "w").write(t)
