//! Exchanges and block moves in generated programs of slice 5: `Δ swap(&~v,
//! i, j) ▸ swapped │ out_of_bounds` and `Δ slide(&~v, i, j) ▸ moved │
//! out_of_bounds` (section 6.6 of the core).
//!
//! The step takes a vector that may be written, a name, a field or what is
//! behind an exclusive borrow, or binds a copy of one that may only be read,
//! `~c := clone(p)`, and moves its elements one to three times. A vector
//! that a run was given may be longer than one that the program built, so
//! one that is not known to hold fewer than two elements is taken where
//! there is one.
//!
//! An index is a small literal, a part of the length, `len(v) / 2` or
//! `len(v) - n` where that is proved to be a position, or an integer drawn
//! as any other, which seldom lies within the vector. The two are drawn
//! alone, so they are equal at times, where the operation hits and changes
//! nothing. On a hit both indices are below the length, on a miss one is
//! not, and the length is as it was on both.
//!
//! What the moves leave shows where the vector is behind a parameter of the
//! entry, whose place the harness reads after the run (section 6.11 of the
//! core), and where it reaches an exit or a host. The step gives a copy to an
//! extern control with an effect that takes a borrow of its type, where there
//! is one (`Generator::show`).
//!
//! The step is written in one program of slice 5 in four (`Generator.moves`),
//! before two of three statements of phase 5 there, so that no other form is
//! written less for it. Every choice of it but the integers drawn as any
//! other comes from a random source of its own, `Generator.turns`, so a
//! program in which it is not written is the program it was before the step
//! was written.

use super::data::{Kind, Spot, arm};
use super::{
    Binary, Command, Expr, Generator, IntType, Know, MAX_HISTORIES, POS, Range, Selector, Type,
    below, bin, int,
};
use crate::typed::BorrowMode;

/// The literal indices: within most vectors of a run, and past the end of
/// some.
const INDICES: [i128; 8] = [0, 0, 1, 1, 2, 2, 3, 5];

impl Generator<'_> {
    /// One to three exchanges or block moves in one vector; `false`, with
    /// nothing written, where no vector is in scope.
    pub(super) fn move_elements(&mut self, selector: &Selector, running: &[usize]) -> bool {
        let ctx = self.ctx(running);
        let written = self.vectors(&ctx.env);
        let read: Vec<Spot> = self
            .places(&ctx.env, &|ty| matches!(ty, Type::Vector(_)))
            .into_iter()
            .filter(|spot| self.types.kind(&spot.ty) != Kind::Must)
            .collect();
        let copies = !read.is_empty() && (written.is_empty() || self.turns.chance(1, 3));
        let spots = if copies { read } else { written };
        if spots.is_empty() {
            return false;
        }
        let long: Vec<Spot> = spots
            .iter()
            .filter(|spot| spot.length(&ctx.env).hi > 1)
            .cloned()
            .collect();
        let source = self
            .turns
            .pick(if long.is_empty() { &spots } else { &long })
            .clone();
        let target = if copies {
            self.copy_of(selector, running, &source)
        } else {
            source
        };
        for _ in 0..1 + self.turns.below(3) {
            let running = self.running(selector);
            let live = self.scope().live.len();
            if running.is_empty() || live >= MAX_HISTORIES && running.len() > 2 {
                break;
            }
            self.move_op(selector, &running, &target);
        }
        if let (true, Expr::Name(copy)) = (copies, &target.expr) {
            self.show(selector, copy, &target.ty);
        }
        true
    }

    /// `~c := clone(p)` of the place `p`.
    fn copy_of(&mut self, selector: &Selector, running: &[usize], source: &Spot) -> Spot {
        let env = self.ctx(running).env;
        let know = self
            .lib()
            .place(&source.expr, &env, false)
            .map_or_else(|| self.types.top(&source.ty), |(_, know)| know);
        let copy = self.fresh("v");
        self.push(
            selector,
            Command::Bind {
                mutable: true,
                name: copy.clone(),
                ty: Some(source.ty.clone()),
                value: Expr::Clone(Box::new(source.expr.clone())),
            },
        );
        let slot = self.slot(&source.ty, true, know);
        self.bind_name(running, &copy, &slot);
        Spot::name(&copy, &source.ty, true)
    }

    /// `Δ swap(&~v, i, j)` or `Δ slide(&~v, i, j)`.
    fn move_op(&mut self, selector: &Selector, running: &[usize], spot: &Spot) {
        let ctx = self.ctx(running);
        let (first, from) = self.index_in(&ctx.env, spot);
        let (second, to) = self.index_in(&ctx.env, spot);
        let (operation, hit) = if self.turns.chance(1, 2) {
            ("swap", "swapped")
        } else {
            ("slide", "moved")
        };
        let lent = Expr::Borrow(BorrowMode::Exclusive, Box::new(spot.expr.clone()));
        let arms = vec![arm(hit, &[]), arm("out_of_bounds", &[])];
        let site = self.operation(selector, operation, vec![lent, first, second], arms);
        self.written_through(running, &spot.root);
        let (least, most) = (from.lo.max(to.lo), from.hi.max(to.hi));
        let outcomes = running
            .iter()
            .map(|&index| {
                let env = &self.scope().live[index].env;
                let length = spot.length(env);
                // `i < len(v) ∧ j < len(v)`.
                let hit_env = (least < length.hi).then(|| {
                    let mut env = env.clone();
                    let holds = Range::new(length.lo.max(least + 1), length.hi);
                    spot.set(&mut env, Know::Sized(holds));
                    env
                });
                // `len(v) ≤ i ∨ len(v) ≤ j`.
                let miss_env = (length.lo <= most).then(|| {
                    let mut env = env.clone();
                    let holds = Range::new(length.lo, length.hi.min(most));
                    spot.set(&mut env, Know::Sized(holds));
                    env
                });
                vec![hit_env, miss_env]
            })
            .collect();
        self.split(selector, running, &site, &[hit, "out_of_bounds"], outcomes);
    }

    /// An index for the vector `spot`, with the interval of its value.
    fn index_in(&mut self, env: &super::Env, spot: &Spot) -> (Expr, Range) {
        let any = Range::new(0, POS);
        let length = spot.length(env);
        let len = || Expr::Len(Box::new(spot.expr.clone()));
        match self.turns.below(8) {
            0 => (bin(Binary::Divide, len(), int(2)), any),
            1 | 2 if length.lo >= 1 => {
                let back = 1 + self.turns.below(length.lo.min(3) as u64) as i128;
                let last = below(length.hi);
                (bin(Binary::Subtract, len(), int(back)), Range::new(0, last))
            }
            3 => {
                let (expr, val) = self.gen_int(env, IntType::Usize, 1);
                (expr, val.flow.meet(any))
            }
            _ => {
                let at = *self.turns.pick(&INDICES);
                (int(at), Range::point(at))
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::super::{Env, Path, Scope, and_selector, data_generator, name};
    use super::*;
    use crate::syntax::{Alternative, Control, Declaration, Parameter, Program, Statement};
    use crate::{check, rng::Rng, script};
    use std::collections::BTreeMap;

    const VECTORS: [&[i128]; 5] = [&[], &[7], &[7, 8], &[4, 5, 6], &[1, 2, 3, 4, 5, 6, 7]];

    fn numbers() -> Type {
        Type::Vector(Box::new(Type::Int(IntType::U16)))
    }

    /// The value of an index of a step where the vectors are `held`, on a
    /// 64-bit target.
    fn value(expr: &Expr, held: &BTreeMap<String, Vec<i128>>) -> i128 {
        match expr {
            Expr::Integer(value) => value.to_i128().unwrap(),
            Expr::Len(place) => held[&place.to_string()].len() as i128,
            Expr::Field(ty, end) if ty.to_string() == "usize" => match end.as_str() {
                "min" => 0,
                _ => u64::MAX.into(),
            },
            Expr::Binary(operator, left, right) => {
                let (left, right) = (value(left, held), value(right, held));
                match operator {
                    Binary::Add => left + right,
                    Binary::Subtract => left - right,
                    Binary::Multiply => left * right,
                    Binary::Divide => left / right,
                    Binary::Remainder => left % right,
                    other => panic!("no index of this test is written with {other:?}"),
                }
            }
            other => panic!("no index of this test is {other}"),
        }
    }

    /// A step for a borrow `xs` of a vector as a control `sample`, whose
    /// every history exits with an alternative of its own and the vector
    /// that was moved, and its runs with the ends that the vectors of the
    /// Rust library give; and what the runs did.
    fn sampled(seed: u64, mode: BorrowMode, seen: &mut BTreeMap<String, usize>) -> (String, usize) {
        let ty = Type::Ref(mode, Box::new(numbers()));
        let mut rng = Rng::new(seed);
        let mut generator = data_generator(&mut rng, true, true, true);
        // Of the forms of phase 5 an index drawn as any other has none.
        generator.numbers = false;
        generator.conditionals = false;
        generator.selects = false;
        generator.scopes.push(Scope {
            sites: Vec::new(),
            live: vec![Path {
                atoms: Vec::new(),
                env: Env::new(),
            }],
            statements: Vec::new(),
            looping: None,
            work: None,
            outer_atoms: Vec::new(),
        });
        let slot = generator.slot(&ty, false, Know::Sized(Range::new(0, POS)));
        generator.bind_name(&[0], "xs", &slot);
        assert!(generator.move_elements(&Selector::Top, &[0]));

        let scope = generator.scope();
        let steps = &scope.statements;
        let copy = match &steps[0].command {
            Command::Bind {
                name: copy, value, ..
            } => {
                assert_eq!(value.to_string(), "clone(xs)");
                Some(copy.clone())
            }
            _ => None,
        };
        let moved = copy.clone().unwrap_or("xs".to_string());
        *seen.entry(format!("copy {}", copy.is_some())).or_default() += 1;
        let mut body = steps.clone();
        let mut contract = Vec::new();
        for (which, path) in scope.live.iter().enumerate() {
            let mut selector = Selector::Top;
            for &(site, alternative) in &path.atoms {
                let info = &scope.sites[site];
                let atom =
                    Selector::Atom(info.name.clone(), info.alternatives[alternative].clone());
                selector = and_selector(&selector, atom);
            }
            contract.push(Alternative {
                name: format!("e{which}"),
                fields: vec![Parameter {
                    name: "left".to_string(),
                    ty: numbers(),
                    origins: Vec::new(),
                }],
                condition: None,
            });
            body.push(Statement {
                selector,
                command: Command::Exit {
                    alternative: format!("e{which}"),
                    payload: vec![Expr::Clone(Box::new(name(&moved)))],
                },
                line: 1,
            });
        }
        let control = Control {
            name: "sample".to_string(),
            public: false,
            external: false,
            is_async: false,
            contingent: false,
            faults: false,
            parameters: vec![Parameter {
                name: "xs".to_string(),
                ty: ty.clone(),
                origins: Vec::new(),
            }],
            precondition: None,
            contract,
            uses: Vec::new(),
            body,
            line: 1,
        };
        let mut source = Program {
            declarations: vec![Declaration::Control(control)],
        }
        .print();
        for given in VECTORS {
            let mut held = BTreeMap::from([("xs".to_string(), given.to_vec())]);
            if let Some(copy) = &copy {
                held.insert(copy.clone(), given.to_vec());
            }
            let mut taken: BTreeMap<&str, &str> = BTreeMap::new();
            for step in steps {
                let Command::Decide {
                    site,
                    operation,
                    arguments,
                    arms,
                    ..
                } = &step.command
                else {
                    continue;
                };
                let [lent, from, to] = arguments.as_slice() else {
                    panic!("{operation} takes three operands")
                };
                assert_eq!(lent.to_string(), format!("&~{moved}"));
                let (from, to) = (value(from, &held), value(to, &held));
                let row = held.get_mut(&moved).unwrap();
                let hit = from.max(to) < row.len() as i128;
                if hit {
                    let (from, to) = (from as usize, to as usize);
                    match operation.as_str() {
                        "swap" => row.swap(from, to),
                        "slide" => {
                            let element = row.remove(from);
                            row.insert(to, element);
                        }
                        other => panic!("no step writes {other}"),
                    }
                }
                let place = match (hit, from.cmp(&to)) {
                    (false, _) => "miss",
                    (true, order) => ["up", "stay", "down"][(order as i8 + 1) as usize],
                };
                *seen.entry(format!("{operation} {place}")).or_default() += 1;
                taken.insert(site, &arms[usize::from(!hit)].alternative);
            }
            let mut ends = scope.live.iter().enumerate().filter(|(_, path)| {
                path.atoms.iter().all(|&(site, alternative)| {
                    let info = &scope.sites[site];
                    taken[info.name.as_str()] == info.alternatives[alternative]
                })
            });
            let (which, path) = ends.next().expect("a history for the run");
            assert!(ends.next().is_none(), "two histories for one run");
            let known = Spot::name(&moved, &numbers(), true).length(&path.env);
            let length = given.len() as i128;
            assert!(
                known.lo <= length && length <= known.hi,
                "{length} is not in {}..={}\n{source}",
                known.lo,
                known.hi
            );
            source.push_str(&format!(
                "//! run sample({given:?}) => done e{which} {{{:?}}}{}\n",
                held[&moved],
                match mode {
                    BorrowMode::Exclusive => format!(" leaves ({:?})", held["xs"]),
                    BorrowMode::Shared => String::new(),
                }
            ));
        }
        (source, VECTORS.len())
    }

    /// Each drawn step, on a vector behind an exclusive borrow and on a copy
    /// of one behind a shared borrow, is accepted by the checker, and its
    /// runs in both semantics leave what the vectors of the Rust library
    /// have after the same moves. What the generator knows of the length
    /// holds on the history of each run.
    #[test]
    fn moves_leave_what_the_rust_library_leaves() {
        let mut seen = BTreeMap::new();
        for seed in 1..=192 {
            for mode in [BorrowMode::Shared, BorrowMode::Exclusive] {
                let (source, runs) = sampled(seed, mode, &mut seen);
                let program =
                    crate::load(&source).unwrap_or_else(|error| panic!("{error}\n{source}"));
                check::check(&program).unwrap_or_else(|error| panic!("{error}\n{source}"));
                let report = script::check(&source);
                assert!(
                    report.failures.is_empty(),
                    "{:?}\n{source}",
                    report.failures
                );
                assert_eq!((report.runs, report.compared), (runs, runs), "{source}");
            }
        }
        for reached in [
            "copy false",
            "copy true",
            "swap up",
            "swap stay",
            "swap down",
            "swap miss",
            "slide up",
            "slide stay",
            "slide down",
            "slide miss",
        ] {
            assert!(
                seen.get(reached).is_some_and(|&n| n > 10),
                "{reached}: {seen:?}"
            );
        }
    }
}
