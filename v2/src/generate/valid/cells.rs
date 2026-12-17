//! Cells in generated programs (`vn2 fuzz --slice 5`): the type `cell⟨τ⟩`,
//! `cell(e)`, the opening `&~open(p)` and `contents(e)` ([E-Cell],
//! [E-Open], [B6]).
//!
//! They are written in some programs of slice 5 only: `Generator.shared`
//! says which, and that choice and every choice of a step come from a
//! random source of its own, `Generator.shares`. A program without them
//! draws nothing from it, so it is the program it was before they were
//! written.
//!
//! A step is an **episode**: statements written together, whose cells and
//! openings are names that the environment of the generator never holds.
//! The environment has the loans of [L1], and neither the place `open(p)`
//! nor the three writes to the contents of cells that [L3] counts, so no
//! other step may be given a cell or an opening. What an episode gives the
//! statements that follow is a plain value read from a cell, of which the
//! generator knows what its type says and no more, as the checker does:
//! nothing is known of the contents at an opening ([I7]). The values that
//! go into a cell are literals that every integer type has and names of
//! the body, and what is computed in a cell is computed by the wrapping
//! operators, so no run of an episode is stuck.
//!
//! A program with cells declares a struct of two cells and four controls
//! (`Shared::declarations`), which an episode calls now and then: one that
//! is lent a cell and opens it, one that is lent the struct and opens both
//! of its cells at once, one that is given a cell and gives one back, and
//! one that appends through the opening of a cell of a vector. The
//! harness runs each of them on its own too, with cells that it draws,
//! and a run shows nothing of what it leaves behind a borrow: so each
//! control gives back what it wrote through its opening, the contents
//! after the write or the length after the push.
//!
//! A task can also lend one cell to one or two members. Their writes
//! accumulate in turn order. The owner reads the cell through a fresh
//! opening after the set is drained, and can write between deliveries.
//!
//! The four synchronous episodes: a cell of a scalar, opened, written and passed on; a
//! cell of a vector, appended to through an opening; the struct, whose two
//! cells are open at once, since two places of a name that owns its value
//! are two cells (core, section 7.5); and a vector of cells, opened one
//! element at a time, since every index of one collection overlaps every
//! other.

use super::{
    Alternative, Arm, BorrowMode, CallMode, Command, Control, Declaration, Env, Expr, Generator,
    IntType, Parameter, Selector, Statement, Type, bin, int, name, parameter, stmt,
};
use crate::syntax::{Binary, StructDecl};

/// The cells of one program hold values of one integer type, and vectors
/// of it.
#[derive(Clone, Copy)]
pub(super) struct Shared {
    scalar: IntType,
}

const MEMBER: &str = "update_shared";
const PAIR: &str = "shared_pair";
const BUMP: &str = "bump_shared";
const EXCHANGE: &str = "exchange_shared";
const REFILL: &str = "refill_shared";
const APPEND: &str = "append_shared";

/// The operators that compute in a cell: of what an opening reads nothing
/// is known, and these are total ([E-Arith]).
const WRAPPING: [Binary; 3] = [Binary::WrapAdd, Binary::WrapSubtract, Binary::WrapMultiply];

/// The greatest literal that goes into a cell: a value of every integer
/// type.
const MOST: u64 = 100;

fn cell_of(ty: &Type) -> Type {
    Type::Cell(Box::new(ty.clone()))
}

fn shared_borrow(ty: &Type) -> Type {
    Type::Ref(BorrowMode::Shared, Box::new(ty.clone()))
}

fn exclusive_borrow(ty: &Type) -> Type {
    Type::Ref(BorrowMode::Exclusive, Box::new(ty.clone()))
}

/// `cell(e)`.
fn made(value: Expr) -> Expr {
    Expr::Call("cell".to_string(), vec![value])
}

/// `contents(▾c)`.
fn contents(cell: &str) -> Expr {
    Expr::Call(
        "contents".to_string(),
        vec![Expr::Move(Box::new(name(cell)))],
    )
}

/// `&~open(p)`.
fn opening(place: Expr) -> Expr {
    Expr::Borrow(
        BorrowMode::Exclusive,
        Box::new(Expr::Call("open".to_string(), vec![place])),
    )
}

fn lent(place: Expr) -> Expr {
    Expr::Borrow(BorrowMode::Shared, Box::new(place))
}

fn field(owner: &str, field: &str) -> Expr {
    Expr::Field(Box::new(name(owner)), field.to_string())
}

fn element(owner: &str, index: usize) -> Expr {
    Expr::Index(Box::new(name(owner)), Box::new(int(index as i128)))
}

fn bind(mutable: bool, bound: &str, ty: &Type, value: Expr) -> Command {
    Command::Bind {
        mutable,
        name: bound.to_string(),
        ty: Some(ty.clone()),
        value,
    }
}

/// `p ← e` through the borrow name `p`.
fn write(through: &str, value: Expr) -> Command {
    Command::Assign {
        name: through.to_string(),
        value,
    }
}

/// `d : Δ ω(ā) ▸ done {x̄}`.
fn decide(site: &str, operation: &str, arguments: Vec<Expr>, names: &[&str]) -> Command {
    Command::Decide {
        site: site.to_string(),
        mode: CallMode::Sync,
        operation: operation.to_string(),
        arguments,
        arms: vec![Arm {
            alternative: "done".to_string(),
            names: names.iter().map(|bound| (*bound).to_string()).collect(),
        }],
    }
}

/// `d : Δ push(&~q, e) ▸ done {}` through the opening `q` of a vector.
fn append(site: &str, through: &str, value: Expr) -> Command {
    decide(
        site,
        "push",
        vec![
            Expr::Borrow(BorrowMode::Exclusive, Box::new(name(through))),
            value,
        ],
        &[],
    )
}

fn helper(
    called: &str,
    parameters: Vec<Parameter>,
    payload: Vec<Parameter>,
    body: Vec<Command>,
) -> Declaration {
    let top = |command| stmt(Selector::Top, command);
    let body: Vec<Statement> = body.into_iter().map(top).collect();
    Declaration::Control(Control {
        name: called.to_string(),
        public: false,
        external: false,
        is_async: false,
        contingent: true,
        faults: false,
        uses: vec![],
        line: 1,
        parameters,
        precondition: None,
        contract: vec![Alternative {
            name: "done".to_string(),
            fields: payload,
            condition: None,
        }],
        body,
    })
}

impl Shared {
    /// Each member appends a base-three digit with wrapping arithmetic.
    /// The updates with digits 1 and 2 distinguish the two turn orders.
    pub(super) fn member(self) -> Declaration {
        let scalar = self.scalar();
        let cell = shared_borrow(&cell_of(&scalar));
        let commands = [
            bind(
                false,
                "opened",
                &exclusive_borrow(&scalar),
                opening(name("held")),
            ),
            write(
                "opened",
                bin(
                    Binary::WrapAdd,
                    bin(Binary::WrapMultiply, name("opened"), int(3)),
                    name("digit"),
                ),
            ),
            Command::Exit {
                alternative: "done".into(),
                payload: vec![],
            },
        ];
        super::promises::helper(
            MEMBER,
            true,
            vec![parameter("held", &cell), parameter("digit", &scalar)],
            vec![("done", vec![])],
            commands
                .into_iter()
                .map(|cmd| stmt(Selector::Top, cmd))
                .collect(),
        )
    }

    fn scalar(self) -> Type {
        Type::Int(self.scalar)
    }

    fn vector(self) -> Type {
        Type::Vector(Box::new(self.scalar()))
    }

    /// The struct of two cells and the four controls that episodes call.
    fn declarations(self) -> Vec<Declaration> {
        let scalar = self.scalar();
        let cell = cell_of(&scalar);
        let queue = cell_of(&self.vector());
        let pair = Type::Named(PAIR.to_string());
        let done = |payload| Command::Exit {
            alternative: "done".to_string(),
            payload,
        };
        vec![
            Declaration::Struct(StructDecl {
                name: PAIR.to_string(),
                public: false,
                is_copy: false,
                is_view: false,
                fields: vec![parameter("first", &cell), parameter("second", &cell)],
                line: 1,
            }),
            // A control that is lent a cell opens it and writes.
            helper(
                BUMP,
                vec![
                    parameter("held", &shared_borrow(&cell)),
                    parameter("by", &scalar),
                ],
                vec![parameter("now", &scalar)],
                vec![
                    bind(
                        false,
                        "opened",
                        &exclusive_borrow(&scalar),
                        opening(name("held")),
                    ),
                    write("opened", bin(Binary::WrapAdd, name("opened"), name("by"))),
                    done(vec![name("opened")]),
                ],
            ),
            // The two cells of a struct behind one borrow are open at once.
            helper(
                EXCHANGE,
                vec![parameter("both", &shared_borrow(&pair))],
                vec![parameter("first", &scalar), parameter("second", &scalar)],
                vec![
                    bind(
                        false,
                        "one",
                        &exclusive_borrow(&scalar),
                        opening(field("both", "first")),
                    ),
                    bind(
                        false,
                        "other",
                        &exclusive_borrow(&scalar),
                        opening(field("both", "second")),
                    ),
                    bind(false, "was_one", &scalar, name("one")),
                    bind(false, "was_other", &scalar, name("other")),
                    write("one", name("was_other")),
                    write("other", name("was_one")),
                    done(vec![name("one"), name("other")]),
                ],
            ),
            // A cell given by value is consumed for its contents, and a
            // new one goes back.
            helper(
                REFILL,
                vec![parameter("held", &cell), parameter("by", &scalar)],
                vec![parameter("back", &cell)],
                vec![done(vec![made(bin(
                    Binary::WrapSubtract,
                    contents("held"),
                    name("by"),
                ))])],
            ),
            // An opening of a cell of a vector appends.
            helper(
                APPEND,
                vec![
                    parameter("held", &shared_borrow(&queue)),
                    parameter("last", &scalar),
                ],
                vec![parameter("count", &Type::Int(IntType::Usize))],
                vec![
                    bind(
                        false,
                        "opened",
                        &exclusive_borrow(&self.vector()),
                        opening(name("held")),
                    ),
                    append("pushed", "opened", name("last")),
                    done(vec![Expr::Len(Box::new(name("opened")))]),
                ],
            ),
        ]
    }
}

impl Generator<'_> {
    /// Makes the program one with cells, and gives its declarations.
    pub(super) fn choose_shared(&mut self) -> Vec<Declaration> {
        let shared = Shared {
            scalar: *self.shares.pick(&self.palette),
        };
        self.shared = Some(shared);
        shared.declarations()
    }

    /// A value of the integer type `ty` that no evaluation is stuck on: a
    /// literal that every integer type has, or a name of the body that
    /// holds one and is not lent.
    fn shared_value(&mut self, env: &Env, ty: IntType) -> Expr {
        let wanted = Type::Int(ty);
        let names: Vec<&String> = env
            .iter()
            .filter(|(_, slot)| slot.ty == wanted && !slot.gone && slot.lent.is_none())
            .map(|(held, _)| held)
            .collect();
        if !names.is_empty() && self.shares.chance(1, 2) {
            name(self.shares.pick(&names))
        } else {
            int(i128::from(self.shares.below(MOST + 1)))
        }
    }

    fn wrapping(&mut self, left: Expr, right: Expr) -> Expr {
        bin(*self.shares.pick(&WRAPPING), left, right)
    }

    /// The owner never carries an opening across an await [L3]. The
    /// shared loan lasts through the final empty alternative [TK2].
    pub(super) fn lend_cell(&mut self, shared: Shared, selector: &Selector) -> bool {
        use super::promises::{arm, atom, decide};
        let Some(running) = self.wait(selector) else {
            return false;
        };
        if running.is_empty() {
            return true;
        }
        self.lent_cell = true;
        let scalar = shared.scalar();
        let cell = self.fresh("v");
        let initial = self.shared_value(&self.running_env(&running), shared.scalar);
        self.push(
            selector,
            bind(false, &cell, &cell_of(&scalar), made(initial)),
        );
        let set = self.fresh("u");
        self.push(
            selector,
            bind(
                true,
                &set,
                &Type::TasksNamed(MEMBER.into()),
                Expr::TasksEmpty(MEMBER.into()),
            ),
        );
        let two = self.cell_tasks.chance(1, 2);
        let first = if self.cell_tasks.chance(1, 2) { 1 } else { 2 };
        for digit in [first, 3 - first].into_iter().take(if two { 2 } else { 1 }) {
            self.push(
                selector,
                Command::Spawn {
                    control: MEMBER.into(),
                    arguments: vec![lent(name(&cell)), int(digit)],
                    set: set.clone(),
                },
            );
        }
        if two {
            let site = self.fresh("d");
            self.push(
                selector,
                decide(
                    &site,
                    CallMode::AwaitNext,
                    &set,
                    vec![],
                    vec![arm("done", &[]), arm("empty", &[])],
                ),
            );
            self.push(
                &super::and_selector(selector, atom(&site, "empty")),
                Command::Impossible,
            );
            if self.cell_tasks.chance(1, 2) {
                let opened = self.fresh("r");
                self.push(
                    selector,
                    bind(
                        false,
                        &opened,
                        &exclusive_borrow(&scalar),
                        opening(name(&cell)),
                    ),
                );
                self.push(
                    selector,
                    write(&opened, bin(Binary::WrapAdd, name(&opened), int(1))),
                );
            }
        }
        self.drain_one(selector, &set, &[("done", 0)]);
        let later = self.fresh("r");
        self.push(
            selector,
            bind(
                false,
                &later,
                &exclusive_borrow(&scalar),
                opening(name(&cell)),
            ),
        );
        let out = self.fresh("v");
        self.push(selector, bind(false, &out, &scalar, name(&later)));
        self.read_from_a_cell(&running, &out, &scalar);
        true
    }

    /// An episode. What it read from a cell at its end is a name of the
    /// histories `running`.
    pub(super) fn cell_step(&mut self, shared: Shared, selector: &Selector, running: &[usize]) {
        let env = self.running_env(running);
        match self.shares.below(4) {
            0 => self.scalar_cell(shared, &env, selector, running),
            1 => self.vector_cell(shared, &env, selector, running),
            2 => self.pair_of_cells(shared, &env, selector, running),
            _ => self.vector_of_cells(shared, &env, selector, running),
        }
    }

    /// The name `bound` holds a value of `ty` read from a cell: what the
    /// type says of it is all that is known.
    fn read_from_a_cell(&mut self, running: &[usize], bound: &str, ty: &Type) {
        let slot = self.slot(ty, false, self.types.top(ty));
        self.bind_name(running, bound, &slot);
    }

    /// `c : cell⟨τ⟩ := cell(e)`, an opening that computes in it, a control
    /// that is lent it, and its contents at the end.
    fn scalar_cell(&mut self, shared: Shared, env: &Env, selector: &Selector, running: &[usize]) {
        let scalar = shared.scalar();
        let cell_ty = cell_of(&scalar);
        let opened_ty = exclusive_borrow(&scalar);
        let cell = self.fresh("v");
        let mutable = self.shares.chance(1, 2);
        let first = self.shared_value(env, shared.scalar);
        self.push(selector, bind(mutable, &cell, &cell_ty, made(first)));
        let opened = self.fresh("r");
        self.push(
            selector,
            bind(false, &opened, &opened_ty, opening(name(&cell))),
        );
        let by = self.shared_value(env, shared.scalar);
        let computed = self.wrapping(name(&opened), by);
        self.push(selector, write(&opened, computed));
        match self.shares.below(4) {
            0 => {}
            // The cell is lent to a control that opens it: the opening
            // above is dead after the call ([L3] (b)).
            1 => {
                let site = self.fresh("d");
                let by = self.shared_value(env, shared.scalar);
                let arguments = vec![lent(name(&cell)), by];
                let now = self.fresh("v");
                self.push(selector, decide(&site, BUMP, arguments, &[&now]));
            }
            // A shared borrow name of the cell is passed on, and opens it.
            2 => {
                let way = self.fresh("r");
                let ty = shared_borrow(&cell_ty);
                self.push(selector, bind(false, &way, &ty, lent(name(&cell))));
                let site = self.fresh("d");
                let by = self.shared_value(env, shared.scalar);
                let now = self.fresh("v");
                self.push(selector, decide(&site, BUMP, vec![name(&way), by], &[&now]));
                let again = self.fresh("r");
                self.push(
                    selector,
                    bind(false, &again, &opened_ty, opening(name(&way))),
                );
                let by = self.shared_value(env, shared.scalar);
                let computed = self.wrapping(name(&again), by);
                self.push(selector, write(&again, computed));
            }
            // A write to the cell is a write to its contents ([L3] (c)).
            _ if mutable => {
                let next = self.shared_value(env, shared.scalar);
                self.push(selector, write(&cell, made(next)));
            }
            _ => {
                let again = self.fresh("r");
                self.push(
                    selector,
                    bind(false, &again, &opened_ty, opening(name(&cell))),
                );
                let by = self.shared_value(env, shared.scalar);
                let computed = self.wrapping(by, name(&again));
                self.push(selector, write(&again, computed));
            }
        }
        let read = self.fresh("v");
        match self.shares.below(3) {
            0 => self.push(selector, bind(false, &read, &scalar, contents(&cell))),
            1 => {
                let last = self.fresh("r");
                self.push(
                    selector,
                    bind(false, &last, &opened_ty, opening(name(&cell))),
                );
                self.push(selector, bind(false, &read, &scalar, name(&last)));
            }
            _ => {
                let site = self.fresh("d");
                let back = self.fresh("v");
                let by = self.shared_value(env, shared.scalar);
                let arguments = vec![Expr::Move(Box::new(name(&cell))), by];
                self.push(selector, decide(&site, REFILL, arguments, &[&back]));
                self.push(selector, bind(false, &read, &scalar, contents(&back)));
            }
        }
        self.read_from_a_cell(running, &read, &scalar);
    }

    /// `c : cell⟨[τ]⟩ := cell([ē])`, appended to through an opening and
    /// by a control that is lent the cell; at the end its contents, their
    /// length or a copy of them.
    fn vector_cell(&mut self, shared: Shared, env: &Env, selector: &Selector, running: &[usize]) {
        let vector = shared.vector();
        let cell_ty = cell_of(&vector);
        let opened_ty = exclusive_borrow(&vector);
        let cell = self.fresh("v");
        let mutable = self.shares.chance(1, 2);
        let items = (0..self.shares.index(3))
            .map(|_| self.shared_value(env, shared.scalar))
            .collect();
        self.push(
            selector,
            bind(mutable, &cell, &cell_ty, made(Expr::Vector(items))),
        );
        let opened = self.fresh("r");
        self.push(
            selector,
            bind(false, &opened, &opened_ty, opening(name(&cell))),
        );
        let site = self.fresh("d");
        let last = self.shared_value(env, shared.scalar);
        self.push(selector, append(&site, &opened, last));
        if self.shares.chance(1, 2) {
            let site = self.fresh("d");
            let last = self.shared_value(env, shared.scalar);
            let arguments = vec![lent(name(&cell)), last];
            let count = self.fresh("v");
            self.push(selector, decide(&site, APPEND, arguments, &[&count]));
        }
        let read = self.fresh("v");
        match self.shares.below(3) {
            0 => {
                self.push(selector, bind(false, &read, &vector, contents(&cell)));
                self.read_from_a_cell(running, &read, &vector);
            }
            1 => {
                let last = self.fresh("r");
                self.push(
                    selector,
                    bind(false, &last, &opened_ty, opening(name(&cell))),
                );
                let length = Type::Int(IntType::Usize);
                let measured = Expr::Len(Box::new(name(&last)));
                self.push(selector, bind(false, &read, &length, measured));
                self.read_from_a_cell(running, &read, &length);
            }
            _ => {
                let last = self.fresh("r");
                self.push(
                    selector,
                    bind(false, &last, &opened_ty, opening(name(&cell))),
                );
                let copied = Expr::Clone(Box::new(name(&last)));
                self.push(selector, bind(false, &read, &vector, copied));
                self.read_from_a_cell(running, &read, &vector);
            }
        }
    }

    /// `s : shared_pair := shared_pair {cell(e), cell(e′)}`: its two cells
    /// are open at once, and a control that is lent the struct opens both.
    fn pair_of_cells(&mut self, shared: Shared, env: &Env, selector: &Selector, running: &[usize]) {
        let scalar = shared.scalar();
        let opened_ty = exclusive_borrow(&scalar);
        let pair = self.fresh("v");
        let fields = vec![
            made(self.shared_value(env, shared.scalar)),
            made(self.shared_value(env, shared.scalar)),
        ];
        let built = Expr::Struct(PAIR.to_string(), fields);
        self.push(
            selector,
            bind(false, &pair, &Type::Named(PAIR.to_string()), built),
        );
        let (one, other) = (self.fresh("r"), self.fresh("r"));
        let first = opening(field(&pair, "first"));
        self.push(selector, bind(false, &one, &opened_ty, first));
        let second = opening(field(&pair, "second"));
        self.push(selector, bind(false, &other, &opened_ty, second));
        let computed = self.wrapping(name(&one), name(&other));
        self.push(selector, write(&one, computed));
        let by = self.shared_value(env, shared.scalar);
        let computed = self.wrapping(name(&other), by);
        self.push(selector, write(&other, computed));
        if self.shares.chance(1, 2) {
            let site = self.fresh("d");
            let arguments = vec![lent(name(&pair))];
            let (first, second) = (self.fresh("v"), self.fresh("v"));
            let given = [first.as_str(), second.as_str()];
            self.push(selector, decide(&site, EXCHANGE, arguments, &given));
        }
        let which = if self.shares.chance(1, 2) {
            "first"
        } else {
            "second"
        };
        let last = self.fresh("r");
        let again = opening(field(&pair, which));
        self.push(selector, bind(false, &last, &opened_ty, again));
        let read = self.fresh("v");
        self.push(selector, bind(false, &read, &scalar, name(&last)));
        self.read_from_a_cell(running, &read, &scalar);
    }

    /// `v : [cell⟨τ⟩] := [cell(e), …]`: one element is opened at a time,
    /// at a literal index below the length of the literal ([P5]), and a
    /// control is lent an element.
    fn vector_of_cells(
        &mut self,
        shared: Shared,
        env: &Env,
        selector: &Selector,
        running: &[usize],
    ) {
        let scalar = shared.scalar();
        let cell_ty = cell_of(&scalar);
        let opened_ty = exclusive_borrow(&scalar);
        let cells = self.fresh("v");
        let count = 2 + self.shares.index(2);
        let items = (0..count)
            .map(|_| made(self.shared_value(env, shared.scalar)))
            .collect();
        let ty = Type::Vector(Box::new(cell_ty));
        self.push(selector, bind(false, &cells, &ty, Expr::Vector(items)));
        let opened = self.fresh("r");
        let at = self.shares.index(count);
        let first = opening(element(&cells, at));
        self.push(selector, bind(false, &opened, &opened_ty, first));
        let by = self.shared_value(env, shared.scalar);
        let computed = self.wrapping(name(&opened), by);
        self.push(selector, write(&opened, computed));
        if self.shares.chance(1, 2) {
            let site = self.fresh("d");
            let at = self.shares.index(count);
            let by = self.shared_value(env, shared.scalar);
            let arguments = vec![lent(element(&cells, at)), by];
            let now = self.fresh("v");
            self.push(selector, decide(&site, BUMP, arguments, &[&now]));
        }
        let last = self.fresh("r");
        let at = self.shares.index(count);
        let again = opening(element(&cells, at));
        self.push(selector, bind(false, &last, &opened_ty, again));
        let read = self.fresh("v");
        self.push(selector, bind(false, &read, &scalar, name(&last)));
        self.read_from_a_cell(running, &read, &scalar);
    }
}

#[cfg(test)]
mod tests {
    use super::super::{Know, POS, Path, Scope, data_generator, value_range};
    use super::*;
    use crate::syntax::Program;
    use crate::{check, rng::Rng, script};
    use std::collections::{BTreeMap, BTreeSet};

    /// What a name holds while the statements of an episode are followed
    /// by hand. A cell is a number in `Followed.cells`, where its contents
    /// are; an opening and a shared borrow of a cell are that number too.
    #[derive(Clone, Debug, PartialEq)]
    enum Held {
        Int(i128),
        Vector(Vec<i128>),
        Cell(usize),
        Pair(usize, usize),
        Cells(Vec<usize>),
    }

    impl Held {
        fn shown(&self) -> String {
            match self {
                Held::Int(value) => value.to_string(),
                Held::Vector(items) => format!("{items:?}"),
                other => panic!("{other:?} is in no payload"),
            }
        }
    }

    /// What the arithmetic of `ty` keeps of `value` ([E-Arith], the
    /// wrapping operators).
    fn wrapped(ty: IntType, value: i128) -> i128 {
        let range = value_range(ty);
        range.lo + (value - range.lo).rem_euclid(range.hi - range.lo + 1)
    }

    /// A run of each of the four controls on its own, as the harness runs
    /// them, with cells that the directive gives: each gives back what it
    /// wrote through its opening, or the cell it made.
    fn runs_of_the_controls(shared: Shared) -> String {
        let ty = shared.scalar;
        format!(
            "//! run {BUMP}(100, 100) => done done {{{bumped}}} leaves ({bumped})\n\
             //! run {EXCHANGE}({PAIR} {{1, 2}}) => done done {{2, 1}} leaves ({PAIR} {{2, 1}})\n\
             //! run {REFILL}(7, 100) => done done {{{}}}\n\
             //! run {APPEND}([1, 2], 3) => done done {{3}} leaves ([1, 2, 3])\n\
             //! run {APPEND}([], 5) => done done {{1}} leaves ([5])\n",
            wrapped(ty, -93),
            bumped = wrapped(ty, 200),
        )
    }

    /// The runs that [`runs_of_the_controls`] writes.
    const OF_THE_CONTROLS: usize = 5;

    struct Followed {
        ty: IntType,
        names: BTreeMap<String, Held>,
        cells: Vec<Held>,
        /// The forms that the statements followed had.
        seen: BTreeSet<&'static str>,
    }

    impl Followed {
        /// A value of the type of the cells: what the arithmetic of the
        /// type keeps of `value` ([E-Arith], the wrapping operators).
        fn wrapped(&self, value: i128) -> i128 {
            wrapped(self.ty, value)
        }

        fn int(&self, expr: &Expr) -> i128 {
            match self.value(expr) {
                Held::Int(value) => value,
                other => panic!("expected an integer, got {other:?}"),
            }
        }

        fn fresh_cell(&mut self, contents: Held) -> usize {
            self.cells.push(contents);
            self.cells.len() - 1
        }

        /// The cell at a place: a name of a cell, of an opening or of a
        /// shared borrow of one, a field of the struct, an element.
        fn cell_at(&self, place: &Expr) -> usize {
            match place {
                Expr::Name(held) => match &self.names[held] {
                    Held::Cell(cell) => *cell,
                    other => panic!("`{held}` is {other:?}, no cell"),
                },
                Expr::Field(owner, field) => match (self.value(owner), field.as_str()) {
                    (Held::Pair(first, _), "first") => first,
                    (Held::Pair(_, second), "second") => second,
                    other => panic!("no field of a pair: {other:?}"),
                },
                Expr::Index(owner, index) => match self.value(owner) {
                    Held::Cells(cells) => cells[usize::try_from(self.int(index)).unwrap()],
                    other => panic!("no vector of cells: {other:?}"),
                },
                Expr::Borrow(BorrowMode::Shared, place) => self.cell_at(place),
                other => panic!("no place of a cell: {other}"),
            }
        }

        /// The value of an expression that makes no cell. A name of an
        /// opening is read as the contents of its cell.
        fn value(&self, expr: &Expr) -> Held {
            match expr {
                Expr::Integer(value) => Held::Int(value.to_i128().unwrap()),
                Expr::Name(held) => match &self.names[held] {
                    Held::Cell(cell) => self.cells[*cell].clone(),
                    other => other.clone(),
                },
                Expr::Binary(operator, left, right) => {
                    let (left, right) = (self.int(left), self.int(right));
                    Held::Int(self.wrapped(match operator {
                        Binary::WrapAdd => left + right,
                        Binary::WrapSubtract => left - right,
                        Binary::WrapMultiply => left * right,
                        other => panic!("no episode writes the operator {other:?}"),
                    }))
                }
                Expr::Vector(items) => {
                    Held::Vector(items.iter().map(|item| self.int(item)).collect())
                }
                Expr::Len(inner) => match self.value(inner) {
                    Held::Vector(items) => Held::Int(items.len() as i128),
                    other => panic!("no vector: {other:?}"),
                },
                Expr::Clone(inner) => self.value(inner),
                other => panic!("no episode writes the expression {other}"),
            }
        }

        /// What a name is bound to: a cell that an expression makes, an
        /// opening or a borrow of one, the contents of one, or a value.
        fn bound(&mut self, expr: &Expr) -> Held {
            match expr {
                Expr::Call(form, arguments) if form == "cell" => {
                    self.seen.insert("cell(e)");
                    let contents = self.value(&arguments[0]);
                    Held::Cell(self.fresh_cell(contents))
                }
                Expr::Call(form, arguments) if form == "contents" => {
                    self.seen.insert("contents(▾c)");
                    let Expr::Move(moved) = &arguments[0] else {
                        panic!("contents of what is not moved")
                    };
                    self.cells[self.cell_at(moved)].clone()
                }
                Expr::Borrow(BorrowMode::Exclusive, place) => {
                    let Expr::Call(form, arguments) = &**place else {
                        panic!("an exclusive borrow that is no opening: {place}")
                    };
                    assert_eq!(form, "open");
                    self.seen.insert(match &arguments[0] {
                        Expr::Name(_) => "an opening of a name",
                        Expr::Field(..) => "an opening of a field",
                        Expr::Index(..) => "an opening of an element",
                        other => panic!("an opening of {other}"),
                    });
                    Held::Cell(self.cell_at(&arguments[0]))
                }
                Expr::Borrow(BorrowMode::Shared, place) => {
                    self.seen.insert("a shared borrow name of a cell");
                    Held::Cell(self.cell_at(place))
                }
                Expr::Struct(_, fields) => {
                    let [first, second] = fields.as_slice() else {
                        panic!("the struct has two cells")
                    };
                    let (Held::Cell(first), Held::Cell(second)) =
                        (self.bound(first), self.bound(second))
                    else {
                        panic!("the struct has two cells")
                    };
                    Held::Pair(first, second)
                }
                Expr::Vector(items) if matches!(items.first(), Some(Expr::Call(form, _)) if form == "cell") => {
                    Held::Cells(
                        items
                            .iter()
                            .map(|item| match self.bound(item) {
                                Held::Cell(cell) => cell,
                                other => panic!("no cell: {other:?}"),
                            })
                            .collect(),
                    )
                }
                Expr::Len(_) => {
                    self.seen.insert("the length through an opening");
                    self.value(expr)
                }
                Expr::Clone(_) => {
                    self.seen.insert("a copy through an opening");
                    self.value(expr)
                }
                other => self.value(other),
            }
        }

        fn push(&mut self, cell: usize, value: i128) {
            let Held::Vector(items) = &mut self.cells[cell] else {
                panic!("a push into what is no vector")
            };
            items.push(value);
        }

        /// The statements of an episode, in their order: each is written
        /// under `⊤`.
        fn follow(&mut self, statements: &[Statement]) {
            for statement in statements {
                assert!(matches!(statement.selector, Selector::Top));
                match &statement.command {
                    Command::Bind { name, value, .. } => {
                        let value = self.bound(value);
                        self.names.insert(name.clone(), value);
                    }
                    Command::Assign { name, value } => {
                        let Held::Cell(cell) = self.names[name] else {
                            panic!("a write to `{name}`, which is no cell or opening")
                        };
                        self.cells[cell] = match value {
                            Expr::Call(form, arguments) if form == "cell" => {
                                self.seen.insert("a write to the cell");
                                self.value(&arguments[0])
                            }
                            written => self.value(written),
                        };
                    }
                    Command::Decide {
                        operation,
                        arguments,
                        arms,
                        ..
                    } => match operation.as_str() {
                        BUMP => {
                            self.seen.insert(match &arguments[0] {
                                Expr::Name(_) => "a borrow name passed on",
                                Expr::Borrow(_, place) if matches!(**place, Expr::Index(..)) => {
                                    "an element lent"
                                }
                                _ => "a cell lent",
                            });
                            let cell = self.cell_at(&arguments[0]);
                            let Held::Int(contents) = self.cells[cell] else {
                                panic!("no scalar in the cell")
                            };
                            let by = self.int(&arguments[1]);
                            let now = Held::Int(self.wrapped(contents + by));
                            self.cells[cell] = now.clone();
                            self.names.insert(arms[0].names[0].clone(), now);
                        }
                        EXCHANGE => {
                            self.seen.insert("the struct lent");
                            let Expr::Borrow(BorrowMode::Shared, lent) = &arguments[0] else {
                                panic!("the struct is not lent shared")
                            };
                            let Held::Pair(first, second) = self.value(lent) else {
                                panic!("no struct of two cells")
                            };
                            self.cells.swap(first, second);
                            for (given, cell) in arms[0].names.iter().zip([first, second]) {
                                self.names.insert(given.clone(), self.cells[cell].clone());
                            }
                        }
                        REFILL => {
                            self.seen.insert("a cell given and one given back");
                            let Expr::Move(moved) = &arguments[0] else {
                                panic!("the cell is not moved")
                            };
                            let Held::Int(contents) = self.cells[self.cell_at(moved)] else {
                                panic!("no scalar in the cell")
                            };
                            let by = self.int(&arguments[1]);
                            let back = self.fresh_cell(Held::Int(self.wrapped(contents - by)));
                            self.names
                                .insert(arms[0].names[0].clone(), Held::Cell(back));
                        }
                        APPEND => {
                            self.seen.insert("a cell of a vector lent");
                            let cell = self.cell_at(&arguments[0]);
                            let last = self.int(&arguments[1]);
                            self.push(cell, last);
                            let Held::Vector(items) = &self.cells[cell] else {
                                panic!("no vector in the cell")
                            };
                            let count = Held::Int(items.len() as i128);
                            self.names.insert(arms[0].names[0].clone(), count);
                        }
                        "push" => {
                            let Expr::Borrow(BorrowMode::Exclusive, through) = &arguments[0] else {
                                panic!("a push through no exclusive borrow")
                            };
                            let cell = self.cell_at(through);
                            let last = self.int(&arguments[1]);
                            self.push(cell, last);
                        }
                        other => panic!("no episode calls `{other}`"),
                    },
                    other => panic!("no episode writes the statement {other:?}"),
                }
            }
        }
    }

    /// Names in the environment of the generator that no episode may
    /// read: one whose value has moved, one that is lent, and one of
    /// another integer type than the cells hold. The program binds none
    /// of them, so an episode that read one would not resolve, and the
    /// test asks of each source that it holds none of the three.
    const MOVED: &str = "moved_n";
    const LENT: &str = "lent_n";
    const OTHER: &str = "other_n";

    /// An integer type that the cells of `shared` do not hold.
    fn other_type(shared: Shared) -> Type {
        Type::Int(if shared.scalar == IntType::I64 {
            IntType::U8
        } else {
            IntType::I64
        })
    }

    /// A generator at the start of a body with one parameter `n` of the
    /// type that the cells hold, of which the type alone is known, and
    /// the three names that no episode may read.
    fn started<'a>(rng: &'a mut Rng, shared: Shared) -> Generator<'a> {
        let mut generator = data_generator(rng, true, true, true);
        generator.shared = Some(shared);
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
        let ty = shared.scalar();
        let slot = generator.slot(&ty, false, generator.types.top(&ty));
        generator.bind_name(&[0], "n", &slot);
        let mut moved = slot.clone();
        moved.gone = true;
        generator.bind_name(&[0], MOVED, &moved);
        let mut lent = slot.clone();
        lent.lent = Some(BorrowMode::Shared);
        generator.bind_name(&[0], LENT, &lent);
        let other = other_type(shared);
        let slot = generator.slot(&other, false, generator.types.top(&other));
        generator.bind_name(&[0], OTHER, &slot);
        generator
    }

    /// The episode as a control `sample(n)` after the declarations of a
    /// program with cells, which ends in `done` with the name that the
    /// episode gave the body; for each input the payload that following
    /// the statements by hand gives. The forms followed are added to
    /// `seen`.
    fn sampled(
        generator: &Generator<'_>,
        shared: Shared,
        inputs: &[i128],
        seen: &mut BTreeSet<&'static str>,
    ) -> String {
        let scope = generator.scope();
        let [path] = scope.live.as_slice() else {
            panic!("an episode splits no history")
        };
        assert!(
            scope.sites.is_empty(),
            "an episode leaves no site to choose"
        );
        let given: Vec<(&String, &super::super::Slot)> = path
            .env
            .iter()
            .filter(|(held, _)| !["n", MOVED, LENT, OTHER].contains(&held.as_str()))
            .collect();
        let [(read, slot)] = given.as_slice() else {
            panic!("an episode gives the body one name, not {}", given.len())
        };
        // Of what a cell held the type says all that is known.
        match (&slot.know, &slot.ty) {
            (Know::Int(known), Type::Int(ty)) => {
                assert_eq!((known.flow.lo, known.flow.hi), {
                    let all = generator.types.top(&Type::Int(*ty));
                    let Know::Int(all) = all else { unreachable!() };
                    (all.flow.lo, all.flow.hi)
                });
                assert_eq!(known.constant, None);
            }
            (Know::Sized(length), Type::Vector(_)) => {
                assert_eq!((length.lo, length.hi), (0, POS));
            }
            other => panic!("`{read}` is known as {other:?}"),
        }
        assert!(slot.loans.is_empty() && !slot.mutable);
        let statements = scope.statements.clone();
        let mut body = statements.clone();
        body.push(stmt(
            Selector::Top,
            Command::Exit {
                alternative: "done".to_string(),
                payload: vec![name(read)],
            },
        ));
        let control = Control {
            name: "sample".to_string(),
            public: false,
            external: false,
            is_async: false,
            contingent: false,
            faults: false,
            parameters: vec![parameter("n", &shared.scalar())],
            precondition: None,
            contract: vec![Alternative {
                name: "done".to_string(),
                fields: vec![parameter("read", &slot.ty)],
                condition: None,
            }],
            uses: Vec::new(),
            body,
            line: 1,
        };
        let mut declarations = shared.declarations();
        declarations.push(Declaration::Control(control));
        let mut source = Program { declarations }.print();
        // The episode read none of the three names that it may not.
        for unread in [MOVED, LENT, OTHER] {
            assert!(!source.contains(unread), "`{unread}` is read:\n{source}");
        }
        for input in inputs {
            let mut run = Followed {
                ty: shared.scalar,
                names: BTreeMap::from([("n".to_string(), Held::Int(*input))]),
                cells: Vec::new(),
                seen: BTreeSet::new(),
            };
            run.follow(&statements);
            source.push_str(&format!(
                "//! run sample({input}) => done done {{{}}}\n",
                run.names[*read].shown()
            ));
            seen.append(&mut run.seen);
        }
        source.push_str(&runs_of_the_controls(shared));
        source
    }

    fn accepted_and_as_followed(source: &str, runs: usize) {
        let program = crate::load(source).unwrap_or_else(|error| panic!("{error}\n{source}"));
        check::check(&program).unwrap_or_else(|error| panic!("{error}\n{source}"));
        let run = script::check(source);
        assert!(run.failures.is_empty(), "{:?}\n{source}", run.failures);
        assert_eq!((run.runs, run.compared), (runs, runs), "{source}");
    }

    /// The values of `n` that a run is given: values of every integer
    /// type.
    const INPUTS: [i128; 4] = [0, 1, 7, 100];

    /// A member updates the shared cell in one turn. The root is
    /// already running when the program starts, so the first choice
    /// is between members. The second is between the ready owner and
    /// the other member. An owner write between the two is multiplied
    /// by three by the later member. A write after both is not.
    #[test]
    fn lending_one_cell_distinguishes_the_orders_of_members_and_owner() {
        for (index, ty) in [IntType::U8, IntType::I8, IntType::U32]
            .into_iter()
            .enumerate()
        {
            let mut shapes = BTreeSet::new();
            let mut compiled = false;
            let offset = 64 * index as u64;
            for seed in offset + 1..=offset + 64 {
                let shared = Shared { scalar: ty };
                let mut rng = Rng::new(seed);
                let mut generator = started(&mut rng, shared);
                generator.asynchronous = true;
                assert!(generator.lend_cell(shared, &Selector::Top));
                assert!(generator.lent_cell);
                let scope = generator.scope();
                let [path] = scope.live.as_slice() else {
                    panic!("one path")
                };
                let mut added = path
                    .env
                    .keys()
                    .filter(|held| !["n", MOVED, LENT, OTHER].contains(&held.as_str()));
                let result = added.next().expect("one result");
                assert!(added.next().is_none());
                let mut body = scope.statements.clone();
                let digit = |e: &Expr| match e {
                    Expr::Integer(i) => i.to_i128().unwrap(),
                    other => panic!("expected a digit, got {other:?}"),
                };
                let Command::Bind {
                    value: Expr::Call(function, arguments),
                    ..
                } = &body[0].command
                else {
                    panic!("the initial cell")
                };
                assert_eq!(function, "cell");
                let start = match &arguments[0] {
                    Expr::Name(n) if n == "n" => 100,
                    e => digit(e),
                };
                let digits: Vec<_> = body
                    .iter()
                    .filter_map(|s| match &s.command {
                        Command::Spawn { arguments, .. } => Some(digit(&arguments[1])),
                        _ => None,
                    })
                    .collect();
                let owner = body
                    .iter()
                    .any(|s| matches!(s.command, Command::Assign { .. }));
                shapes.insert((digits.clone(), owner));
                body.push(stmt(
                    Selector::Top,
                    Command::Exit {
                        alternative: "done".into(),
                        payload: vec![name(result)],
                    },
                ));
                let sample = super::super::promises::helper(
                    "sample",
                    true,
                    vec![parameter("n", &shared.scalar())],
                    vec![("done", vec![parameter("v", &shared.scalar())])],
                    body,
                );
                let mut source = Program {
                    declarations: vec![shared.member(), sample],
                }
                .print();
                let mut ends = Vec::new();
                for first in 0..digits.len() {
                    for next in 0..digits.len() {
                        let mut value = start * 3 + digits[first];
                        if owner && next == 0 {
                            value += 1;
                        }
                        if digits.len() == 2 {
                            value = value * 3 + digits[1 - first];
                        }
                        if owner && next == 1 {
                            value += 1;
                        }
                        let expected = wrapped(ty, value);
                        source.push_str(&format!("\n//! run sample(100) turns [{first}, {next}] => done done {{{expected}}}\n"));
                        ends.push(format!("done done {{{expected}}}"));
                    }
                }
                accepted_and_as_followed(&source, ends.len());
                // For one two-member episode per type, require the native
                // scheduler to produce the same four observations too.
                if owner && !compiled {
                    let (program, specs) = script::native_runs(&source).expect("native schedules");
                    assert_eq!(specs.len(), 4);
                    for width in [32, 64] {
                        for level in [0, 2] {
                            let native =
                                crate::codegen::run_native_batch(&program, &specs, width, level)
                                    .unwrap_or_else(|e| panic!("{e}\n{source}"));
                            assert_eq!(native.len(), ends.len());
                            for ((end, trace), expected) in native.iter().zip(&ends) {
                                assert!(trace.is_empty(), "{trace:?}");
                                assert_eq!(&end.to_string(), expected, "{source}");
                            }
                        }
                    }
                    compiled = true;
                }
            }
            assert!(compiled, "no owner write for {ty:?}");
            assert_eq!(
                shapes,
                BTreeSet::from([
                    (vec![1], false),
                    (vec![2], false),
                    (vec![1, 2], false),
                    (vec![2, 1], false),
                    (vec![1, 2], true),
                    (vec![2, 1], true),
                ])
            );
        }
    }

    /// Each of the four episodes, drawn 64 times for cells of each integer
    /// type: the checker accepts the program, with the declarations that
    /// a program with cells has, and its runs give in the oracle and in
    /// the erased semantics what following the statements by hand gives,
    /// and each of the four controls, run on its own with cells that the
    /// directive gives, gives back what it wrote.
    /// The name that the episode gives the body is known by its type
    /// alone, and the episode reads no name of the body whose value has
    /// moved, that is lent, or that is of another integer type. Every
    /// form that an episode writes is among those drawn.
    #[test]
    fn each_episode_is_accepted_and_gives_what_following_it_gives() {
        let episodes: [(&str, &[&str]); 4] = [
            (
                "a cell of a scalar",
                &[
                    "cell(e)",
                    "contents(▾c)",
                    "an opening of a name",
                    "a cell lent",
                    "a borrow name passed on",
                    "a shared borrow name of a cell",
                    "a write to the cell",
                    "a cell given and one given back",
                ],
            ),
            (
                "a cell of a vector",
                &[
                    "cell(e)",
                    "contents(▾c)",
                    "an opening of a name",
                    "a cell of a vector lent",
                    "the length through an opening",
                    "a copy through an opening",
                ],
            ),
            (
                "a struct of two cells",
                &["cell(e)", "an opening of a field", "the struct lent"],
            ),
            (
                "a vector of cells",
                &["cell(e)", "an opening of an element", "an element lent"],
            ),
        ];
        for (which, (label, forms)) in episodes.into_iter().enumerate() {
            let mut seen = BTreeSet::new();
            let mut sources = BTreeSet::new();
            for scalar in IntType::ALL {
                let shared = Shared { scalar };
                for seed in 1..=64 {
                    let mut rng = Rng::new(seed);
                    let mut generator = started(&mut rng, shared);
                    let env = generator.running_env(&[0]);
                    let (top, running) = (Selector::Top, [0]);
                    match which {
                        0 => generator.scalar_cell(shared, &env, &top, &running),
                        1 => generator.vector_cell(shared, &env, &top, &running),
                        2 => generator.pair_of_cells(shared, &env, &top, &running),
                        _ => generator.vector_of_cells(shared, &env, &top, &running),
                    }
                    let source = sampled(&generator, shared, &INPUTS, &mut seen);
                    accepted_and_as_followed(&source, INPUTS.len() + OF_THE_CONTROLS);
                    sources.insert(source);
                }
            }
            for form in forms {
                assert!(seen.contains(form), "{label}: no {form} among those drawn");
            }
            assert_eq!(
                seen.len(),
                forms.len(),
                "{label}: the forms drawn are {seen:?}"
            );
            assert!(sources.len() > 100, "{label}: {} programs", sources.len());
        }
    }
}
