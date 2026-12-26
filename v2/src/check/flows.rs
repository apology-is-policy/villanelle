//! How the resources of a type go through each body of a program ([PL7] of
//! `docs/v2/core.md`, section 7.9): the question that the check of a policy
//! of this type answers, for its search and for the kernel.
//!
//! A place is found from the text alone, without regard for the history. A
//! name of borrow type has all the places that some binder of it may give it.

use super::policies::{Bodies, Kept};
use super::selector;
use super::skeletons::{around, atoms_of, inside, work_of};
use crate::facts::Solver;
use crate::flow::{
    Act, By, Flow, From, Given, How, Kind, Move, PlaceId, Runs, Slot, Spot, Step, To, Way,
};
use crate::typed::{
    Alternative, BodyId, BorrowMode, Command, ControlBody, ControlId, Expr, Operation, Parameter,
    Place, PlaceStep, PolicyEvent, Program, ResourceId, Type, VarId, VarRef,
};
use std::collections::{BTreeMap, BTreeSet};

/// A step from a value to a part of it that is followed.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
enum Part {
    /// A field of a struct or of a view.
    Field(usize),
    /// A field of a constructor of a variant, or of an alternative of a
    /// captured outcome or of the members of a set.
    Case(usize, usize),
}

type Path = Vec<Part>;

/// Where a value is.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
enum Region {
    /// This part of a name, or what is behind a borrow there.
    At(VarId, Path),
    /// Somewhere in a store.
    Store,
}

/// The types of a program, as one type of resource sees them.
struct Types<'p> {
    program: &'p Program,
    resource: ResourceId,
}

impl Types<'_> {
    /// The fields of a value, each with the step to it. A borrow and a
    /// store have none.
    fn fields(&self, ty: &Type) -> Vec<(Part, Type)> {
        let cases = |of: usize, fields: &[Parameter]| -> Vec<(Part, Type)> {
            let fields = fields.iter().enumerate();
            let fields = fields.map(|(at, field)| (Part::Case(of, at), field.ty.clone()));
            fields.collect()
        };
        let alternatives = |all: &[Alternative]| -> Vec<(Part, Type)> {
            let all = all.iter().enumerate();
            all.flat_map(|(of, with)| cases(of, &with.fields)).collect()
        };
        match ty {
            Type::Struct(id, _) => {
                let fields = self.program.structs[*id].fields.iter().enumerate();
                let fields = fields.map(|(at, field)| (Part::Field(at), field.ty.clone()));
                fields.collect()
            }
            Type::Variant(id, _) => {
                let all = self.program.variants[*id].constructors.iter().enumerate();
                all.flat_map(|(of, with)| cases(of, &with.fields)).collect()
            }
            Type::Outcome(id, _) => alternatives(&self.program.outcomes[*id].alternatives),
            Type::Tasks(id, _) => alternatives(&self.program.controls[*id].contract),
            _ => Vec::new(),
        }
    }

    /// The followed places in a value, through a borrow or not.
    fn paths(&self, ty: &Type) -> Vec<Path> {
        match ty {
            Type::Resource(id, _) if *id == self.resource => vec![Vec::new()],
            Type::Ref(_, to) => self.paths(to),
            _ => {
                let mut out = Vec::new();
                for (part, ty) in self.fields(ty) {
                    for mut path in self.paths(&ty) {
                        path.insert(0, part);
                        out.push(path);
                    }
                }
                out
            }
        }
    }

    /// Those that the value owns.
    fn owned(&self, ty: &Type) -> Vec<Path> {
        let mut paths = self.paths(ty);
        paths.retain(|path| self.how(ty, path) == How::ByValue);
        paths
    }

    /// How a place in a value of this type is given to whom the value is.
    fn how(&self, ty: &Type, path: &[Part]) -> How {
        let mut how = How::ByValue;
        let mut ty = ty.clone();
        let mut path = path.iter();
        loop {
            while let Type::Ref(mode, to) = ty {
                how = match (how, mode) {
                    (How::Shared, _) | (_, BorrowMode::Shared) => How::Shared,
                    _ => How::Exclusive,
                };
                ty = *to;
            }
            let Some(part) = path.next() else {
                return how;
            };
            ty = self.part(&ty, *part);
        }
    }

    fn part(&self, ty: &Type, part: Part) -> Type {
        let mut fields = self.fields(ty).into_iter();
        let found = fields.find(|(at, _)| *at == part);
        found.expect("a part of this type").1
    }

    /// Whether a resource can be anywhere in a value of this type.
    fn holds(&self, ty: &Type) -> bool {
        self.occurs(
            ty,
            &mut Vec::new(),
            &|ty| matches!(ty, Type::Resource(id, _) if *id == self.resource),
        )
    }

    /// Whether one can be in a store there.
    fn has_store(&self, ty: &Type) -> bool {
        match ty {
            Type::Vector(to) | Type::Box(to) | Type::Cell(to) => self.holds(to),
            Type::Map(key, value) => self.holds(key) || self.holds(value),
            Type::Ref(_, to) => self.has_store(to),
            _ => self.fields(ty).iter().any(|(_, ty)| self.has_store(ty)),
        }
    }

    /// Whether a part of a value of this type, at any depth, is as `is` says.
    fn occurs(&self, ty: &Type, seen: &mut Vec<Type>, is: &dyn Fn(&Type) -> bool) -> bool {
        if is(ty) {
            return true;
        }
        match ty {
            Type::Ref(_, to) | Type::Vector(to) | Type::Box(to) | Type::Cell(to) => {
                self.occurs(to, seen, is)
            }
            Type::Map(key, value) => self.occurs(key, seen, is) || self.occurs(value, seen, is),
            _ => {
                if seen.contains(ty) {
                    return false;
                }
                seen.push(ty.clone());
                let mut fields = self.fields(ty).into_iter();
                fields.any(|(_, ty)| self.occurs(&ty, seen, is))
            }
        }
    }

    /// The borrows in a value whose referent can hold a resource, each with
    /// the type of this referent.
    fn borrows(&self, ty: &Type) -> Vec<(Path, Type)> {
        match ty {
            Type::Ref(_, to) => {
                let to = (**to).clone();
                let holds = self.holds(&to);
                holds.then(|| (Vec::new(), to)).into_iter().collect()
            }
            _ => {
                let mut out = Vec::new();
                for (part, ty) in self.fields(ty) {
                    for (mut path, to) in self.borrows(&ty) {
                        path.insert(0, part);
                        out.push((path, to));
                    }
                }
                out
            }
        }
    }
}

/// The flows of the bodies of a program for one type of resource, by the
/// numbers that the skeletons have.
#[derive(Default)]
pub(super) struct Flows {
    pub(super) bodies: BTreeMap<usize, Flow>,
    /// The statement of each step, by body and block.
    pub(super) places: BTreeMap<usize, Vec<Vec<usize>>>,
    /// The block around each block of a body.
    pub(super) parents: BTreeMap<usize, Vec<Option<usize>>>,
}

/// Writes them. A body that has no skeleton has none.
pub(super) fn of(
    program: &Program,
    resource: ResourceId,
    templates: &[ControlId],
    boundary_may_fault: &[bool],
    bodies: &Bodies,
    kept: &BTreeMap<usize, Kept>,
    solvers: &mut [Solver],
) -> Flows {
    let types = Types { program, resource };
    let mut out = Flows::default();
    let mut write =
        |number, name: String, tables: usize, parameters: Parameters, body: &ControlBody| {
            let parents = body.bodies.iter().map(|block| block.parent).collect();
            let mut writer = Writer {
                types: &types,
                boundary_may_fault,
                parameters: parameters.types.len(),
                body,
                kept: &kept[&tables],
                refers: BTreeMap::new(),
                places: vec![Spot::default()],
                named: BTreeMap::new(),
                lent: BTreeMap::new(),
            };
            let (flow, places) = writer.flow(name, tables, parameters, &mut solvers[tables]);
            out.bodies.insert(number, flow);
            out.places.insert(number, places);
            out.parents.insert(number, parents);
        };
    for (id, control) in program.controls.iter().enumerate() {
        let template = templates[id];
        if let (Some(body), Some(tables)) = (&control.body, bodies.controls[template])
            && !control.takes_callable()
        {
            let name = program.controls[template].name.clone();
            let parameters = Parameters {
                kind: Kind::Control,
                of: Some(id),
                types: control.parameters.iter().map(|one| &one.ty).collect(),
            };
            write(id, name, tables, parameters, body);
        }
    }
    for (id, boundary) in program.boundaries.iter().enumerate() {
        let (number, tables) = (work_of(program, id), bodies.boundaries[id]);
        let all: Vec<&Type> = boundary.parameters.iter().map(|one| &one.ty).collect();
        let retained = boundary.retains.iter().map(|&at| all[at]).collect();
        let work = Parameters {
            kind: Kind::Work,
            of: None,
            types: all,
        };
        write(number, boundary.name.clone(), tables, work, &boundary.body);
        let name = format!("{} contingency", boundary.name);
        let contingency = Parameters {
            kind: Kind::Contingency,
            of: None,
            types: retained,
        };
        let body = &boundary.contingency;
        write(number + 1, name, tables + 1, contingency, body);
    }
    out
}

/// The parameters of a body, which are its first names.
struct Parameters<'p> {
    /// The control, where it is the body of one.
    of: Option<ControlId>,
    kind: Kind,
    types: Vec<&'p Type>,
}

/// Writes the flow of one body.
struct Writer<'a> {
    types: &'a Types<'a>,
    boundary_may_fault: &'a [bool],
    /// The number of the names that are parameters.
    parameters: usize,
    body: &'a ControlBody,
    kept: &'a Kept,
    /// What each borrow in a name that is no parameter may refer to.
    refers: BTreeMap<(VarId, Path), BTreeSet<Region>>,
    places: Vec<Spot>,
    named: BTreeMap<(VarId, Path), PlaceId>,
    /// For each set, the places that its members are lent, each with the
    /// one that it is until the set is drained.
    lent: BTreeMap<VarId, BTreeMap<PlaceId, PlaceId>>,
}

/// Where the fields of a payload go: a name for each.
enum Names<'a> {
    /// The payload names of an alternative.
    Bound(&'a [VarId]),
    /// The captured outcome, at this alternative.
    Captured(VarId, usize),
}

impl Names<'_> {
    /// The name that holds the field `at`, and the part of it that the field
    /// is.
    fn of(&self, at: usize) -> (VarId, Path) {
        match self {
            Names::Bound(names) => (names[at], Vec::new()),
            Names::Captured(name, alternative) => (*name, vec![Part::Case(*alternative, at)]),
        }
    }
}

impl<'a> Writer<'a> {
    fn flow(
        &mut self,
        name: String,
        tables: usize,
        parameters: Parameters,
        solver: &mut Solver,
    ) -> (Flow, Vec<Vec<usize>>) {
        let mut slots = Vec::new();
        for (at, ty) in parameters.types.iter().enumerate() {
            for path in self.types.paths(ty) {
                let is_whole = matches!(ty, Type::Resource(..));
                let event = parameters.of.filter(|_| is_whole);
                slots.push(Slot {
                    place: self.place(at, path),
                    event: event.map(|id| PolicyEvent::Given(id, at)),
                });
            }
        }
        while self.bind_borrows() {}
        // The sets know what their members are lent before one is drained.
        for command in self.commands() {
            self.spawned(command);
        }
        let blocks = (0..self.body.bodies.len()).map(|block| self.block(block, solver));
        let (blocks, statements) = blocks.unzip();
        let flow = Flow {
            name,
            tables,
            kind: parameters.kind,
            slots,
            given_stores: parameters.types.iter().any(|ty| self.types.has_store(ty)),
            runs: self.runs(),
            blocks,
            places: std::mem::take(&mut self.places),
        };
        (flow, statements)
    }

    fn commands(&self) -> impl Iterator<Item = &'a Command> + use<'a> {
        let blocks = self.body.bodies.iter();
        let statements = blocks.flat_map(|block| &block.statements);
        statements.map(|statement| &statement.command)
    }

    /// The bodies that are entered.
    fn runs(&self) -> BTreeSet<usize> {
        let program = self.types.program;
        let mut out = BTreeSet::new();
        for command in self.commands() {
            match command {
                Command::Capture { operation, .. }
                | Command::Decide {
                    op_kind: operation, ..
                } => match operation {
                    Operation::Control(id)
                    | Operation::AwaitControl(id)
                    | Operation::RunControl(id) => {
                        out.insert(*id);
                    }
                    _ => {}
                },
                Command::Spawn { control, .. } => {
                    out.insert(*control);
                }
                Command::Supervise { boundary, .. } => {
                    let work = work_of(program, *boundary);
                    out.extend([work, work + 1]);
                }
                _ => {}
            }
        }
        out.retain(|id| {
            let control = program.controls.get(*id);
            control.is_none_or(|control| control.body.is_some())
        });
        out
    }

    fn ty(&self, name: VarId) -> &'a Type {
        &self.body.vars[name].ty
    }

    fn is_parameter(&self, name: VarId) -> bool {
        name < self.parameters
    }

    /// The followed place at this part of a name.
    fn place(&mut self, name: VarId, path: Path) -> PlaceId {
        if let Some(place) = self.named.get(&(name, path.clone())) {
            return *place;
        }
        let is_behind = self.types.how(self.ty(name), &path) != How::ByValue;
        let is_parameter = self.is_parameter(name);
        let place = self.places.len();
        self.places.push(Spot {
            scope: (!is_behind || !is_parameter).then_some(self.body.vars[name].body),
            in_store: is_behind && !is_parameter,
            lent: None,
        });
        self.named.insert((name, path), place);
        place
    }

    // What borrows refer to.

    /// What the borrow at this part of a name refers to. Where that lies in a
    /// store, it is followed as what is behind this name.
    fn behind(&self, name: VarId, path: &[Part]) -> BTreeSet<Region> {
        let own = Region::At(name, path.to_vec());
        if self.is_parameter(name) {
            return BTreeSet::from([own]);
        }
        let refers = self.refers.get(&(name, path.to_vec()));
        let refers = refers.into_iter().flatten();
        refers
            .map(|region| match region {
                Region::Store => own.clone(),
                Region::At(..) => region.clone(),
            })
            .collect()
    }

    /// The followed place at this part of a name, or the places that it can
    /// be where a borrow is on the way.
    fn reach(&self, name: VarId, path: &[Part]) -> BTreeSet<Region> {
        let mut ty = self.ty(name).clone();
        for at in 0..=path.len() {
            if let Type::Ref(..) = ty {
                let mut out = BTreeSet::new();
                for region in self.behind(name, &path[..at]) {
                    let Region::At(name, mut place) = region else {
                        unreachable!("a place behind a name");
                    };
                    place.extend(&path[at..]);
                    out.insert(Region::At(name, place));
                }
                return out;
            }
            if let Some(part) = path.get(at) {
                ty = self.types.part(&ty, *part);
            }
        }
        BTreeSet::from([Region::At(name, path.to_vec())])
    }

    /// The part `path` of what is at `region`.
    fn extend(&self, region: &Region, path: &[Part]) -> BTreeSet<Region> {
        let Region::At(name, at) = region else {
            return BTreeSet::from([Region::Store]);
        };
        let mut at = at.clone();
        at.extend(path);
        self.reach(*name, &at)
    }

    /// Where a place is that is lent.
    fn locate(&self, place: &Place) -> BTreeSet<Region> {
        let mut path = Vec::new();
        for step in &place.steps {
            match step {
                PlaceStep::Field(_, at, _) => path.push(Part::Field(*at)),
                PlaceStep::Index(..)
                | PlaceStep::Unbox(_)
                | PlaceStep::Range(..)
                | PlaceStep::Open(_) => return BTreeSet::from([Region::Store]),
                PlaceStep::Bytes => return BTreeSet::new(),
            }
        }
        self.reach(place.root, &path)
    }

    /// Whether this is what a borrow refers to in a store.
    fn is_window(&self, region: &Region) -> bool {
        match region {
            Region::Store => false,
            Region::At(name, path) => {
                !self.is_parameter(*name) && self.types.how(self.ty(*name), path) != How::ByValue
            }
        }
    }

    /// What a name that is given `value` can refer to by the borrow at this
    /// part of it.
    fn points(&self, value: &Expr, path: &[Part]) -> BTreeSet<Region> {
        match value {
            Expr::Struct(_, fields, _) => match path.split_first() {
                Some((Part::Field(at), rest)) => self.points(&fields[*at], rest),
                _ => BTreeSet::new(),
            },
            Expr::Move(value, _) => self.points(value, path),
            Expr::Borrow(_, place, _) => {
                let mut out = self.locate(place);
                // The name can outlive the one that it is borrowed through.
                if out.iter().any(|region| self.is_window(region)) {
                    out.insert(Region::Store);
                }
                out
            }
            _ => match self.part_of_name(value) {
                Some((name, mut at)) => {
                    at.extend(path);
                    if self.is_parameter(name) {
                        return BTreeSet::from([Region::At(name, at)]);
                    }
                    self.refers.get(&(name, at)).cloned().unwrap_or_default()
                }
                None => BTreeSet::new(),
            },
        }
    }

    /// The part of a name that an expression reads.
    fn part_of_name(&self, value: &Expr) -> Option<(VarId, Path)> {
        match value {
            Expr::Var(VarRef::Local(name), _) => Some((*name, Vec::new())),
            Expr::Var(VarRef::Parameter(at), _) => Some((*at, Vec::new())),
            Expr::Move(value, _) => self.part_of_name(value),
            Expr::Field(value, _, at, _) => {
                let (name, mut path) = self.part_of_name(value)?;
                path.push(Part::Field(*at));
                Some((name, path))
            }
            _ => None,
        }
    }

    /// The places of the type `of` in what is at `region` and has the type
    /// `ty`.
    fn within(&self, region: &Region, ty: &Type, of: &Type, out: &mut BTreeSet<Region>) {
        if ty == of {
            out.insert(region.clone());
        }
        let Region::At(name, path) = region else {
            if self.types.occurs(ty, &mut Vec::new(), &|ty| ty == of) {
                out.insert(Region::Store);
            }
            return;
        };
        match ty {
            Type::Ref(_, to) => {
                let raw = Expr::Var(VarRef::Local(*name), self.ty(*name).clone());
                for region in self.points(&raw, path) {
                    self.within(&region, to, of, out);
                }
            }
            Type::Vector(to) | Type::Box(to) | Type::Cell(to) => {
                self.within(&Region::Store, to, of, out);
            }
            Type::Map(key, value) => {
                self.within(&Region::Store, key, of, out);
                self.within(&Region::Store, value, of, out);
            }
            _ => {
                for (part, ty) in self.types.fields(ty) {
                    let mut path = path.clone();
                    path.push(part);
                    self.within(&Region::At(*name, path), &ty, of, out);
                }
            }
        }
    }

    /// What the borrows in the payload field `field` of an operation can
    /// refer to, which was given `arguments` for `parameters`.
    fn lends(
        &self,
        field: &Parameter,
        parameters: &[Type],
        arguments: &[Expr],
    ) -> Vec<(Path, BTreeSet<Region>)> {
        let mut out = Vec::new();
        for (path, of) in self.types.borrows(&field.ty) {
            let mut regions = BTreeSet::new();
            for &origin in field.origins.iter().chain(&field.held) {
                for (at, to) in self.types.borrows(&parameters[origin]) {
                    for region in self.points(&arguments[origin], &at) {
                        self.within(&region, &to, &of, &mut regions);
                    }
                }
            }
            out.push((path, regions));
        }
        out
    }

    /// Adds what a name can refer to. Whether it could not before.
    fn refer(&mut self, name: VarId, path: Path, regions: BTreeSet<Region>) -> bool {
        let known = self.refers.entry((name, path)).or_default();
        let count = known.len();
        known.extend(regions);
        known.len() > count
    }

    /// One pass over the statements that give a name a borrow. Whether it
    /// found something new.
    fn bind_borrows(&mut self) -> bool {
        let mut changed = false;
        for block in 0..self.body.bodies.len() {
            for statement in &self.body.bodies[block].statements {
                changed |= self.bind(block, &statement.command);
            }
        }
        changed
    }

    fn bind(&mut self, block: BodyId, command: &'a Command) -> bool {
        let mut changed = false;
        let mut name = |writer: &mut Self, name: VarId, value: &Expr| {
            for (path, _) in writer.types.borrows(writer.ty(name)) {
                let regions = writer.points(value, &path);
                changed |= writer.refer(name, path, regions);
            }
        };
        match command {
            Command::Bind { var, value } | Command::Assign { var, value } => {
                name(self, *var, value);
            }
            Command::Unpack { vars, value, .. } => {
                for (at, var) in vars.iter().enumerate() {
                    for (path, _) in self.types.borrows(self.ty(*var)) {
                        let mut from = vec![Part::Field(at)];
                        from.extend(&path);
                        let regions = self.points(value, &from);
                        changed |= self.refer(*var, path, regions);
                    }
                }
            }
            Command::Loop { body, initial, .. } => {
                for (var, value) in self.head(*body).iter().zip(initial) {
                    name(self, *var, value);
                }
            }
            Command::Again { body, arguments } => {
                for (var, value) in self.head(*body).iter().zip(arguments) {
                    name(self, *var, value);
                }
            }
            Command::Leave {
                alternative,
                payload,
            } => {
                for (var, value) in self.left(block, *alternative).iter().zip(payload) {
                    name(self, *var, value);
                }
            }
            Command::Decide {
                op_kind,
                arguments,
                arms,
                ..
            } => {
                for arm in arms {
                    changed |= self.bind_payload(op_kind, arguments, arm.alternative, &arm.vars);
                }
            }
            Command::First { operands, .. } => {
                for one in operands {
                    for arm in &one.arms {
                        let (with, vars) = (arm.alternative, &arm.vars);
                        changed |= self.bind_payload(&one.op_kind, &one.arguments, with, vars);
                    }
                }
            }
            _ => {}
        }
        changed
    }

    /// The payload names of one alternative of an operation.
    fn bind_payload(
        &mut self,
        operation: &Operation,
        arguments: &[Expr],
        alternative: usize,
        names: &[VarId],
    ) -> bool {
        if names
            .iter()
            .all(|name| self.types.borrows(self.ty(*name)).is_empty())
        {
            return false;
        }
        let program = self.types.program;
        let contract = operation.contract(program);
        let mut changed = false;
        let fields = contract[alternative].fields.iter().enumerate();
        for ((at, field), name) in fields.zip(names) {
            let lent = match operation {
                Operation::Control(id)
                | Operation::AwaitControl(id)
                | Operation::RunControl(id) => {
                    let parameters = program.controls[*id].parameters.iter();
                    let parameters: Vec<Type> = parameters.map(|one| one.ty.clone()).collect();
                    self.lends(field, &parameters, arguments)
                }
                // The borrow is of one that some member was lent.
                Operation::AwaitNext(set, id) => {
                    let parameters = program.controls[*id].parameters.iter();
                    let parameters: Vec<Type> = parameters.map(|one| one.ty.clone()).collect();
                    let spawned = self.commands().filter_map(|command| match command {
                        Command::Spawn {
                            arguments,
                            set: into,
                            ..
                        } if into == set => Some(arguments),
                        _ => None,
                    });
                    spawned
                        .flat_map(|arguments| self.lends(field, &parameters, arguments))
                        .collect()
                }
                Operation::Variant { id, .. } => {
                    let part = Part::Case(alternative, at);
                    let ty = &program.variants[*id].constructors[alternative].fields[at].ty;
                    let mut regions = BTreeSet::new();
                    for region in self.points(&arguments[0], &[]) {
                        // A box is lent as the value inside it, which is in a
                        // store.
                        regions.extend(match (region, ty) {
                            (Region::At(..), Type::Box(_)) => BTreeSet::from([Region::Store]),
                            (region, _) => self.extend(&region, &[part]),
                        });
                    }
                    let borrows = self.types.borrows(&field.ty).into_iter();
                    borrows.map(|(path, _)| (path, regions.clone())).collect()
                }
                // What is lent of a vector or a map is an element of it.
                Operation::Builtin { .. } => {
                    let borrows = self.types.borrows(&field.ty).into_iter();
                    let store = |(path, _)| (path, BTreeSet::from([Region::Store]));
                    borrows.map(store).collect()
                }
                Operation::AwaitTake { .. }
                | Operation::Outcome(_)
                | Operation::Parameter { .. } => Vec::new(),
            };
            for (path, regions) in lent {
                changed |= self.refer(*name, path, regions);
            }
        }
        changed
    }

    /// The parameters of a loop.
    fn head(&self, block: BodyId) -> &'a [VarId] {
        let head = self.body.bodies[block].head.as_ref();
        &head.expect("the body of a loop").parameters
    }

    /// The names that `□` with this alternative in `block` gives its payload
    /// to.
    fn left(&self, mut block: BodyId, alternative: usize) -> &'a [VarId] {
        while self.body.bodies[block].head.is_none() {
            block = self.body.bodies[block].parent.expect("`□` in a loop");
        }
        let mut loops = self.commands().filter_map(|command| match command {
            Command::Loop { body, arms, .. } if *body == block => Some(arms),
            _ => None,
        });
        &loops.next().expect("the loop of this body")[alternative]
    }

    // What the statements do.

    fn from(&mut self, region: Region) -> From {
        match region {
            Region::Store => From::Store,
            Region::At(name, path) => From::Place(self.place(name, path)),
        }
    }

    /// Where a resource comes from that is this part of a value, which is
    /// consumed.
    fn source(&mut self, value: &Expr, path: &[Part]) -> Option<From> {
        // A decision takes the value in a box apart, which is in a store.
        if !path.is_empty() && matches!(value.ty(), Type::Box(_)) {
            return Some(From::Store);
        }
        match (value, path.split_first()) {
            (Expr::Struct(_, fields, _), Some((Part::Field(at), rest))) => {
                self.source(&fields[*at], rest)
            }
            (Expr::Variant(_, of, fields, _), Some((Part::Case(with, at), rest))) => {
                let is_this = of == with;
                is_this.then(|| self.source(&fields[*at], rest)).flatten()
            }
            (Expr::Move(value, _), _) => self.source(value, path),
            (Expr::Var(..), _) => {
                let (name, _) = self.part_of_name(value)?;
                Some(From::Place(self.place(name, path.to_vec())))
            }
            (Expr::Contents(..) | Expr::Unbox(..), _) => Some(From::Store),
            _ => None,
        }
    }

    /// The resources that an operand puts into a store.
    fn stored(&mut self, value: &Expr, moves: &mut Vec<Move>) {
        match value {
            Expr::Struct(_, fields, _) | Expr::Variant(_, _, fields, _) => {
                for field in fields {
                    self.stored(field, moves);
                }
            }
            Expr::Move(value, _) => self.stored(value, moves),
            Expr::Vector(elements, _) => {
                for element in elements {
                    self.put(element, moves);
                }
            }
            Expr::Box(value, _) | Expr::Cell(value, _) => self.put(value, moves),
            _ => {}
        }
    }

    /// Every resource of a value goes into a store.
    fn put(&mut self, value: &Expr, moves: &mut Vec<Move>) {
        for path in self.types.owned(&value.ty()) {
            if let Some(from) = self.source(value, &path) {
                let to = To::Store;
                moves.push(Move { from, to });
            }
        }
        self.stored(value, moves);
    }

    /// `value` is bound to `name`.
    fn give(&mut self, name: VarId, value: &Expr, moves: &mut Vec<Move>) {
        for path in self.types.owned(self.ty(name)) {
            if let Some(from) = self.source(value, &path) {
                let to = To::Place(self.place(name, path));
                moves.push(Move { from, to });
            }
        }
        self.stored(value, moves);
        self.open(name, moves);
    }

    /// The name is bound: what it refers to in a store is followed from here
    /// on.
    fn open(&mut self, name: VarId, moves: &mut Vec<Move>) {
        for (at, to) in self.types.borrows(self.ty(name)) {
            let refers = self.refers.get(&(name, at.clone()));
            if !refers.is_some_and(|regions| regions.contains(&Region::Store)) {
                continue;
            }
            for path in self.types.paths(&to) {
                let mut at = at.clone();
                at.extend(path);
                let (from, to) = (From::Store, To::Place(self.place(name, at)));
                moves.push(Move { from, to });
            }
        }
    }

    /// What an operation is given in its parameters, by the slots of the body
    /// that it enters.
    fn given(
        &mut self,
        of: Option<ControlId>,
        parameters: &[Parameter],
        arguments: &[Expr],
        moves: &mut Vec<Move>,
    ) -> Vec<Given> {
        let (mut out, mut slot) = (Vec::new(), 0);
        for (at, (parameter, argument)) in parameters.iter().zip(arguments).enumerate() {
            let is_whole = matches!(parameter.ty.deref_type(), Type::Resource(..));
            let event = of.filter(|_| is_whole);
            for path in self.types.paths(&parameter.ty) {
                let how = self.types.how(&parameter.ty, &path);
                let from: Vec<From> = if how == How::ByValue {
                    self.source(argument, &path).into_iter().collect()
                } else {
                    let regions = self.lent(argument, &path);
                    regions
                        .into_iter()
                        .map(|region| self.from(region))
                        .collect()
                };
                if !from.is_empty() {
                    out.push(Given {
                        slot,
                        event: event.map(|id| PolicyEvent::Given(id, at)),
                        from,
                        how,
                    });
                }
                slot += 1;
            }
            self.stored(argument, moves);
        }
        out
    }

    /// What is at this part of an operand, on the way to which there is a
    /// borrow.
    fn lent(&self, value: &Expr, path: &[Part]) -> BTreeSet<Region> {
        match value {
            Expr::Struct(_, fields, _) => match path.split_first() {
                Some((Part::Field(at), rest)) => self.lent(&fields[*at], rest),
                _ => BTreeSet::new(),
            },
            Expr::Move(value, _) => self.lent(value, path),
            Expr::Borrow(_, place, _) => {
                let regions = self.locate(place).into_iter();
                regions
                    .flat_map(|region| self.extend(&region, path))
                    .collect()
            }
            _ => match self.part_of_name(value) {
                Some((name, mut at)) => {
                    at.extend(path);
                    self.reach(name, &at)
                }
                None => BTreeSet::new(),
            },
        }
    }

    /// The places of the payload of one alternative.
    fn payload(&mut self, fields: &[Parameter], names: &Names) -> Vec<To> {
        let mut out = Vec::new();
        for (at, field) in fields.iter().enumerate() {
            for path in self.types.owned(&field.ty) {
                let (name, mut place) = names.of(at);
                place.extend(path);
                out.push(To::Place(self.place(name, place)));
            }
        }
        out
    }

    /// The names of one alternative are bound.
    fn opened(&mut self, names: &Names) -> Vec<Move> {
        let mut moves = Vec::new();
        if let Names::Bound(names) = names {
            for name in *names {
                self.open(*name, &mut moves);
            }
        }
        moves
    }

    /// An operation, whose alternatives have these atoms and names.
    fn operation(
        &mut self,
        operation: &Operation,
        arguments: &[Expr],
        atoms: &[Option<usize>],
        names: &[Names],
        moves: &mut Vec<Move>,
    ) -> Runs {
        let program = self.types.program;
        let contract = operation.contract(program);
        let mut ways: Vec<Way> = Vec::new();
        for (with, (atom, names)) in contract.iter().zip(atoms.iter().zip(names)) {
            // The `cancelled` of an operand binds nothing.
            let is_listed = atom.is_some();
            ways.push(Way {
                atom: *atom,
                moves: self.opened(names),
                payload: if is_listed {
                    self.payload(&with.fields, names)
                } else {
                    Vec::new()
                },
                ..Way::default()
            });
        }
        let mut runs = Runs {
            given: Vec::new(),
            by: By::Itself,
            ways,
            faults: false,
        };
        match operation {
            Operation::Control(id) | Operation::AwaitControl(id) | Operation::RunControl(id) => {
                let control = &program.controls[*id];
                runs.given = self.given(Some(*id), &control.parameters, arguments, moves);
                runs.faults = control.faults;
                if control.body.is_some() {
                    runs.by = By::Body(*id);
                    return runs;
                }
                runs.by = By::Host;
                // It is given a store by value, and gives back what is there.
                let is_given_store = control
                    .parameters
                    .iter()
                    .any(|one| !matches!(one.ty, Type::Ref(..)) && self.types.has_store(&one.ty));
                for (way, with) in runs.ways.iter_mut().zip(&contract) {
                    let stores = with.fields.iter().filter(|field| {
                        !matches!(field.ty, Type::Ref(..)) && self.types.has_store(&field.ty)
                    });
                    way.payload.extend(stores.map(|_| To::Store));
                    for &to in &way.payload {
                        way.moves.push(Move {
                            from: From::New,
                            to,
                        });
                        if is_given_store {
                            let from = From::Store;
                            way.moves.push(Move { from, to });
                        }
                    }
                }
            }
            // What it is given by value goes into a collection, and what it
            // gives comes from one.
            Operation::Builtin { .. } => {
                for argument in arguments {
                    self.put(argument, moves);
                }
                for way in &mut runs.ways {
                    for to in std::mem::take(&mut way.payload) {
                        let from = From::Store;
                        way.moves.push(Move { from, to });
                    }
                }
            }
            // The value is taken apart.
            Operation::Outcome(_) | Operation::Variant { borrow: None, .. } => {
                for (of, way) in runs.ways.iter_mut().enumerate() {
                    let mut to = std::mem::take(&mut way.payload).into_iter();
                    for (at, field) in contract[of].fields.iter().enumerate() {
                        for path in self.types.owned(&field.ty) {
                            let mut part = vec![Part::Case(of, at)];
                            part.extend(path);
                            let to = to.next().expect("a place of the payload");
                            if let Some(from) = self.source(&arguments[0], &part) {
                                way.moves.push(Move { from, to });
                            }
                        }
                    }
                }
                self.stored(&arguments[0], moves);
            }
            Operation::AwaitNext(set, _) => {
                let last = runs.ways.len() - 1;
                for (of, way) in runs.ways.iter_mut().enumerate() {
                    if of == last {
                        let lent = self.lent.get(set).into_iter().flatten();
                        way.back = lent.map(|(_, while_lent)| *while_lent).collect();
                        continue;
                    }
                    way.shares = true;
                    let mut to = std::mem::take(&mut way.payload).into_iter();
                    for (at, field) in contract[of].fields.iter().enumerate() {
                        for path in self.types.owned(&field.ty) {
                            let mut part = vec![Part::Case(of, at)];
                            part.extend(path);
                            let from = From::Place(self.place(*set, part));
                            let to = to.next().expect("a place of the payload");
                            way.moves.push(Move { from, to });
                        }
                    }
                }
            }
            Operation::Variant { .. } | Operation::AwaitTake { .. } => {}
            Operation::Parameter { .. } => {
                unreachable!("a parameter of control type in the closed program")
            }
        }
        runs
    }

    /// `spawn`: what the member is given, and the places of the set that it
    /// is lent.
    fn spawned(&mut self, command: &Command) -> Option<(Act, Vec<Move>)> {
        let Command::Spawn {
            control: id,
            arguments,
            set,
        } = command
        else {
            return None;
        };
        let control = &self.types.program.controls[*id];
        let mut moves = Vec::new();
        let given = self.given(Some(*id), &control.parameters, arguments, &mut moves);
        let mut lent = BTreeMap::new();
        for one in given.iter().filter(|one| one.how == How::Exclusive) {
            for from in &one.from {
                if let From::Place(place) = *from {
                    lent.insert(place, self.while_lent(*set, place));
                }
            }
        }
        let contract = control.contract.iter().enumerate();
        let payload = contract
            .map(|(with, one)| self.payload(&one.fields, &Names::Captured(*set, with)))
            .collect();
        let act = Act::Spawn {
            body: *id,
            given,
            payload,
            lent,
        };
        Some((act, moves))
    }

    /// The place that `place` is while a member of `set` has it.
    fn while_lent(&mut self, set: VarId, place: PlaceId) -> PlaceId {
        let next = self.places.len();
        let lent = self.lent.entry(set).or_default();
        let while_lent = *lent.entry(place).or_insert(next);
        if while_lent == next {
            self.places.push(Spot {
                scope: Some(self.body.vars[set].body),
                in_store: false,
                lent: Some(place),
            });
        }
        while_lent
    }

    /// The steps of a block, and the statement of each.
    fn block(&mut self, block: BodyId, solver: &mut Solver) -> (Vec<Step>, Vec<usize>) {
        let mut steps = Vec::new();
        let mut places = Vec::new();
        for (index, statement) in self.body.bodies[block].statements.iter().enumerate() {
            let mut moves = Vec::new();
            let act = self.act(&statement.command, (block, index), &mut moves);
            if act == Act::Go && moves.is_empty() {
                continue;
            }
            steps.push(Step {
                line: statement.line,
                guard: selector(solver, &self.kept.site_atoms, &statement.selector),
                moves,
                act,
            });
            places.push(index);
        }
        (steps, places)
    }

    fn act(&mut self, command: &'a Command, place: (BodyId, usize), moves: &mut Vec<Move>) -> Act {
        let kept = self.kept;
        match command {
            Command::Bind { var, value } | Command::Assign { var, value } => {
                self.give(*var, value, moves);
                Act::Go
            }
            Command::Unpack { vars, value, .. } => {
                for (at, var) in vars.iter().enumerate() {
                    for path in self.types.owned(self.ty(*var)) {
                        let mut part = vec![Part::Field(at)];
                        part.extend(&path);
                        if let Some(from) = self.source(value, &part) {
                            let to = To::Place(self.place(*var, path));
                            moves.push(Move { from, to });
                        }
                    }
                    self.open(*var, moves);
                }
                self.stored(value, moves);
                Act::Go
            }
            Command::AssignPlace { .. }
            | Command::Oblige(_)
            | Command::Test { .. }
            | Command::Cancel { .. } => Act::Go,
            Command::Capture {
                var,
                operation,
                arguments,
                ..
            } => {
                let atoms: Vec<Option<usize>> = kept.capture_atoms[&place]
                    .iter()
                    .copied()
                    .map(Some)
                    .collect();
                let names = (0..atoms.len()).map(|with| Names::Captured(*var, with));
                let names: Vec<Names> = names.collect();
                let runs = self.operation(operation, arguments, &atoms, &names, moves);
                self.ran(operation, runs, place)
            }
            Command::Decide {
                site,
                op_kind,
                arguments,
                arms,
                ..
            } => {
                let atoms = atoms_of(arms, &kept.site_atoms[*site], arms.len());
                let names = names_of(arms, atoms.len());
                let runs = self.operation(op_kind, arguments, &atoms, &names, moves);
                self.ran(op_kind, runs, place)
            }
            Command::First { site, operands, .. } => {
                let mut all = Vec::new();
                for one in operands {
                    let count = one.op_kind.contract(self.types.program).len();
                    let atoms = atoms_of(&one.arms, &kept.site_atoms[one.site], count);
                    let names = names_of(&one.arms, count);
                    let (operation, given) = (&one.op_kind, &one.arguments);
                    all.push(self.operation(operation, given, &atoms, &names, moves));
                }
                let cancelled = kept.site_atoms[*site][0];
                Act::Await(all, Some(cancelled), around(kept, place))
            }
            Command::Spawn { .. } => {
                let (act, puts) = self.spawned(command).expect("a `spawn`");
                moves.extend(puts);
                act
            }
            Command::Supervise {
                boundary,
                arguments,
            } => {
                let program = self.types.program;
                let work = work_of(program, *boundary);
                let faults = self.boundary_may_fault[*boundary];
                let boundary = &program.boundaries[*boundary];
                let given = self.given(None, &boundary.parameters, arguments, moves);
                let slots = |of: &[usize]| -> Vec<(usize, Path)> {
                    let all = of.iter();
                    all.flat_map(|&at| {
                        let paths = self.types.paths(&boundary.parameters[at].ty);
                        paths.into_iter().map(move |path| (at, path))
                    })
                    .collect()
                };
                let all: Vec<usize> = (0..boundary.parameters.len()).collect();
                let all = slots(&all);
                let retained = slots(&boundary.retains).into_iter().enumerate();
                let retained = retained.map(|(there, slot)| {
                    let here = all.iter().position(|one| *one == slot);
                    (here.expect("a slot of the work"), there)
                });
                Act::Supervise {
                    work,
                    contingency: work + 1,
                    given,
                    retained: retained.collect(),
                    faults,
                    around: boundary.is_async.then(|| around(kept, place)),
                }
            }
            Command::Loop { body, initial, .. } => {
                for (var, value) in self.head(*body).iter().zip(initial) {
                    self.give(*var, value, moves);
                }
                Act::Loop {
                    block: *body,
                    inside: inside(self.body, kept, *body),
                }
            }
            Command::Boundary {
                body,
                captures,
                contingency_vars,
                contingency,
                ..
            } => {
                let mut care = Vec::new();
                for (from, to) in captures.iter().zip(contingency_vars) {
                    for path in self.types.paths(self.ty(*from)) {
                        let from = self.place(*from, path.clone());
                        care.push((from, self.place(*to, path)));
                    }
                }
                Act::Boundary {
                    work: *body,
                    contingency: *contingency,
                    care,
                }
            }
            Command::Again { body, arguments } => {
                for (var, value) in self.head(*body).iter().zip(arguments) {
                    self.give(*var, value, moves);
                }
                Act::Again(*body)
            }
            // The parameters go round as they are.
            Command::Recover { body } => {
                for var in self.head(*body) {
                    for path in self.types.paths(self.ty(*var)) {
                        for region in self.reach(*var, &path) {
                            let is_own = matches!(&region, Region::At(name, _) if name == var);
                            if let (true, From::Place(place)) = (is_own, self.from(region)) {
                                moves.push(Move {
                                    from: From::Place(place),
                                    to: To::Place(place),
                                });
                            }
                        }
                    }
                }
                Act::Again(*body)
            }
            Command::Leave {
                alternative,
                payload,
            } => {
                for (var, value) in self.left(place.0, *alternative).iter().zip(payload) {
                    self.give(*var, value, moves);
                }
                Act::Leave
            }
            Command::Exit {
                alternative,
                payload,
            } => {
                let mut gives = Vec::new();
                for value in payload {
                    for path in self.types.owned(&value.ty()) {
                        gives.push(self.source(value, &path));
                    }
                    self.stored(value, moves);
                }
                Act::Exit(*alternative, gives)
            }
            Command::Fault { .. } | Command::Escalate => Act::Fault,
            Command::Terminate(_) | Command::Impossible => Act::End,
        }
    }

    /// The statement of an operation: a wait, or nothing where it has no part
    /// in what is followed.
    fn ran(&self, operation: &Operation, runs: Runs, place: (BodyId, usize)) -> Act {
        match operation {
            Operation::AwaitControl(_) | Operation::AwaitNext(..) | Operation::AwaitTake { .. } => {
                return Act::Await(vec![runs], None, around(self.kept, place));
            }
            _ => {}
        }
        let is_plain = |way: &Way| way.moves.is_empty() && way.payload.is_empty();
        if runs.given.is_empty() && !runs.faults && runs.ways.iter().all(is_plain) {
            return Act::Go;
        }
        Act::Run(runs)
    }
}

/// The payload names of each alternative of a contract. The one that is not
/// listed has none.
fn names_of(arms: &[crate::typed::Arm], count: usize) -> Vec<Names<'_>> {
    let names = (0..count).map(|with| {
        let arm = arms.iter().find(|arm| arm.alternative == with);
        Names::Bound(arm.map_or(&[], |arm| &arm.vars))
    });
    names.collect()
}
