//! What a loop of a module asks of LLVM.
//!
//! # What leaves a loop (review finding RB38)
//!
//! A path that leaves a loop often computes addresses from the place where the
//! loop stopped: a merge walks to the end of a run, and then reads and writes
//! from there. LLVM's loop strength reduction sees those computations and
//! gives the loop a running value for each of them. A scan of two loads and
//! two comparisons then took 15 instructions a round, where it needs 6. So a
//! path that leaves a loop takes the loop's own integers of an address's
//! width through [`HIDDEN`], an empty piece of assembly that gives back what
//! it was given: LLVM keeps the value and no longer knows that it is one of
//! the loop's. No instruction comes of it, and where the path does not use
//! the value LLVM takes it away.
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

/// The module `ir` whose loops keep to themselves the values that they stop at.
/// A loop's own are the integers of `bits` bits that its closing branches
/// write, and a path leaves it at a block that only its blocks lead to.
pub(super) fn hidden(ir: &str, bits: u32) -> String {
    let lines: Vec<&str> = ir.lines().collect();
    // The slots to hide before the line that has the key as its number.
    let mut leaving: BTreeMap<usize, BTreeSet<&str>> = BTreeMap::new();
    for (first, end) in functions(&lines) {
        let blocks = blocks(&lines, first, end);
        let known = by_label(&blocks);
        // The blocks that lead to each block, of those that the entry leads to.
        let mut before = vec![Vec::new(); blocks.len()];
        let mut met = BTreeSet::from([0]);
        let mut next = vec![0];
        while let Some(index) = next.pop() {
            for &target in blocks[index].targets.iter().filter_map(|t| known.get(t)) {
                before[target].push(index);
                if met.insert(target) {
                    next.push(target);
                }
            }
        }
        let place = format!(" = alloca i{bits}");
        let slots: BTreeSet<&str> = lines[first..end]
            .iter()
            .filter_map(|line| line.trim_start().strip_suffix(&place))
            .filter(|name| name.starts_with("%slot_"))
            .collect();
        let mut loops: BTreeMap<usize, Vec<usize>> = BTreeMap::new();
        for (line, head) in branches_back(&blocks) {
            let closing = blocks.iter().position(|block| block.end == line);
            loops.entry(head).or_default().extend(closing);
        }
        for (head, closing) in loops {
            let written = format!("store i{bits} ");
            let own: BTreeSet<&str> = closing
                .iter()
                .flat_map(|block| &lines[blocks[*block].start..blocks[*block].end])
                .filter_map(|line| line.trim_start().strip_prefix(&written))
                .filter_map(|store| store.split_once(", ptr "))
                .filter_map(|(_, slot)| slots.get(slot).copied())
                .collect();
            let inside = within(&before, head, &closing);
            for (index, block) in blocks.iter().enumerate() {
                let leaves = !inside.contains(&index)
                    && !before[index].is_empty()
                    && before[index].iter().all(|from| inside.contains(from));
                if leaves && !own.is_empty() {
                    let mut at = block.start;
                    while lines[at].contains(" = phi ") {
                        at += 1;
                    }
                    leaving.entry(at).or_default().extend(&own);
                }
            }
        }
    }
    let mut out = String::with_capacity(ir.len() + 160 * leaving.len());
    let mut made = 0;
    for (at, line) in lines.iter().enumerate() {
        for slot in leaving.get(&at).into_iter().flatten() {
            let _ = writeln!(out, "  %stop{made}.is = load i{bits}, ptr {slot}");
            let _ = writeln!(
                out,
                "  %stop{made} = call i{bits} {HIDDEN}(i{bits} %stop{made}.is) nounwind willreturn readnone"
            );
            let _ = writeln!(out, "  store i{bits} %stop{made}, ptr {slot}");
            made += 1;
        }
        out.push_str(line);
        out.push('\n');
    }
    out
}

/// The blocks of a loop: its head, and those that lead to one of its closing
/// branches without passing the head.
fn within(before: &[Vec<usize>], head: usize, closing: &[usize]) -> BTreeSet<usize> {
    let mut inside = BTreeSet::from([head]);
    let mut next = closing.to_vec();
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
    numbered.map(|(index, block)| (block.label, index)).collect()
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
