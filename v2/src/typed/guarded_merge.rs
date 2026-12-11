//! Identity of a closed standard merge and the operations that give it its meaning.

use super::{
    BorrowMode, BuiltinOp, Command, Control, ControlId, IntType, Operation, Program, Type,
};
use std::sync::Arc;

#[derive(Clone, Debug)]
struct StandardMerge {
    merge: (ControlId, Control),
    slide: (ControlId, Control),
    compare: (ControlId, Control),
}

#[derive(Clone, Debug, Default)]
pub(crate) struct GuardedMerges(Option<Arc<[StandardMerge]>>);

impl GuardedMerges {
    pub(crate) fn from_standard(
        program: &Program,
        instances: impl Iterator<Item = [String; 3]>,
    ) -> Self {
        let saved: Vec<_> = instances
            .filter_map(|names| StandardMerge::capture(program, names))
            .collect();
        Self((!saved.is_empty()).then(|| Arc::from(saved)))
    }
}

impl Program {
    /// The concrete comparator of this instance of the standard adjacent merge,
    /// while the three closed controls still have their original signatures and bodies.
    pub fn guarded_merge_comparator(&self, merge: ControlId) -> Option<ControlId> {
        let saved = self
            .guarded_merges
            .0
            .as_ref()?
            .iter()
            .find(|saved| saved.merge.0 == merge)?;
        [&saved.merge, &saved.slide, &saved.compare]
            .into_iter()
            .all(|(id, original)| self.controls.get(*id) == Some(original))
            .then_some(saved.compare.0)
    }
}

impl StandardMerge {
    fn capture(program: &Program, [merge, slide, compare]: [String; 3]) -> Option<Self> {
        let merge_id = program.control(&merge)?;
        let slide_id = program.control(&slide)?;
        let compare_id = program.control(&compare)?;
        let merge = &program.controls[merge_id];
        let slide = &program.controls[slide_id];
        let compare = &program.controls[compare_id];
        let [values, scratch, first, middle, end, rule] = merge.parameters.as_slice() else {
            return None;
        };
        let [source, from, to] = slide.parameters.as_slice() else {
            return None;
        };
        let [receiver, left, right] = compare.parameters.as_slice() else {
            return None;
        };
        let Type::Ref(BorrowMode::Exclusive, vector) = &values.ty else {
            return None;
        };
        let Type::Vector(item) = vector.as_ref() else {
            return None;
        };
        let Type::Ref(BorrowMode::Shared, compared) = &left.ty else {
            return None;
        };
        if scratch.ty != values.ty
            || source.ty != values.ty
            || item != compared
            || right.ty != left.ty
            || rule.ty != receiver.ty
            || !matches!(rule.ty, Type::Ref(BorrowMode::Shared, _))
            || [first, middle, end, from, to]
                .iter()
                .any(|p| p.ty != Type::Int(IntType::Usize))
            || !plain_control(merge, &["merged"])
            || !plain_control(slide, &["moved"])
            || !plain_control(compare, &["before", "equal", "after"])
        {
            return None;
        }

        // A host declaration may take the place of a built-in in a linked program.
        // Confirm both comparator calls, both movement calls, and the actual indexed swaps.
        let mut comparisons = 0;
        let mut slides = 0;
        for operation in decisions(merge) {
            match operation {
                Operation::Control(id) if *id == compare_id => comparisons += 1,
                Operation::Control(id) if *id == slide_id => slides += 1,
                _ => return None,
            }
        }
        let mut swaps = 0;
        for operation in decisions(slide) {
            if !matches!(
                operation,
                Operation::Builtin {
                    op: BuiltinOp::Swap,
                    ..
                }
            ) {
                return None;
            }
            swaps += 1;
        }
        if (comparisons, slides, swaps) != (2, 2, 2) {
            return None;
        }
        Some(Self {
            merge: (merge_id, merge.clone()),
            slide: (slide_id, slide.clone()),
            compare: (compare_id, compare.clone()),
        })
    }
}

fn plain_control(control: &Control, outcomes: &[&str]) -> bool {
    control.body.is_some()
        && !control.is_async
        && !control.contingent
        && !control.faults
        && control.uses.is_empty()
        && control.contract.len() == outcomes.len()
        && control
            .contract
            .iter()
            .zip(outcomes)
            .all(|(alt, name)| alt.name == *name && alt.fields.is_empty())
}

fn decisions(control: &Control) -> impl Iterator<Item = &Operation> {
    control
        .body
        .iter()
        .flat_map(|body| &body.bodies)
        .flat_map(|body| &body.statements)
        .filter_map(|statement| match &statement.command {
            Command::Decide { op_kind, .. } => Some(op_kind),
            _ => None,
        })
}
