//! Which slots of a unit that suspends stay in its frame.
//!
//! Such a unit returns at each await and comes back at a resume label with
//! fresh registers. A slot needs a field of its frame only if its value or
//! its address outlives a turn; every other slot is an `alloca` of the turn,
//! which LLVM keeps in registers where it can. A slot stays
//!
//! - where some path from a resume label reads it before the path writes all
//!   of it, or
//! - where its address may be held after the instruction that names it:
//!   stored, compared, merged, or given to a callee that is not listed here
//!   (`Listed`).
//!
//! The pass reads the code that was written for the unit. Every read of a
//! slot stands there, those of the temporaries of an expression, of the ends
//! of scopes and of a stop among them, so no table of what a construct reads
//! has to agree with what its code does. An instruction that the pass does
//! not know holds the address of each slot that it names.

use super::{ControlId, HashMap};
use std::ops::Range;

/// What a unit's slots need, by their positions.
pub(super) struct Needs {
    /// The slot is a field of the frame.
    pub(super) kept: Vec<bool>,
    /// Something may read the slot before the unit's first write to it.
    pub(super) begins: Vec<bool>,
}

/// What a listed callee does with the address of a slot: it is not held
/// once the call has returned.
enum Listed {
    Reads,
    /// A result of a defined control. The callee writes all of it where it
    /// returns the alternative that has the result, and only the code of
    /// that alternative reads it.
    Writes,
}

#[derive(Clone, Copy)]
enum Access {
    Read(usize),
    Write(usize),
}

#[derive(Default)]
struct Block {
    accesses: Vec<Access>,
    next: Vec<usize>,
}

/// A set of slots.
type Slots = Vec<u64>;

fn has(set: &Slots, slot: usize) -> bool {
    set[slot / 64] >> (slot % 64) & 1 == 1
}

fn put(set: &mut Slots, slot: usize, present: bool) {
    if present {
        set[slot / 64] |= 1 << (slot % 64);
    } else {
        set[slot / 64] &= !(1 << (slot % 64));
    }
}

/// The local names in `text`, without their `%`.
fn names(text: &str) -> impl Iterator<Item = &str> {
    text.split('%').skip(1).map(name_at)
}

/// The name that `text` begins with.
fn name_at(text: &str) -> &str {
    let end = text
        .find(|c: char| !(c.is_ascii_alphanumeric() || matches!(c, '_' | '.' | '$')))
        .unwrap_or(text.len());
    &text[..end]
}

/// The operands of a call or of an instruction, which commas separate
/// outside brackets.
fn operands(text: &str) -> Vec<&str> {
    let mut parts = Vec::new();
    let (mut depth, mut from) = (0_usize, 0);
    for (at, c) in text.char_indices() {
        match c {
            '(' | '[' | '{' | '<' => depth += 1,
            ')' | ']' | '}' | '>' => depth = depth.saturating_sub(1),
            ',' if depth == 0 => {
                parts.push(text[from..at].trim());
                from = at + 1;
            }
            _ => {}
        }
    }
    if !text[from..].trim().is_empty() {
        parts.push(text[from..].trim());
    }
    parts
}

/// The name that the operand `ptr %name` gives.
fn pointer(operand: &str) -> Option<&str> {
    operand.strip_prefix("ptr %")
}

struct Pass<'a> {
    results: &'a dyn Fn(ControlId) -> Range<usize>,
    slots: &'a [(String, String)],
    /// The slots, and the registers that hold an address within one.
    within: HashMap<&'a str, usize>,
    held: Vec<bool>,
}

impl<'a> Pass<'a> {
    /// The slot whose own address `name` is, not that of a part.
    fn whole(&self, name: &str) -> Option<usize> {
        let slot = *self.within.get(name)?;
        (self.slots[slot].0[1..] == *name).then_some(slot)
    }

    fn hold(&mut self, text: &str) {
        for name in names(text) {
            if let Some(&slot) = self.within.get(name) {
                self.held[slot] = true;
            }
        }
    }

    /// The registers that hold an address within a slot, by
    /// `getelementptr`, in whatever order the blocks were written.
    fn derive(&mut self, code: &'a str) {
        loop {
            let before = self.within.len();
            for line in code.lines() {
                let Some((name, base)) = element_of(line) else {
                    continue;
                };
                if let Some(&slot) = self.within.get(base) {
                    self.within.insert(name, slot);
                }
            }
            if self.within.len() == before {
                return;
            }
        }
    }

    fn listed(&self, callee: &str, position: usize) -> Option<Listed> {
        let numbered = |prefix: &str| {
            callee
                .strip_prefix(prefix)
                .and_then(|number| number.parse::<usize>().ok())
        };
        if let Some(control) = numbered("vn2_ctrl_") {
            return (self.results)(control)
                .contains(&position)
                .then_some(Listed::Writes);
        }
        // The values of a type and the inputs of an awaited callee, which is
        // given their address anew in each of its turns.
        let reads = numbered("vn2_drop_").is_some()
            || numbered("vn2_release_").is_some()
            || numbered("vn2_nested_").is_some()
            || numbered("vn2_nested_boundary_").is_some()
            || numbered("vn2_resume_").is_some();
        (reads && position == 0).then_some(Listed::Reads)
    }

    fn call(&mut self, line: &str, accesses: &mut Vec<Access>) -> bool {
        let Some((before, rest)) = line
            .contains("call ")
            .then(|| line.split_once('@'))
            .flatten()
        else {
            return false;
        };
        let Some((callee, arguments)) =
            rest.strip_suffix(')').and_then(|rest| rest.split_once('('))
        else {
            return false;
        };
        // A call through a register has its first `@` among its arguments.
        if callee != name_at(callee) || names(before).any(|name| self.within.contains_key(name)) {
            return false;
        }
        for (position, argument) in operands(arguments).into_iter().enumerate() {
            let slot = pointer(argument).and_then(|name| self.within.get(name).copied());
            match (slot, self.listed(callee, position)) {
                (Some(slot), Some(Listed::Reads)) => accesses.push(Access::Read(slot)),
                (Some(slot), Some(Listed::Writes)) => {
                    if pointer(argument)
                        .and_then(|name| self.whole(name))
                        .is_some()
                    {
                        accesses.push(Access::Write(slot));
                    }
                }
                _ => self.hold(argument),
            }
        }
        true
    }

    fn line(&mut self, line: &str, accesses: &mut Vec<Access>) {
        if !names(line).any(|name| self.within.contains_key(name)) {
            return;
        }
        if element_of(line).is_some_and(|(_, base)| self.within.contains_key(base)) {
            // An index that is an address would be another use; there is none
            // of the type `ptr`.
            return;
        }
        if let Some((_, load)) = line.split_once(" = load ")
            && let [_, from, ..] = operands(load).as_slice()
            && let Some(&slot) = pointer(from).and_then(|name| self.within.get(name))
        {
            accesses.push(Access::Read(slot));
            return;
        }
        if let Some(store) = line.strip_prefix("store ")
            && let [value, to, ..] = operands(store).as_slice()
            && let Some(name) = pointer(to)
        {
            self.hold(value);
            if let Some(slot) = self.whole(name) {
                // A write of another type than the slot's is one of a part.
                if value
                    .strip_prefix(self.slots[slot].1.as_str())
                    .is_some_and(|rest| rest.starts_with(' '))
                {
                    accesses.push(Access::Write(slot));
                }
            }
            return;
        }
        if !self.call(line, accesses) {
            self.hold(line);
        }
    }
}

/// `%name = getelementptr T, ptr %base, …`: the name and the base, where no
/// other operand is an address.
fn element_of(line: &str) -> Option<(&str, &str)> {
    let (name, rest) = line
        .trim_start()
        .strip_prefix('%')?
        .split_once(" = getelementptr ")?;
    let parts = operands(rest);
    let base = pointer(parts.get(1)?)?;
    parts[2..]
        .iter()
        .all(|index| !index.starts_with("ptr "))
        .then_some((name, base))
}

/// What the slots of a unit with the resume labels `points` need. Its first
/// turn begins with `code`, and its body at the label `body`. The arguments
/// of a defined control at the positions `results` are the addresses of its
/// results, that of the message of a fault among them.
pub(super) fn needs(
    slots: &[(String, String)],
    code: &str,
    points: &[String],
    body: &str,
    results: &dyn Fn(ControlId) -> Range<usize>,
) -> Needs {
    let mut pass = Pass {
        results,
        slots,
        within: slots
            .iter()
            .enumerate()
            .map(|(slot, (name, _))| (&name[1..], slot))
            .collect(),
        held: vec![false; slots.len()],
    };
    pass.derive(code);

    let mut numbers: HashMap<&str, usize> = HashMap::new();
    for line in code.lines() {
        if let Some(label) = label_of(line) {
            let number = numbers.len() + 1;
            numbers.insert(label, number);
        }
    }
    let mut blocks: Vec<Block> = Vec::new();
    blocks.resize_with(numbers.len() + 1, Block::default);
    let mut at = 0;
    let mut state = None;
    for line in code.lines() {
        if let Some(label) = label_of(line) {
            at = numbers[label];
            state = None;
            continue;
        }
        let line = line.trim();
        // A turn that ends goes on at the label whose number it has left in
        // the frame, or at the one where it began, which may be any.
        if let Some(store) = line.strip_prefix("store i32 ")
            && let Some(number) = store.strip_suffix(", ptr %member_state")
        {
            state = number.parse::<usize>().ok();
        }
        if line == "ret i32 -3" {
            let next = match state {
                Some(number) => &points[number - 1..number],
                None => points,
            };
            for point in next {
                blocks[at].next.push(numbers[point.as_str()]);
            }
        }
        let mut accesses = std::mem::take(&mut blocks[at].accesses);
        pass.line(line, &mut accesses);
        blocks[at].accesses = accesses;
        for target in line.split("label %").skip(1) {
            blocks[at].next.push(numbers[name_at(target)]);
        }
    }

    let words = slots.len().div_ceil(64);
    let mut live: Vec<Slots> = vec![vec![0; words]; blocks.len()];
    let mut changed = true;
    while changed {
        changed = false;
        for number in (0..blocks.len()).rev() {
            let mut set = vec![0; words];
            for &next in &blocks[number].next {
                for (word, more) in set.iter_mut().zip(&live[next]) {
                    *word |= more;
                }
            }
            for access in blocks[number].accesses.iter().rev() {
                match *access {
                    Access::Read(slot) => put(&mut set, slot, true),
                    Access::Write(slot) => put(&mut set, slot, false),
                }
            }
            if set != live[number] {
                live[number] = set;
                changed = true;
            }
        }
    }

    let resumed = |slot: usize| {
        points
            .iter()
            .any(|point| has(&live[numbers[point.as_str()]], slot))
    };
    Needs {
        kept: (0..slots.len())
            .map(|slot| pass.held[slot] || resumed(slot))
            .collect(),
        begins: (0..slots.len())
            .map(|slot| pass.held[slot] || has(&live[numbers[body]], slot))
            .collect(),
    }
}

fn label_of(line: &str) -> Option<&str> {
    line.strip_suffix(':')
        .filter(|label| !label.starts_with([' ', ';']))
}

/// The fields of a frame in the order in which they leave the least room
/// between them: those that LLVM aligns to a word first.
pub(super) fn order(slots: &mut [&(String, String)]) {
    slots.sort_by_key(|(_, ty)| match ty.as_str() {
        "i1" | "i8" => 3,
        "i16" => 2,
        "i32" | "float" => 1,
        ty if ty.starts_with('[') && ty.ends_with("x i8]") => 3,
        _ => 0,
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The slots that are kept and those that something may read before
    /// their first write, among `%a` to `%d` of the type `i64` and `%s` of
    /// the type `%pair`. The body begins at `body`, and the resume labels are
    /// `on_1` and `on_2`. Control 7 takes one argument and gives two results.
    fn of(code: &str) -> (String, String) {
        let mut slots: Vec<(String, String)> = ["%a", "%b", "%c", "%d"]
            .iter()
            .map(|name| (name.to_string(), "i64".to_string()))
            .collect();
        slots.push(("%s".into(), "%pair".into()));
        let points = ["on_1".to_string(), "on_2".to_string()];
        let needs = needs(&slots, code, &points, "body", &|control| {
            assert_eq!(control, 7);
            1..3
        });
        let named = |set: &[bool]| {
            slots
                .iter()
                .zip(set)
                .filter(|(_, needed)| **needed)
                .map(|((name, _), _)| &name[1..])
                .collect()
        };
        (named(&needs.kept), named(&needs.begins))
    }

    /// `first` runs in the first turn, `second` in the next one, and the last
    /// turn does nothing.
    fn turns(first: &str, second: &str) -> (String, String) {
        of(&format!(
            "  br label %body\nbody:\n{first}  store i32 1, ptr %member_state\n  ret i32 -3\non_1:\n{second}  store i32 2, ptr %member_state\n  ret i32 -3\non_2:\n  ret i32 0\n"
        ))
    }

    #[test]
    fn a_value_is_kept_where_a_later_turn_reads_it() {
        let write = "  store i64 %x, ptr %a\n  store i64 %x, ptr %b\n  store i64 %x, ptr %c\n";
        let read = "  %r = load i64, ptr %a\n  store i64 %r, ptr %b\n  %q = load i64, ptr %b\n";
        // The next turn writes `b` before it reads it, and nothing reads `c`.
        assert_eq!(turns(write, read), ("a".into(), String::new()));
        // A read of the first turn asks nothing of a frame.
        assert_eq!(turns(&format!("{write}{read}"), "").0, "");
    }

    #[test]
    fn a_value_that_one_path_reads_is_kept() {
        let code = "  %z = load i1, ptr %x\n  br i1 %z, label %one, label %two\none:\n  store i64 0, ptr %a\n  br label %two\ntwo:\n  %r = load i64, ptr %a\n";
        assert_eq!(turns("  store i64 1, ptr %a\n", code).0, "a");
        // A switch names its targets on one line.
        let code = "  switch i32 %z, label %two [ i32 0, label %one ]\none:\n  %r = load i64, ptr %b\n  br label %two\ntwo:\n";
        assert_eq!(turns("  store i64 1, ptr %b\n", code).0, "b");
    }

    #[test]
    fn a_value_is_kept_around_a_loop_that_suspends() {
        // The second turn goes back to the first one's block, which reads `a`
        // and writes `b` first.
        let code = "  br label %body\nbody:\n  br label %again\nagain:\n  %r = load i64, ptr %a\n  store i64 %r, ptr %b\n  %q = load i64, ptr %b\n  store i32 1, ptr %member_state\n  ret i32 -3\non_1:\n  br label %again\non_2:\n  ret i32 0\n";
        assert_eq!(of(code), ("a".into(), "a".into()));
    }

    #[test]
    fn a_slot_whose_address_is_held_is_kept() {
        for hold in [
            "  store ptr %a, ptr %x\n",
            "  %p = getelementptr i64, ptr %a, i64 0\n  store ptr %p, ptr %x\n",
            "  %p = phi ptr [ %a, %body ], [ %x, %body ]\n",
            "  %p = select i1 %x, ptr %a, ptr %x\n",
            "  %p = ptrtoint ptr %a to i64\n",
            "  %p = insertvalue { ptr, i64 } poison, ptr %a, 0\n",
            "  call void @vn2_start_read(ptr %a)\n",
            "  %p = call fastcc i32 @vn2_ctrl_7(ptr %a, ptr %b, ptr %c)\n",
            "  call void %x(ptr %a, ptr @given)\n",
            "  call void %x(ptr %a, ptr @given, i64 ptrtoint (ptr null to i64))\n",
            "  call void %x(ptr @given, ptr %a, i64 ptrtoint (ptr null to i64))\n",
            "  call fastcc void @vn2_drop_3(ptr %x, ptr %a)\n",
        ] {
            assert_eq!(turns(hold, ""), ("a".into(), "a".into()), "{hold}");
        }
        // An address within a slot, and one within that, where the block that
        // makes each is written after the one that uses it.
        let code = "  br label %body\nbody:\n  br label %makes\nholds:\n  store ptr %q, ptr %x\n  ret i32 0\ninner:\n  %q = getelementptr i64, ptr %p, i64 0\n  br label %holds\nmakes:\n  %p = getelementptr i64, ptr %a, i64 0\n  br label %inner\non_1:\n  ret i32 0\non_2:\n  ret i32 0\n";
        assert_eq!(of(code).0, "a");
    }

    #[test]
    fn a_listed_callee_does_not_hold_a_slot() {
        let call = "  %t = call fastcc i32 @vn2_ctrl_7(i64 %x, ptr %a, ptr %b)\n  %r = load i64, ptr %a\n  call fastcc void @vn2_drop_3(ptr %b)\n  call fastcc void @vn2_release_3(ptr %c)\n";
        assert_eq!(turns(call, ""), (String::new(), "c".into()));
        // It writes its results, and a destruction reads.
        assert_eq!(turns("", call), ("c".into(), "c".into()));
        assert_eq!(
            turns("", "  %t = call fastcc i32 @vn2_nested_9(ptr %d, ptr %x)\n").0,
            "d"
        );
    }

    #[test]
    fn a_write_of_a_part_does_not_end_a_value() {
        let part = "  %p = getelementptr %pair, ptr %s, i32 0, i32 0\n  store i64 1, ptr %p\n";
        let read = "  %r = load %pair, ptr %s\n";
        assert_eq!(turns("", &format!("{part}{read}")).0, "s");
        assert_eq!(turns("", &format!("  store i64 1, ptr %s\n{read}")).0, "s");
        assert_eq!(
            turns("", &format!("  store %pair %x, ptr %s\n{part}{read}")).0,
            ""
        );
        // Nor does a result that is written to a part.
        let result = "  %p = getelementptr %pair, ptr %s, i32 0, i32 0\n  %t = call fastcc i32 @vn2_ctrl_7(i64 %x, ptr %p, ptr %b)\n";
        assert_eq!(turns("", &format!("{result}{read}")).0, "s");
    }

    #[test]
    fn a_first_write_counts_for_the_turns_after_it() {
        // Only the second turn reads what comes before the body.
        let (kept, begins) = turns("", "  %r = load i64, ptr %a\n");
        assert_eq!((kept.as_str(), begins.as_str()), ("a", "a"));
        // The label that a turn leaves in the frame is the one that goes on:
        // the first turn cannot be followed by the third.
        let code = "  br label %body\nbody:\n  store i32 1, ptr %member_state\n  ret i32 -3\non_1:\n  store i64 0, ptr %a\n  store i32 2, ptr %member_state\n  ret i32 -3\non_2:\n  %r = load i64, ptr %a\n  ret i32 0\n";
        assert_eq!(of(code), ("a".into(), String::new()));
        // A turn that ends without a new label may go on at any.
        let code = code.replacen("  store i32 1, ptr %member_state\n", "", 1);
        assert_eq!(of(&code), ("a".into(), "a".into()));
    }

    #[test]
    fn the_fields_of_words_come_first() {
        let slots: Vec<(String, String)> = [
            "i1",
            "ptr",
            "i32",
            "[20 x i8]",
            "i16",
            "%pair",
            "float",
            "[2 x ptr]",
            "i8",
        ]
        .iter()
        .map(|ty| (String::new(), ty.to_string()))
        .collect();
        let mut ordered: Vec<_> = slots.iter().collect();
        order(&mut ordered);
        let types: Vec<&str> = ordered.iter().map(|(_, ty)| ty.as_str()).collect();
        assert_eq!(
            types,
            [
                "ptr",
                "%pair",
                "[2 x ptr]",
                "i32",
                "float",
                "i16",
                "i1",
                "[20 x i8]",
                "i8"
            ]
        );
    }
}
