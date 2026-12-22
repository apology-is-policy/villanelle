//! Where a loop begins in the machine code (review finding RB37).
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

use std::collections::{BTreeMap, HashMap};
use std::fmt::Write;

const ALIGNMENT: u32 = 32;

struct Block<'a> {
    label: &'a str,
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

/// The blocks of the function whose body is `lines[first..end]`.
fn blocks<'a>(lines: &[&'a str], first: usize, end: usize) -> Vec<Block<'a>> {
    let mut blocks = Vec::new();
    let mut label = "";
    let mut at = first;
    while at < end {
        let line = lines[at];
        let code = line.trim_start();
        if code.len() == line.len()
            && let Some((name, _)) = line.split_once(':')
            && name.chars().all(of_label)
        {
            label = name;
        } else if code.starts_with("br ") || code.starts_with("switch ") {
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
    let known: HashMap<&str, usize> = blocks
        .iter()
        .enumerate()
        .map(|(index, block)| (block.label, index))
        .collect();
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
        // A block that ends the function branches nowhere and is not listed.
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
