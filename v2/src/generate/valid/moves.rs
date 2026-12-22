//! Exchanges and block moves in generated programs of slice 5: `Δ swap(&~v,
//! i, j) ▸ swapped │ out_of_bounds` and `Δ slide(&~v, i, j) ▸ moved │
//! out_of_bounds` (section 6.6 of the core).
//!
//! The step takes a vector that may be written, a name, a field or what is
//! behind an exclusive borrow, and moves its elements one to three times. At
//! times, where every vector may only be read, it binds a copy of one, `~w :=
//! clone(p)`, and moves those of the copy. A vector that a run was given may
//! be longer than one that the program built, so one that is not known to
//! hold fewer than two elements is taken where there is one.
//!
//! An index is a small literal, half of the length, the length less one to
//! three or a name modulo the length where that is proved to be a position,
//! or a name of the type `usize`, which seldom lies within the vector. The
//! two are drawn alone, so they are equal at times, where the operation hits
//! and changes nothing. Both arms go on. After a hit the element at one of
//! the indices is read at times, which only the hit says is there.
//!
//! What the moves leave shows where the vector is behind a parameter of the
//! entry, whose place the harness reads after the run (section 6.11 of the
//! core), and where it, or what a later statement reads of it, reaches an
//! exit or a host. What is left in a copy never shows.
//!
//! One program of slice 5 in four may have moves (`Generator.moves`), each
//! before another statement. Nothing else of the program knows of them.
//! Every choice comes from a source of its own, `Generator.turns`, and every
//! name, `w1` and on, from a count of its own. The elements of a vector are
//! known by their type alone, its length stays as it is, and the step takes
//! no vector whose write would end what is known of another name. So a
//! program without its moves is the program that was written before there
//! were any, which a test below holds.

use super::data::{Kind, Spot, arm};
use super::{
    Binary, Command, Expr, Generator, IntType, Range, Selector, Type, and_selector, bin, int,
};
use crate::typed::BorrowMode;

/// The literal indices: within most vectors of a run, and past the end of
/// some.
const INDICES: [i128; 8] = [0, 0, 1, 1, 2, 2, 3, 5];

impl Generator<'_> {
    /// A name of a move.
    fn move_name(&mut self) -> String {
        self.move_names += 1;
        format!("w{}", self.move_names)
    }

    /// One to three exchanges or block moves in one vector, before one
    /// statement in three where one may be written and before one in twelve
    /// where one may only be read.
    pub(super) fn move_elements(&mut self, selector: &Selector, running: &[usize]) {
        let env = self.ctx(running).env;
        // What an exclusive borrow lends is known by its type alone after a
        // write through it ([I9]).
        let written: Vec<Spot> =
            self.vectors(&env)
                .into_iter()
                .filter(|spot| {
                    !env[&spot.root].loans.iter().any(|loan| {
                        loan.mode == BorrowMode::Exclusive && env.contains_key(&loan.root)
                    })
                })
                .collect();
        // No run shows what is left in a copy, so few are written.
        let copies = written.is_empty();
        let often = if copies { 12 } else { 3 };
        if !self.turns.chance(1, often) {
            return;
        }
        let spots = if copies {
            self.places(&env, &|ty| matches!(ty, Type::Vector(_)))
                .into_iter()
                .filter(|spot| self.types.kind(&spot.ty) != Kind::Must)
                .collect()
        } else {
            written
        };
        if spots.is_empty() {
            return;
        }
        let long: Vec<Spot> = spots
            .iter()
            .filter(|spot| spot.length(&env).hi > 1)
            .cloned()
            .collect();
        let source = self
            .turns
            .pick(if long.is_empty() { &spots } else { &long })
            .clone();
        let length = source.length(&env);
        let moved = if copies {
            let copy = self.move_name();
            self.push(
                selector,
                Command::Bind {
                    mutable: true,
                    name: copy.clone(),
                    ty: Some(source.ty.clone()),
                    value: Expr::Clone(Box::new(source.expr.clone())),
                },
            );
            Expr::Name(copy)
        } else {
            source.expr.clone()
        };
        let sizes: Vec<Expr> = self
            .places(&env, &|ty| *ty == Type::Int(IntType::Usize))
            .into_iter()
            .map(|spot| spot.expr)
            .collect();
        for _ in 0..1 + self.turns.below(3) {
            self.move_op(selector, &moved, &source.ty, length, &sizes);
        }
    }

    /// `Δ swap(&~v, i, j)` or `Δ slide(&~v, i, j)`, and at times what is at
    /// `i` or `j` after a hit.
    fn move_op(
        &mut self,
        selector: &Selector,
        moved: &Expr,
        ty: &Type,
        length: Range,
        sizes: &[Expr],
    ) {
        let first = self.index_in(moved, length, sizes);
        let second = self.index_in(moved, length, sizes);
        let (operation, hit) = if self.turns.chance(1, 2) {
            ("swap", "swapped")
        } else {
            ("slide", "moved")
        };
        let lent = Expr::Borrow(BorrowMode::Exclusive, Box::new(moved.clone()));
        let site = self.move_name();
        self.push(
            selector,
            Command::Decide {
                site: site.clone(),
                mode: super::CallMode::Sync,
                operation: operation.to_string(),
                arguments: vec![lent, first.clone(), second.clone()],
                arms: vec![arm(hit, &[]), arm("out_of_bounds", &[])],
            },
        );
        let Type::Vector(item) = ty else {
            return;
        };
        let kind = self.types.kind(item);
        if kind == Kind::Must || !self.turns.chance(1, 3) {
            return;
        }
        let at = if self.turns.chance(1, 2) {
            first
        } else {
            second
        };
        let there = Expr::Index(Box::new(moved.clone()), Box::new(at));
        let name = self.move_name();
        self.push(
            &and_selector(selector, Selector::Atom(site, hit.to_string())),
            Command::Bind {
                mutable: false,
                name,
                ty: Some((**item).clone()),
                value: match kind {
                    Kind::Copy => there,
                    _ => Expr::Clone(Box::new(there)),
                },
            },
        );
    }

    /// An index for the vector `moved` with a length of `length`.
    fn index_in(&mut self, moved: &Expr, length: Range, sizes: &[Expr]) -> Expr {
        let len = || Expr::Len(Box::new(moved.clone()));
        let some = length.lo >= 1;
        match self.turns.below(8) {
            0 => bin(Binary::Divide, len(), int(2)),
            1 if some => {
                let back = 1 + self.turns.below(length.lo.min(3) as u64) as i128;
                bin(Binary::Subtract, len(), int(back))
            }
            2 if some && !sizes.is_empty() => {
                bin(Binary::Remainder, self.turns.pick(sizes).clone(), len())
            }
            3 if !sizes.is_empty() => self.turns.pick(sizes).clone(),
            _ => int(*self.turns.pick(&INDICES)),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::super::{Env, Know, POS, Path, Scope, data_generator, name, written};
    use super::*;
    use crate::syntax::{Alternative, Control, Declaration, Parameter, Statement};
    use crate::{check, rng::Rng, script, syntax::Program};
    use std::collections::BTreeMap;

    const VECTORS: [&[i128]; 5] = [&[], &[7], &[7, 8], &[4, 5, 6], &[1, 2, 3, 4, 5, 6, 7]];

    fn numbers() -> Type {
        Type::Vector(Box::new(Type::Int(IntType::U16)))
    }

    /// The value of an index of a step where the vectors are `held` and `n`
    /// is `size`.
    fn value(expr: &Expr, held: &BTreeMap<String, Vec<i128>>, size: i128) -> i128 {
        match expr {
            Expr::Integer(value) => value.to_i128().unwrap(),
            Expr::Len(place) => held[&place.to_string()].len() as i128,
            Expr::Name(name) if name == "n" => size,
            Expr::Binary(operator, left, right) => {
                let (left, right) = (value(left, held, size), value(right, held, size));
                match operator {
                    Binary::Subtract => left - right,
                    Binary::Divide => left / right,
                    Binary::Remainder => left % right,
                    other => panic!("no index is written with {other:?}"),
                }
            }
            other => panic!("no index is {other}"),
        }
    }

    /// A step for a borrow `xs` of a vector as a control `sample`, which
    /// gives the vector that was moved, and its runs with what the vectors of
    /// the Rust library hold after the same moves; and how many they are.
    fn sampled(seed: u64, mode: BorrowMode, seen: &mut BTreeMap<String, usize>) -> (String, usize) {
        let ty = Type::Ref(mode, Box::new(numbers()));
        let least = [0, 2][(seed % 2) as usize];
        let mut rng = Rng::new(seed);
        let mut generator = data_generator(&mut rng, true, true, true);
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
        let slot = generator.slot(&ty, false, Know::Sized(Range::new(least, POS)));
        generator.bind_name(&[0], "xs", &slot);
        let usize = Type::Int(IntType::Usize);
        let slot = generator.slot(&usize, false, generator.types.top(&usize));
        generator.bind_name(&[0], "n", &slot);
        while generator.scope().statements.is_empty() {
            generator.move_elements(&Selector::Top, &[0]);
        }

        let steps = generator.scope().statements.clone();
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
        body.push(Statement {
            selector: Selector::Top,
            command: Command::Exit {
                alternative: "done".to_string(),
                payload: vec![Expr::Clone(Box::new(name(&moved)))],
            },
            line: 1,
        });
        let parameter = |name: &str, ty: Type| Parameter {
            name: name.to_string(),
            ty,
            origins: Vec::new(),
        };
        let control = Control {
            name: "sample".to_string(),
            public: false,
            external: false,
            is_async: false,
            contingent: false,
            faults: false,
            parameters: vec![parameter("xs", ty), parameter("n", usize)],
            precondition: (least > 0).then(|| {
                let length = Expr::Len(Box::new(name("xs")));
                bin(Binary::GreaterEqual, length, int(least))
            }),
            contract: vec![Alternative {
                name: "done".to_string(),
                fields: vec![parameter("left", numbers())],
                condition: None,
            }],
            uses: Vec::new(),
            body,
            line: 1,
        };
        let mut source = Program {
            declarations: vec![Declaration::Control(control)],
        }
        .print();
        let given = VECTORS.iter().filter(|row| row.len() as i128 >= least);
        let mut runs = 0;
        for (given, size) in given.zip([0, 5, 2, 4, 9]) {
            let mut held = BTreeMap::from([("xs".to_string(), given.to_vec())]);
            if let Some(copy) = &copy {
                held.insert(copy.clone(), given.to_vec());
            }
            let mut hits = BTreeMap::new();
            for step in &steps {
                let (site, operation, arguments) = match &step.command {
                    Command::Decide {
                        site,
                        operation,
                        arguments,
                        ..
                    } => (site, operation, arguments),
                    Command::Bind { name, value, .. } if Some(name) != copy.as_ref() => {
                        let Selector::Atom(site, _) = &step.selector else {
                            panic!("{value} is read whatever the operation did")
                        };
                        *seen.entry(format!("read {}", hits[site])).or_default() += 1;
                        continue;
                    }
                    _ => continue,
                };
                let [lent, from, to] = arguments.as_slice() else {
                    panic!("{operation} takes three operands")
                };
                assert_eq!(lent.to_string(), format!("&~{moved}"));
                let (from, to) = (value(from, &held, size), value(to, &held, size));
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
                hits.insert(site.clone(), hit);
            }
            source.push_str(&format!(
                "//! run sample({given:?}, {size}) => done done {{{:?}}}{}\n",
                held[&moved],
                match mode {
                    BorrowMode::Exclusive => format!(" leaves ({:?})", held["xs"]),
                    BorrowMode::Shared => String::new(),
                }
            ));
            runs += 1;
        }
        (source, runs)
    }

    /// Each drawn step, on a vector behind an exclusive borrow and on a copy
    /// of one behind a shared borrow, is accepted by the checker, and its
    /// runs in both semantics leave what the vectors of the Rust library
    /// have after the same moves.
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
            "read true",
            "read false",
        ] {
            assert!(
                seen.get(reached).is_some_and(|&n| n > 10),
                "{reached}: {seen:?}"
            );
        }
    }

    /// A program without the lines of its moves is the program that is
    /// written where there are none.
    #[test]
    fn a_program_without_its_moves_is_the_one_before_them() {
        let program = |seed: u64, moves: bool| {
            let mut rng = Rng::new(seed);
            let mut generator = data_generator(&mut rng, true, true, true);
            generator.moves &= moves;
            written(generator).print()
        };
        let of_a_move = |line: &&str| {
            let command = line.split_once(" ▷ ").map_or("", |(_, command)| command);
            let name = command.trim_start_matches('~');
            name.strip_prefix('w')
                .is_some_and(|rest| rest.starts_with(|c: char| c.is_ascii_digit()))
        };
        let mut with_moves = 0;
        for seed in 1..=600 {
            let (with, without) = (program(seed, true), program(seed, false));
            let rest: Vec<&str> = with.lines().filter(|line| !of_a_move(line)).collect();
            with_moves += usize::from(rest.len() < with.lines().count());
            assert_eq!(rest, without.lines().collect::<Vec<_>>(), "seed {seed}");
        }
        assert!(with_moves > 60, "{with_moves}");
    }
}
