//! What a loop of a module asks of LLVM.
//!
//! # Where a scan stops (review finding RB38)
//!
//! A control such as `ascending_end` counts up to the place where a run ends
//! and gives that place as its result. Its caller then computes addresses
//! from it. Once the control is inlined, LLVM's loop strength reduction sees
//! those addresses and gives the scan a running value for each of them: a
//! scan of two loads and two comparisons took 15 instructions a round, where
//! it needs 6. So an integer of an address's width that every round of a loop
//! changes by a constant goes through [`HIDDEN`] where a path that leaves the
//! loop gives it as a result. That is an empty piece of assembly that gives
//! back what it was given: LLVM keeps the value and no longer knows that the
//! loop counts it. No instruction comes of it.
//!
//! Only these values are hidden. The place where a binary search stops is no
//! running value, and with it hidden LLVM made a branch of the choice of the
//! next half. A scan that gives a reference to the element it found is
//! faster with a running address (`experiments/phase_four`).
//!
//! # Where a loop begins (review finding RB37)
//!
//! A linker puts a function at a multiple of 16 bytes, so the same loop lies
//! across the end of a line of the instruction cache in one program and not
//! in the next. For a loop of a few instructions that is up to 1.6 times the
//! time. Here every loop of a module asks for a multiple of 32: LLVM reads the
//! wish from a node that the branches back to the loop's head name, one node
//! for all of them and none shared with another loop. Clang 18 reads it.
//! Clang 15 does not, and takes the flag `-falign-loops=32` instead.
//!
//! The padding that it takes is run through each time a loop is entered. On
//! x86-64 the slowest of the four places gains more than that costs. On Arm
//! it does not, and `vn2 emit-llvm` leaves such a module as it is.

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::fmt::Write;

const ALIGNMENT: u32 = 32;

/// An operand that the result repeats. It reads and writes nothing, so a call
/// whose result is not used goes away.
const HIDDEN: &str = "asm \"\", \"=r,0\"";

struct Block<'a> {
    label: &'a str,
    /// The first line after the label.
    start: usize,
    /// The line that ends its last instruction, and where that branches to.
    end: usize,
    targets: Vec<&'a str>,
}

/// The module `ir` with the wish on each branch that closes a loop.
pub(super) fn aligned(ir: &str) -> String {
    debug_assert!(!ir.contains("\n!0 = "), "a module without numbered nodes");
    let lines: Vec<&str> = ir.lines().collect();
    let mut closing: BTreeMap<usize, usize> = BTreeMap::new();
    let mut loops = 0;
    for (first, at) in functions(&lines) {
        let mut nodes = HashMap::new();
        for (line, head) in branches_back(&blocks(&lines, first, at)) {
            let node = *nodes.entry(head).or_insert_with(|| {
                loops += 1;
                loops
            });
            closing.insert(line, node);
        }
    }
    let mut out = String::with_capacity(ir.len() + 64 * loops);
    for (at, line) in lines.iter().enumerate() {
        match closing.get(&at) {
            Some(node) => {
                let code = line.split(';').next().unwrap_or(line).trim_end();
                let _ = writeln!(out, "{code}, !llvm.loop !{node}");
            }
            None => {
                out.push_str(line);
                out.push('\n');
            }
        }
    }
    if loops > 0 {
        let _ = writeln!(out, "\n!0 = !{{!\"llvm.loop.align\", i32 {ALIGNMENT}}}");
        for node in 1..=loops {
            let _ = writeln!(out, "!{node} = distinct !{{!{node}, !0}}");
        }
    }
    out
}

/// The module `ir` in which a control gives the place where a loop of its own
/// stopped counting without saying that the loop counted it. A path leaves a
/// loop at a block that only the loop's blocks lead to.
pub(super) fn hidden(ir: &str, bits: u32) -> String {
    let lines: Vec<&str> = ir.lines().collect();
    let load = format!("load i{bits}, ptr ");
    // The lines that give such a value, each with the value.
    let mut giving: BTreeMap<usize, &str> = BTreeMap::new();
    for (first, end) in functions(&lines) {
        let blocks = blocks(&lines, first, end);
        let before = leading(&blocks);
        let made: HashMap<&str, &str> = lines[first..end]
            .iter()
            .filter_map(|line| line.trim_start().split_once(" = "))
            .collect();
        // The slot that a value was loaded from.
        let loaded = |value: &str| made.get(value)?.strip_prefix(load.as_str());
        // Whether the value is the slot's own and a constant more or less.
        let counted = |value: &str, slot: &str| {
            let code = made.get(value).copied().unwrap_or_default();
            let steps = [format!("add i{bits} "), format!("sub i{bits} ")];
            let operands = steps
                .iter()
                .find_map(|step| code.strip_prefix(step.as_str()));
            operands
                .and_then(|operands| operands.split_once(", "))
                .is_some_and(|(from, step)| {
                    loaded(from) == Some(slot) && step.parse::<u64>().is_ok()
                })
        };
        let written = format!("store i{bits} ");
        let stores = |block: &Block| {
            (block.start..block.end)
                .filter_map(|at| Some((at, lines[at].trim_start().strip_prefix(&written)?)))
                .filter_map(|(at, store)| Some((at, store.split_once(", ptr ")?)))
                .collect::<Vec<_>>()
        };
        let mut loops: BTreeMap<usize, BTreeSet<usize>> = BTreeMap::new();
        for (line, head) in branches_back(&blocks) {
            let closing = blocks.iter().position(|block| block.end == line);
            loops.entry(head).or_default().extend(closing);
        }
        for (head, closing) in loops {
            let inside = within(&before, head, &closing);
            // A slot is counted if each closing block writes it, and only so.
            let counts = |slot: &str| {
                closing.iter().all(|&block| {
                    let writes = stores(&blocks[block]);
                    let mut own = writes.iter().filter(|(_, (_, to))| *to == slot).peekable();
                    own.peek().is_some() && own.all(|(_, (value, _))| counted(value, slot))
                })
            };
            for (index, block) in blocks.iter().enumerate() {
                let leaves = !inside.contains(&index)
                    && !before[index].is_empty()
                    && before[index].iter().all(|from| inside.contains(from));
                if !leaves {
                    continue;
                }
                for (at, (value, to)) in stores(block) {
                    if to.starts_with("%out_") && loaded(value).is_some_and(counts) {
                        giving.insert(at, value);
                    }
                }
            }
        }
    }
    let mut out = String::with_capacity(ir.len() + 100 * giving.len());
    let mut stops = 0;
    for (at, line) in lines.iter().enumerate() {
        if let Some(value) = giving.get(&at) {
            let stop = format!("%stop{stops}");
            stops += 1;
            let _ = writeln!(
                out,
                "  {stop} = call i{bits} {HIDDEN}(i{bits} {value}) nounwind willreturn readnone"
            );
            out.push_str(&line.replacen(value, &stop, 1));
        } else {
            out.push_str(line);
        }
        out.push('\n');
    }
    out
}

/// For each block the blocks that lead to it, of those that the entry leads to.
fn leading(blocks: &[Block]) -> Vec<Vec<usize>> {
    let known = by_label(blocks);
    let mut before = vec![Vec::new(); blocks.len()];
    let mut met = BTreeSet::new();
    let mut next = vec![0];
    while let Some(index) = next.pop() {
        for &target in blocks[index].targets.iter().filter_map(|t| known.get(t)) {
            before[target].push(index);
            if met.insert(target) {
                next.push(target);
            }
        }
    }
    before
}

/// The blocks of a loop: its head, and those that lead to one of its closing
/// branches without passing the head.
fn within(before: &[Vec<usize>], head: usize, closing: &BTreeSet<usize>) -> BTreeSet<usize> {
    let mut inside = BTreeSet::from([head]);
    let mut next: Vec<usize> = closing.iter().copied().collect();
    while let Some(block) = next.pop() {
        if inside.insert(block) {
            next.extend(&before[block]);
        }
    }
    inside
}

/// The bodies of the functions that a module defines, from the line after the
/// opening brace to that of the closing one.
fn functions(lines: &[&str]) -> Vec<(usize, usize)> {
    let mut found = Vec::new();
    let mut at = 0;
    while at < lines.len() {
        if !lines[at].starts_with("define ") {
            at += 1;
            continue;
        }
        while !lines[at].trim_end().ends_with('{') {
            at += 1;
        }
        let first = at + 1;
        while lines[at] != "}" {
            at += 1;
        }
        found.push((first, at));
    }
    found
}

fn by_label<'a>(blocks: &[Block<'a>]) -> HashMap<&'a str, usize> {
    let numbered = blocks.iter().enumerate();
    numbered
        .map(|(index, block)| (block.label, index))
        .collect()
}

/// The blocks of the function whose body is `lines[first..end]`.
fn blocks<'a>(lines: &[&'a str], first: usize, end: usize) -> Vec<Block<'a>> {
    let mut blocks = Vec::new();
    let mut label = "";
    let mut start = first;
    let mut at = first;
    while at < end {
        let line = lines[at];
        let code = line.trim_start();
        if code.len() == line.len()
            && let Some((name, _)) = line.split_once(':')
            && name.chars().all(of_label)
        {
            label = name;
            start = at + 1;
        } else if ["br ", "switch ", "ret ", "unreachable"]
            .iter()
            .any(|last| code.starts_with(last))
        {
            let begins = at;
            // The cases of a `switch` may have lines of their own.
            if code.starts_with("switch ") {
                while !lines[at].contains(']') {
                    at += 1;
                }
            }
            let targets = lines[begins..=at].iter().flat_map(|l| labels(l)).collect();
            blocks.push(Block {
                label,
                start,
                end: at,
                targets,
            });
        }
        at += 1;
    }
    blocks
}

/// The labels that a line of a terminator names.
fn labels(line: &str) -> impl Iterator<Item = &str> {
    let code = line.split(';').next().unwrap_or(line);
    code.split("label %")
        .skip(1)
        .map(|rest| &rest[..rest.find(|c| !of_label(c)).unwrap_or(rest.len())])
}

fn of_label(c: char) -> bool {
    c.is_ascii_alphanumeric() || "._$-".contains(c)
}

/// The branches that close a loop, by their lines in order, each with the
/// block of the loop's head: those that a walk from the entry finds going to
/// a block it is still within. A branch that closes two loops at once is the
/// inner one's.
fn branches_back(blocks: &[Block]) -> Vec<(usize, usize)> {
    let known = by_label(blocks);
    let mut found: BTreeMap<usize, usize> = BTreeMap::new();
    if blocks.is_empty() {
        return Vec::new();
    }
    // For each block that the walk has met, its place on the path from the
    // entry, counted from one, or 0 when the walk has left it.
    let mut met: Vec<Option<usize>> = vec![None; blocks.len()];
    let mut path = vec![(0, 0)];
    met[0] = Some(1);
    while let Some((block, next)) = path.last_mut() {
        let block = *block;
        let Some(target) = blocks[block].targets.get(*next) else {
            met[block] = Some(0);
            path.pop();
            continue;
        };
        *next += 1;
        let Some(&target) = known.get(target) else {
            continue;
        };
        match met[target] {
            None => {
                path.push((target, 0));
                met[target] = Some(path.len());
            }
            Some(0) => {}
            Some(depth) => {
                let head = found.entry(blocks[block].end).or_insert(target);
                if met[*head] < Some(depth) {
                    *head = target;
                }
            }
        }
    }
    found.into_iter().collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A loop that counts `%slot_0` by `step` and gives it at `out`.
    fn scan(step: &str, given: &str) -> String {
        format!(
            "\
define i32 @scan(i64 %n, ptr %out_0_0) {{
entry:
  %slot_0 = alloca i64
  %slot_1 = alloca i64
  store i64 0, ptr %slot_0
  br label %head
head:
  %r0 = load i64, ptr %slot_0
  %r1 = {step}
  %r2 = icmp eq i64 %r0, %n
  br i1 %r2, label %done, label %again
again:
  store i64 %r1, ptr %slot_0
  br label %head
done:
  %r3 = load i64, ptr %slot_0
{given}
  ret i32 0
}}
"
        )
    }

    #[test]
    fn a_control_gives_the_place_where_a_scan_stopped_without_its_count_rb38() {
        let plain = "  store i64 %r3, ptr %out_0_0";
        let call = "call i64 asm \"\", \"=r,0\"(i64 %r3) nounwind willreturn readnone";
        let stop = format!("  %stop0 = {call}\n  store i64 %stop0, ptr %out_0_0");
        for step in ["add i64 %r0, 1", "sub i64 %r0, 8"] {
            assert_eq!(hidden(&scan(step, plain), 64), scan(step, &stop), "{step}");
        }
        // Given twice, it has two names.
        let twice = format!("{plain}\n{plain}");
        let both = format!("{stop}\n{}", stop.replace("%stop0", "%stop1"));
        let step = "add i64 %r0, 1";
        assert_eq!(hidden(&scan(step, &twice), 64), scan(step, &both));
    }

    #[test]
    fn what_no_scan_counted_is_given_as_it_is_rb38() {
        let plain = "  store i64 %r3, ptr %out_0_0";
        let same = |ir: &str, bits| assert_eq!(hidden(ir, bits), ir);
        // Not counted by a constant: a search, a product, another value.
        for step in [
            "add i64 %r0, %n",
            "mul i64 %r0, 2",
            "add i64 %n, 1",
            "load i64, ptr %slot_1",
        ] {
            same(&scan(step, plain), 64);
        }
        let step = "add i64 %r0, 1";
        // Another width, and a value that stays in the control.
        same(&scan(step, plain), 32);
        same(&scan(step, "  store i64 %r3, ptr %slot_1"), 64);
        same(
            &scan(
                step,
                "  %r4 = add i64 %r3, 1\n  store i64 %r4, ptr %out_0_0",
            ),
            64,
        );
        // One of two closing branches does not count, or a round writes twice.
        let skips = "  br i1 %r2, label %head, label %again";
        same(
            &scan(step, plain).replace(
                "label %again\nagain:",
                &format!("label %more\nmore:\n{skips}\nagain:"),
            ),
            64,
        );
        let resets = "  store i64 %n, ptr %slot_0\n  store i64 %r1, ptr %slot_0\n  br label %head";
        same(
            &scan(step, plain).replace("  store i64 %r1, ptr %slot_0\n  br label %head", resets),
            64,
        );
        // A round that counts another slot's value.
        let other =
            scan(step, plain).replace("%r0 = load i64, ptr %slot_0", "%r0 = load i64, ptr %slot_1");
        same(&other, 64);
        // A round and the entry give no place where the loop stopped.
        let again = "  store i64 %r1, ptr %slot_0\n  br label %head";
        let early = format!("  store i64 %r0, ptr %out_0_0\n{again}");
        same(&scan(step, "").replace(again, &early), 64);
        let entry =
            "  %r9 = load i64, ptr %slot_0\n  store i64 %r9, ptr %out_0_0\n  br label %head\nhead:";
        same(
            &scan(step, "").replace("  br label %head\nhead:", entry),
            64,
        );
        // A block that another path reaches too, and code without a loop.
        let past = scan(step, plain).replace(
            "  br label %head\nhead:",
            "  br i1 %n, label %head, label %done\nhead:",
        );
        same(&past, 64);
        same(
            &scan(step, plain).replace("  br label %head\ndone:", "  br label %done\ndone:"),
            64,
        );
    }

    #[test]
    fn each_loop_has_one_node_on_all_its_closing_branches_rb37() {
        let ir = "\
@text = constant [3 x i8] c\"br \"

define void @nested(i1 %c, i32 %k)
    nounwind {
entry:
  br label %outer
outer: ; preds = %entry
  br i1 %c, label %inner, label %done ; not a loop's end
; note: a comment
inner:
  switch i32 %k, label %again [
    i32 1, label %outer
    i32 2, label %inner ; both
  ]
again:
  br i1 %c, label %inner, label %last, !prof !{!\"branch_weights\", i32 1, i32 9} ; back
last:
  br label %outer
done:
  ret void
}

define void @straight(i1 %c) {
  br i1 %c, label %a, label %b
a:
  br label %b
b:
  ret void
}

define void @one() {
entry:
  br label %entry.loop
entry.loop:
  br label %entry.loop
}
";
        let expected = "\
@text = constant [3 x i8] c\"br \"

define void @nested(i1 %c, i32 %k)
    nounwind {
entry:
  br label %outer
outer: ; preds = %entry
  br i1 %c, label %inner, label %done ; not a loop's end
; note: a comment
inner:
  switch i32 %k, label %again [
    i32 1, label %outer
    i32 2, label %inner ; both
  ], !llvm.loop !1
again:
  br i1 %c, label %inner, label %last, !prof !{!\"branch_weights\", i32 1, i32 9}, !llvm.loop !1
last:
  br label %outer, !llvm.loop !2
done:
  ret void
}

define void @straight(i1 %c) {
  br i1 %c, label %a, label %b
a:
  br label %b
b:
  ret void
}

define void @one() {
entry:
  br label %entry.loop
entry.loop:
  br label %entry.loop, !llvm.loop !3
}

!0 = !{!\"llvm.loop.align\", i32 32}
!1 = distinct !{!1, !0}
!2 = distinct !{!2, !0}
!3 = distinct !{!3, !0}
";
        assert_eq!(aligned(ir), expected);
        let straight = "define void @f() {\n  ret void\n}\n";
        assert_eq!(aligned(straight), straight);
    }
}
