//! Changes to a copy of a map in generated programs of slice 5 (RG17).
//!
//! A run is given its long maps by the host and the entry ([E-Host]), and a
//! map past one leaf is a counted B+tree in compiled code (oracle section
//! 16.45). The maps that a run is given are parameters and payloads, which
//! no statement writes, so without this step a run seeks in such a tree and
//! looks keys up in it, and seldom inserts, removes or pops an entry.
//!
//! The step binds a copy of a map place, `~c := clone(p)`, one whose length
//! is not known to be at most that of a leaf where there is one (a map that
//! the run was given rather than one that the program built), and changes
//! it one to four times:
//!
//! - `Δ insert(&~c, k, v)` with a key drawn as any other; the first change
//!   is always an insert, since one into a sorted array past a leaf makes
//!   it a tree;
//! - a key that the map holds is removed: `d : Δ entry_at(&c, i) ▸ item {k,
//!   v, n} │ finished`, and where it gives one, `x := k` (a clone where the
//!   key is not `copy`) and `Δ remove(&~c, &x)`;
//! - `Δ pop_first(&~c)`;
//! - a seek and the one after it: `Δ entry_at(&c, i)` and, where it gives
//!   an entry, `Δ entry_at(&c, n)` at the position `n` that it gave.
//!
//! A position is a small literal or a part of the length, `len(c) / 2` or
//! `len(c) / 3`. The key that `entry_at` gives is read before the map is
//! lent for the removal, and not after it ([L2]).
//!
//! What the changes leave in the copy is part of what a run shows where
//! the copy reaches an exit or a host. Where an extern control with an
//! effect takes a map of the copy's type, the step ends with a call of it
//! that is given the copy (`Generator::show`), whose entries are then in
//! the run's events. In compiled code the harness checks the shape of a
//! tree where it prints one and where it releases one (oracle section
//! 16.45), so that a change that left a tree of another shape ends the run
//! otherwise, though nothing shows the tree.
//!
//! The step is written only where `Generator.changes` says so, in one
//! program of slice 5 in two, at two of three statements of phase 5 there,
//! and every choice of it comes from a random source of its own,
//! `Generator.edits`. A program in which the step is not written draws
//! nothing more from the other sources, so it is the program it was before
//! the step was written, and so are the explanations of its mutants in
//! `tests/audit/slice5.txt`.

use super::data::{Ctx, Kind, Spot, arm};
use super::{
    Binary, CallMode, Command, Expr, Generator, IntType, Know, MAX_HISTORIES, Range, Selector,
    Type, and_selector, bin, int, name,
};
use crate::typed::BorrowMode;

/// The literal positions of a seek.
const POSITIONS: [i128; 7] = [0, 1, 2, 3, 5, 9, 17];

/// The entries of a leaf of the native harness (`codegen::HARNESS_MAP_ORDER`).
const LEAF: i128 = 4;

impl Generator<'_> {
    /// `~c := clone(p)` of a map place `p`, and one to four changes to `c`;
    /// `false`, with nothing written, where no map is in scope.
    pub(super) fn change_map(&mut self, selector: &Selector, running: &[usize]) -> bool {
        let ctx = self.ctx(running);
        let spots = self.places(&ctx.env, &|ty| matches!(ty, Type::Map(_, _)));
        if spots.is_empty() {
            return false;
        }
        // A map that the run was given may hold more entries than a leaf of
        // the native harness; one that the program built holds a few. The
        // first are taken where there are any, and among them those of a type
        // that a host is shown.
        let long: Vec<Spot> = spots
            .iter()
            .filter(|spot| spot.length(&ctx.env).hi > LEAF)
            .cloned()
            .collect();
        let candidates = if long.is_empty() { spots } else { long };
        let shown: Vec<Spot> = candidates
            .iter()
            .filter(|spot| !self.showing(&spot.ty).is_empty())
            .cloned()
            .collect();
        let candidates = if shown.is_empty() { candidates } else { shown };
        let source = self.edits.pick(&candidates).clone();
        let know = self
            .lib()
            .place(&source.expr, &ctx.env, false)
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
        let target = Spot::name(&copy, &source.ty, true);
        for change in 0..1 + self.edits.below(4) {
            let running = self.running(selector);
            let live = self.scope().live.len();
            if running.is_empty() || live >= MAX_HISTORIES && running.len() > 2 {
                break;
            }
            let mut ctx = self.ctx(&running);
            ctx.lent.insert(copy.clone());
            // An insert first: one into a sorted array past a leaf makes it a
            // tree, whose leaves the removals then thin.
            match if change == 0 { 0 } else { self.edits.below(8) } {
                0 | 1 => {
                    self.insert_op(selector, &running, ctx, &target);
                }
                2..=4 => self.remove_found(selector, &running, &target),
                5 => {
                    self.pop_first_op(selector, &running, ctx, &target);
                }
                _ => self.seek_twice(selector, &running, &target),
            }
        }
        self.show(selector, &copy, &source.ty);
        true
    }

    /// Binds the value of the key that the payload name `key` of `entry_at`
    /// refers to, on the histories `taken` of `selector`: the key itself where
    /// its type is `copy`, a clone otherwise. Gives the name.
    fn read_key(&mut self, selector: &Selector, taken: &[usize], key: &str, ty: &Type) -> String {
        let value = if self.types.kind(ty) == Kind::Copy {
            name(key)
        } else {
            Expr::Clone(Box::new(name(key)))
        };
        let read = self.fresh("v");
        self.push(
            selector,
            Command::Bind {
                mutable: false,
                name: read.clone(),
                ty: Some(ty.clone()),
                value,
            },
        );
        let slot = self.slot(ty, false, self.types.top(ty));
        self.bind_name(taken, &read, &slot);
        read
    }

    /// The extern controls that may be called here and that are shown a value
    /// of the type `ty` through a borrow, in an event of the run.
    fn showing(&self, ty: &Type) -> Vec<super::Sig> {
        let takes = |param: &Type| matches!(param, Type::Ref(_, inner) if **inner == *ty);
        self.callees()
            .into_iter()
            .filter(|sig| extern_with_effect(sig) && sig.params.iter().any(|(_, p)| takes(p)))
            .collect()
    }

    /// A call of an extern control that is shown the map or the vector `copy`
    /// where there is one, three times in four: what the changes left in it is
    /// then part of the run's events, and in compiled code the shape of a tree
    /// is checked before it is printed.
    pub(super) fn show(&mut self, selector: &Selector, copy: &str, ty: &Type) {
        let showing = self.showing(ty);
        let running = self.running(selector);
        let live = self.scope().live.len();
        if showing.is_empty()
            || running.is_empty()
            || live >= MAX_HISTORIES && running.len() > 2
            || !self.edits.chance(3, 4)
        {
            return;
        }
        let callee = self.edits.pick(&showing).clone();
        self.offer = Some(copy.to_string());
        let faults = callee.faults;
        self.call_op(selector, &running, &callee, CallMode::Sync, faults);
        self.offer = None;
    }

    /// The name of [`Generator::offer`], as the operand of a parameter `&τ`
    /// or `&~τ` with the precondition `pre` on its length, where `τ` is its
    /// type and it may be lent so; it is then taken, and offered no more. A
    /// parameter of the type itself takes no offer: no generated extern
    /// control took a map of a copy's type by value in seeds 1 to 3,000.
    pub(super) fn take_offer(&mut self, ctx: &mut Ctx, ty: &Type, pre: Range) -> Option<Expr> {
        let offered = self.offer.clone()?;
        let slot = ctx.env.get(&offered)?.clone();
        let long = match &slot.know {
            Know::Sized(length) => length.lo >= pre.lo,
            _ => pre.lo <= 0,
        };
        if slot.gone || !long {
            return None;
        }
        let operand = match ty {
            Type::Ref(BorrowMode::Shared, inner)
                if **inner == slot.ty && !ctx.exclusive.contains(&offered) =>
            {
                ctx.lent.insert(offered.clone());
                Expr::Borrow(BorrowMode::Shared, Box::new(name(&offered)))
            }
            Type::Ref(BorrowMode::Exclusive, inner)
                if **inner == slot.ty
                    && slot.mutable
                    && slot.lent.is_none()
                    && !ctx.lent.contains(&offered) =>
            {
                ctx.lent.insert(offered.clone());
                ctx.exclusive.insert(offered.clone());
                ctx.changed.push(offered.clone());
                Expr::Borrow(BorrowMode::Exclusive, Box::new(name(&offered)))
            }
            _ => return None,
        };
        self.offer = None;
        Some(operand)
    }

    /// A position in the map `map`: a small literal, or a part of its length.
    fn position(&mut self, map: &str) -> Expr {
        let length = Expr::Len(Box::new(name(map)));
        match self.edits.below(4) {
            0 => bin(Binary::Divide, length, int(2)),
            1 => bin(Binary::Divide, length, int(3)),
            _ => int(*self.edits.pick(&POSITIONS)),
        }
    }

    /// `d : Δ entry_at(&m, at) ▸ item {k, v, n} │ finished`, with the
    /// position `n` after it bound where it gives an entry. Gives the site and
    /// the names of the key, the value and the position.
    fn entry_at(
        &mut self,
        selector: &Selector,
        running: &[usize],
        map: &Spot,
        at: Expr,
    ) -> (String, String, String, String) {
        let (key, value, next) = (self.fresh("v"), self.fresh("v"), self.fresh("v"));
        let lent = Expr::Borrow(BorrowMode::Shared, Box::new(map.expr.clone()));
        let arms = vec![arm("item", &[&key, &value, &next]), arm("finished", &[])];
        let site = self.operation(selector, "entry_at", vec![lent, at], arms);
        let usize_ty = Type::Int(IntType::Usize);
        let outcomes = running
            .iter()
            .map(|&index| {
                let env = self.scope().live[index].env.clone();
                let mut item = env.clone();
                let slot = self.slot(&usize_ty, false, self.types.top(&usize_ty));
                item.insert(next.clone(), slot);
                vec![Some(item), Some(env)]
            })
            .collect();
        self.split(selector, running, &site, &["item", "finished"], outcomes);
        (site, key, value, next)
    }

    /// The selector of the histories of `selector` on which the site `site`
    /// took the alternative `alternative`, and those histories.
    fn taken(&self, selector: &Selector, site: &str, alternative: &str) -> (Selector, Vec<usize>) {
        let arm = and_selector(
            selector,
            Selector::Atom(site.to_string(), alternative.to_string()),
        );
        let running = self.running(&arm);
        (arm, running)
    }

    /// A key that the map holds, found by its position, is removed.
    fn remove_found(&mut self, selector: &Selector, running: &[usize], map: &Spot) {
        let Type::Map(key_ty, _) = &map.ty else {
            return;
        };
        let key_ty = (**key_ty).clone();
        let at = self.position(&map.root());
        let (site, key, _, _) = self.entry_at(selector, running, map, at);
        let (found, taken) = self.taken(selector, &site, "item");
        if taken.is_empty() {
            return;
        }
        // The key is read out of the map before the map is lent again.
        let read = self.read_key(&found, &taken, &key, &key_ty);
        let mut ctx = self.ctx(&taken);
        ctx.lent.insert(map.root());
        let lent = Expr::Borrow(BorrowMode::Shared, Box::new(name(&read)));
        self.remove_op(&found, &taken, ctx, map, lent);
    }

    /// A seek and, where it gives an entry, the seek of the position after
    /// it, which the finger of the tree finds; the value of the second is
    /// read where its type is `copy`.
    fn seek_twice(&mut self, selector: &Selector, running: &[usize], map: &Spot) {
        let Type::Map(_, value_ty) = &map.ty else {
            return;
        };
        let value_ty = (**value_ty).clone();
        let at = self.position(&map.root());
        let (site, _, _, next) = self.entry_at(selector, running, map, at);
        let (found, taken) = self.taken(selector, &site, "item");
        if taken.is_empty() {
            return;
        }
        let (second, _, value, _) = self.entry_at(&found, &taken, map, name(&next));
        self.copy_out(&found, &second, "item", &value, &value_ty);
    }
}

/// Whether `sig` is an extern control with an effect, whose calls are
/// events of a run ([E-Extern]). A generated extern control that is not
/// async is named `eN`.
fn extern_with_effect(sig: &super::Sig) -> bool {
    sig.name.starts_with('e')
        && sig.name[1..].chars().all(|c| c.is_ascii_digit())
        && !sig.uses.is_empty()
}

impl Spot {
    /// The name at the root of the place.
    fn root(&self) -> String {
        match &self.expr {
            Expr::Name(root) => root.clone(),
            _ => unreachable!("a copy of a map is a name"),
        }
    }
}
