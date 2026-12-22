//! Generic declarations and their closed instances ([U24] of
//! `docs/v2/surface.md`; section 4 of `docs/v2/core.md`).
//!
//! A declaration with type parameters is a template, which is not elaborated
//! itself. Every use of it names a closed instance `name⟨τ̄⟩`: the declaration
//! with each parameter replaced by a type. A written type `S<τ̄>` names its
//! instance directly ([`Instances::close`]). A call, a constructor and a
//! struct taken apart name the instance whose parameters the types of their
//! arguments give ([U20]); `resolve` knows those types, and asks for the
//! instance through [`resolve::Instances`]. The elaborator makes the
//! instances that were asked for and resolves the program again, until none
//! is missing.
//!
//! A trait names associated types and the signatures of controls; an
//! implementation gives them for one type ([G11], [U25]). Each control of an
//! implementation is a control of the program, `t⟨τ⟩.m`, with `self` and the
//! associated types replaced. In an instance, `p.x` for a parameter `p: t` is
//! the type that the implementation of `t` for the type of `p` gives, and a
//! call `r.m(ā)` on a receiver of type `p` or a borrow of it is a call of
//! that implementation's control ([U20]); the elaborator makes the call, by
//! the bounds that [`Instances::instantiate`] gives.
//!
//! The prelude declares one trait, `iterator` ([`ITERATOR_TRAIT`]), which
//! only view structs implement, so that a type parameter it bounds is an
//! abstract view in the abstract instance ([U24], [U25]).

use super::{ArmTarget, Error, Generic, ImplementDecl, SurfaceContract, SurfaceContractEntry};
use super::{
    StructLayout, SurfaceControl, SurfaceItem, SurfaceStmt, TopDecl, TraitDecl, TraitItem,
    ValueSlot, fail,
};
use crate::resolve;
use crate::syntax::{Parameter, ResourceDecl, StructDecl};
use crate::typed::{BorrowMode, CallableResult, Type};
use std::cell::RefCell;
use std::collections::{BTreeMap, HashMap, HashSet};

/// The name of the trait that the prelude declares ([U25]).
pub(super) const ITERATOR: &str = "iterator";

/// The trait `iterator` as the prelude writes it (`docs/v2/corpus/prelude.txt`;
/// the author's choice of 10 December 2026): an item is a shared borrow that
/// holds the loans of the shared borrows of the view, and none on the view
/// itself ([T4] of the core), so that it outlives the call that gave it.
pub const ITERATOR_TRAIT: &str = "\
trait iterator
│ type item
│ control next(it: &~self) ■ found {value: &item ∈ it.*} │ finished
╵
";

/// The names of the two fields of the abstract view that stands for a type
/// parameter bound by `iterator`, which no program can write ([U24]).
const ABSTRACT_FIELDS: [(&str, BorrowMode); 2] = [
    ("‹shared›", BorrowMode::Shared),
    ("‹exclusive›", BorrowMode::Exclusive),
];

/// At most this many instances in a program ([U24]): a generic control that
/// calls itself at a larger type would otherwise make instances without end.
pub(super) const MAX_INSTANCES: usize = 256;

/// The [U25] limit of the concrete trait profile (docs/traits.md).
/// Abstract witnesses are built after the concrete implementations.
const MAX_IMPLEMENTATIONS: usize = 1024;

#[derive(Clone, Debug)]
pub(super) struct Template {
    generics: Vec<Generic>,
    instance_base: Option<String>,
    /// A file qualifier disambiguates lookup. Diagnostics use the declaration.
    written: Option<String>,
    decl: TopDecl,
    /// The index of the declaration among those of the program, for the file
    /// that an error names.
    pub(super) index: usize,
}

impl Template {
    pub(super) fn name(&self) -> &str {
        name_of(&self.decl).expect("a template has a name")
    }

    fn written_name(&self) -> &str {
        self.written.as_deref().unwrap_or_else(|| self.name())
    }

    pub(super) fn callable(&self) -> bool {
        !is_data(&self.decl)
    }
}

/// A declaration has one slot throughout elaboration. A call
/// and a constructor can have the same closed name [U24].
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
struct TemplateId(usize);

#[derive(Clone, Debug, Default)]
struct Made {
    /// Each distinct declaration and list of type arguments counts
    /// towards the instance limit, even if the spelling is shared.
    names: BTreeMap<(TemplateId, Vec<Type>), String>,
    /// Unification and unpacking ask only about instances of data.
    of: HashMap<String, (String, Vec<Type>)>,
    pending: Vec<(TemplateId, Vec<Type>)>,
}

/// A trait: its associated types and the signatures of its controls ([G11]).
#[derive(Clone, Debug)]
struct Trait {
    types: Vec<String>,
    controls: Vec<SurfaceControl>,
}

/// The type parameters of an instance that a trait bounds: the type that
/// each stands for, and the trait ([U20]).
pub(super) type Bounds = Vec<(Type, String)>;

/// The generic declarations of a program and the instances named of them.
#[derive(Clone, Debug, Default)]
pub(super) struct Instances {
    templates: Vec<Template>,
    data: HashMap<String, TemplateId>,
    calls: HashMap<String, TemplateId>,
    traits: HashMap<String, Trait>,
    /// The associated types of each implementation, by its trait and its
    /// type ([U25]).
    implementations: BTreeMap<(String, Type), HashMap<String, Type>>,
    made: RefCell<Made>,
}

/// The name of the instance of `template` at `arguments`, as the core writes
/// it (`f⟨τ̄⟩`).
fn instance_name(template: &str, arguments: &[Type]) -> String {
    let arguments: Vec<String> = arguments.iter().map(Type::to_string).collect();
    format!("{template}⟨{}⟩", arguments.join(", "))
}

/// Whether the type `name` is the resource that stands for a type parameter
/// or an associated type in an abstract instance (`‹f.p›`), which no
/// program can write.
pub(super) fn stands_for_parameter(name: &str) -> bool {
    resolve::stands_for_parameter(name)
}

/// Whether `ty` names a resource that stands for a type parameter or an
/// associated type, by itself or in the name of an instance of a generic
/// struct or variant: only those names have a `‹`.
pub(super) fn names_abstract_parameter(ty: &Type) -> bool {
    ty.to_string().contains('‹')
}

/// Whether the instance of `template` at `arguments` is its abstract
/// instance, at the resources that stand for its own type parameters
/// (`‹f.p›`, [U24]).
pub(super) fn is_abstract(template: &str, arguments: &[Type]) -> bool {
    let own = format!("‹{template}.");
    !arguments.is_empty()
        && arguments
            .iter()
            .all(|argument| matches!(argument, Type::Named(name) if name.starts_with(&own)))
}

/// The name of the control `m` of the implementation of `trait_name` for
/// `ty`: `t⟨τ⟩.m` ([U25]).
pub(super) fn implementation_control(trait_name: &str, ty: &Type, control: &str) -> String {
    format!("{trait_name}⟨{ty}⟩.{control}")
}

fn generics_of(decl: &TopDecl) -> &[Generic] {
    match decl {
        TopDecl::Struct(_, generics, _) | TopDecl::Function(_, _, generics, _) => generics,
        TopDecl::Variant(var) => &var.generics,
        TopDecl::Control(control) => &control.generics,
        _ => &[],
    }
}

fn name_of(decl: &TopDecl) -> Option<&str> {
    match decl {
        TopDecl::Struct(st, ..) => Some(&st.name),
        TopDecl::Function(function, ..) => Some(&function.name),
        TopDecl::Variant(var) => Some(&var.name),
        TopDecl::Control(control) => Some(&control.name),
        _ => None,
    }
}

/// [U24] A template does not appear in the core. Reject a
/// duplicate that involves one here, before replacing the
/// template or losing a declaration from the check of its body.
/// The core checks the other duplicates [C1].
pub(super) fn take_templates(
    instances: &mut Instances,
    decls: &[TopDecl],
    files: &[Option<String>],
    surface_names: &HashMap<String, String>,
) -> Result<Vec<bool>, Error> {
    let mut seen = HashMap::new();
    let mut templates = Vec::with_capacity(decls.len());
    for (index, decl) in decls.iter().enumerate() {
        if let Some(name) = name_of(decl) {
            let data = is_data(decl);
            let generic = !generics_of(decl).is_empty();
            if let Some(first) = seen.insert((data, name), generic)
                && (first || generic)
            {
                let what = if data { "type " } else { "" };
                return Err(Error {
                    line: super::modules::line_of(decl),
                    clause: "C1",
                    message: format!("{what}`{name}` is declared twice"),
                }
                .within(files[index].as_deref()));
            }
        }
        templates.push(instances.add(decl, index, surface_names));
    }
    Ok(templates)
}

/// [U25] The budgets of the trait profile apply before a generic
/// instance turns a type tree into a single name. Remember the depth
/// and the byte length of each spelling in the core.
struct TypeSize {
    depth: usize,
    bytes: usize,
}

fn associated_size(
    ty: &Type,
    sizes: &HashMap<String, TypeSize>,
    line: u32,
) -> Result<TypeSize, Error> {
    const DEPTH: usize = 64;
    const BYTES: usize = 16_384;
    let mut depth = 0;
    let mut replaced = 0;
    let mut inserted = 0;
    for (level, component) in super::written_depths(ty) {
        depth = depth.max(level);
        if let Type::Named(name) = component
            && let Some(size) = sizes.get(name)
        {
            depth = depth.max(level + 1 + size.depth);
            replaced += name.len();
            inserted += size.bytes;
        }
        if depth > DEPTH {
            return fail(line, "U25", "an associated type needs more than 64 levels");
        }
        if inserted > BYTES {
            return fail(
                line,
                "U25",
                "an associated type needs more than 16384 bytes",
            );
        }
    }
    // Count each use of a name before substituting. In particular,
    // a pair of aliases can double its predecessor at every level.
    let bytes = ty.to_string().len() - replaced + inserted;
    if bytes > BYTES {
        return fail(
            line,
            "U25",
            "an associated type needs more than 16384 bytes",
        );
    }
    Ok(TypeSize { depth, bytes })
}

/// [U25] Within an implementation a type assignment can name
/// any other associated type, including one written later. Its own
/// name is the file's type, which the merge of the files has checked.
/// Visit each definition after its dependencies. Use a stack
/// of our own even for a long chain of aliases.
fn associated_order<'a>(
    names: &[String],
    assigned: &HashMap<&str, &'a super::AssociatedType>,
) -> Result<Vec<&'a super::AssociatedType>, Error> {
    let mut order = Vec::new();
    let mut entered = HashSet::new();
    let mut done = HashSet::new();
    for root in names {
        let mut pending = vec![(assigned[root.as_str()], false)];
        while let Some((member, leaving)) = pending.pop() {
            if leaving {
                done.insert(&member.name);
                order.push(member);
                continue;
            }
            if done.contains(&member.name) {
                continue;
            }
            // Entered and not done: its own definition leads back to it.
            if !entered.insert(&member.name) {
                return fail(
                    member.line,
                    "U25",
                    format!("the associated type `{}` depends on itself", member.name),
                );
            }
            pending.push((member, true));
            let ty = member
                .value
                .as_ref()
                .expect("an implementation gives the type");
            for component in super::written_components(ty) {
                if let Type::Named(name) = component
                    && *name != member.name
                    && let Some(&next) = assigned.get(name.as_str())
                {
                    pending.push((next, false));
                }
            }
        }
    }
    Ok(order)
}

fn is_data(decl: &TopDecl) -> bool {
    matches!(decl, TopDecl::Struct(..) | TopDecl::Variant(_))
}

/// [U25] Even a trait with no implementation has to name
/// declarations. The types local to the trait are looked up first.
#[derive(Default)]
pub(super) struct TraitNames<'a> {
    data: HashSet<&'a str>,
    views: HashSet<&'a str>,
    outcomes: HashSet<&'a str>,
    controls: HashSet<&'a str>,
}

impl<'a> TraitNames<'a> {
    pub(super) fn collect(decls: &'a [TopDecl]) -> Self {
        let mut names = Self::default();
        for decl in decls {
            names.record(decl, None);
        }
        names
    }

    pub(super) fn record(&mut self, decl: &'a TopDecl, core: Option<&'a str>) {
        match decl {
            TopDecl::Struct(st, ..) => {
                let name = core.unwrap_or(&st.name);
                self.data.insert(name);
                if st.is_view {
                    self.views.insert(name);
                }
            }
            TopDecl::Variant(v) => {
                self.data.insert(core.unwrap_or(&v.name));
            }
            TopDecl::Resource(r, _) => {
                self.data.insert(core.unwrap_or(&r.name));
            }
            TopDecl::Outcome(o) => {
                self.outcomes.insert(core.unwrap_or(&o.name));
            }
            TopDecl::Control(c) if c.generics.is_empty() => {
                self.controls.insert(core.unwrap_or(&c.name));
            }
            _ => {}
        }
    }

    pub(super) fn has_data(&self, name: &str) -> bool {
        self.data.contains(name)
    }

    pub(super) fn is_view(&self, name: &str) -> bool {
        self.views.contains(name)
    }

    // [U25, W6] Concrete implementations have owned types.
    // The state of an iterator is the one view allowed as a
    // target. Its item must still be owned. Check each definition
    // in the scope that gives a name its meaning.
    fn require_owned(
        &self,
        ty: &Type,
        members: &[String],
        iterator_self: bool,
        line: u32,
    ) -> Result<(), Error> {
        for component in super::written_components(ty) {
            let borrowed = match component {
                Type::Ref(..) => true,
                Type::Named(name) if name == "self" => iterator_self,
                Type::Named(name) => !members.contains(name) && self.is_view(name),
                Type::Applied(name, _) => self.is_view(name),
                _ => false,
            };
            if borrowed {
                return fail(
                    line,
                    "W6",
                    format!(
                        "the type `{component}` is a borrow or view where the implementation needs an owned type"
                    ),
                );
            }
        }
        Ok(())
    }

    pub(super) fn has_contract(&self, name: &str) -> bool {
        self.outcomes.contains(name) || self.controls.contains(name)
    }
}

struct TraitScope<'a> {
    // A receiver being declared has neither self nor associated names.
    types: Option<&'a [String]>,
    names: &'a TraitNames<'a>,
}

impl Instances {
    /// Takes `decl` as a template if it is generic, and says whether it is.
    fn add(
        &mut self,
        decl: &TopDecl,
        index: usize,
        surface_names: &HashMap<String, String>,
    ) -> bool {
        let generics = generics_of(decl);
        let Some(name) = name_of(decl) else {
            return false;
        };
        if generics.is_empty() {
            return false;
        }
        let id = TemplateId(self.templates.len());
        let index_by_name = if is_data(decl) {
            &mut self.data
        } else {
            &mut self.calls
        };
        index_by_name.insert(name.to_string(), id);
        self.templates.push(Template {
            generics: generics.to_vec(),
            instance_base: None,
            written: surface_names.get(name).cloned(),
            decl: decl.clone(),
            index,
        });
        true
    }

    /// Keep a previously emitted instance symbol when its template must be
    /// qualified to distinguish it from a new built-in operation.
    pub(super) fn keep_instance_base(&mut self, local: &str, written: &str) {
        if let Some(id) = self.calls.get(local) {
            self.templates[id.0].instance_base = Some(written.to_string());
        }
    }

    /// Takes the trait of the prelude, `iterator` ([U25]).
    pub(super) fn add_prelude(&mut self) -> Result<(), Error> {
        let declarations = super::parse_surface_file(ITERATOR_TRAIT)?;
        for declaration in &declarations {
            if let TopDecl::Trait(declaration) = declaration {
                self.add_trait(declaration, &TraitNames::default())?;
            }
        }
        Ok(())
    }

    /// Takes the trait `declaration` ([G11]).
    pub(super) fn add_trait(
        &mut self,
        declaration: &TraitDecl,
        names: &TraitNames<'_>,
    ) -> Result<(), Error> {
        let trait_name = &declaration.name;
        let mut types: Vec<String> = Vec::new();
        let mut controls: Vec<SurfaceControl> = Vec::new();
        for item in &declaration.items {
            match item {
                TraitItem::Blank | TraitItem::Comment(_) => {}
                TraitItem::Type(super::AssociatedType { name, line, .. }) => {
                    if name == "self" {
                        return fail(
                            *line,
                            "G11",
                            "`self` is the implementing type, and no associated type",
                        );
                    }
                    if Type::from_name(name).is_some() {
                        return fail(
                            *line,
                            "G11",
                            format!("the built-in type `{name}` cannot be an associated type"),
                        );
                    }
                    if types.contains(name) {
                        return fail(
                            *line,
                            "U25",
                            format!("the trait `{trait_name}` declares the type `{name}` twice"),
                        );
                    }
                    types.push(name.clone());
                }
                TraitItem::Control(control) => {
                    let line = control.line;
                    if controls.iter().any(|other| other.name == control.name) {
                        return fail(
                            line,
                            "U25",
                            format!(
                                "the trait `{trait_name}` declares the control `{}` twice",
                                control.name
                            ),
                        );
                    }
                    let receives = control.parameters.first().is_some_and(|parameter| {
                        let ty = match &parameter.ty {
                            Type::Ref(_, inner) => inner,
                            ty => ty,
                        };
                        *ty == Type::Named("self".to_string())
                    });
                    if !receives {
                        return fail(
                            line,
                            "G11",
                            format!(
                                "the first parameter of `{}` is its receiver, of the type `self`, `&self` or `&~self`",
                                control.name
                            ),
                        );
                    }
                    if let SurfaceContract::Auto = &control.contract {
                        return fail(line, "G11", "a control of a trait writes its contract");
                    }
                    controls.push((**control).clone());
                }
            }
        }
        let scope = TraitScope {
            types: Some(&types),
            names,
        };
        for control in &mut controls {
            if let SurfaceContract::Entries(entries) = &control.contract {
                for entry in entries {
                    if let SurfaceContractEntry::Group(group, line)
                    | SurfaceContractEntry::Named(group, line) = entry
                        && !names.outcomes.contains(group.as_str())
                    {
                        return fail(*line, "G2", format!("`{group}` is not a declared outcome"));
                    }
                }
            }
            signature_types(control, &mut |ty, line| {
                self.walk_type(ty, line, Some(&scope))
            })?;
        }
        self.traits
            .insert(trait_name.clone(), Trait { types, controls });
        Ok(())
    }

    /// Takes the implementation `implementation` ([U25]), and gives each of
    /// its controls as a control of the program, named `t⟨τ⟩.m`, with `self`
    /// and the associated types replaced, beside the signature of the
    /// trait's control under the same replacement.
    /// Only a view struct, or an instance of a generic one, implements the
    /// trait `iterator` of the prelude. Check even the types no control
    /// uses. No trait is implemented for a type that holds a cell,
    /// and no associated type of an implementation holds one (core,
    /// [W16]): generic code holds a control of a trait to be a function of
    /// what it is given, and gives it borrows while it may hold an
    /// opening. Nor for a type that holds a promise or a future ([W17]).
    /// `no_cell` checks both clauses at the written type.
    pub(super) fn add_implementation(
        &mut self,
        implementation: &ImplementDecl,
        names: &TraitNames<'_>,
        mut no_cell: impl FnMut(&str, &Type, u32) -> Result<(), Error>,
    ) -> Result<Vec<(SurfaceControl, SurfaceControl)>, Error> {
        let line = implementation.line;
        let trait_name = &implementation.trait_name;
        let Some(declared) = self.traits.get(trait_name).cloned() else {
            return fail(line, "U25", format!("`{trait_name}` is no trait"));
        };
        no_cell(
            &format!("`{trait_name}` is implemented for"),
            &implementation.ty,
            line,
        )?;
        if trait_name == ITERATOR
            && !matches!(&implementation.ty, Type::Named(name) | Type::Applied(name, _) if names.is_view(name))
        {
            return fail(
                line,
                "U25",
                format!(
                    "only a view struct implements `{ITERATOR}`, and `{}` is none",
                    super::format_surface_type(&implementation.ty)
                ),
            );
        }
        let mut ty = implementation.ty.clone();
        self.walk_type(&mut ty, line, Some(&TraitScope { types: None, names }))?;
        if trait_name != ITERATOR {
            names.require_owned(&ty, &[], false, line)?;
        }
        self.close_type(&mut ty, line)?;
        // [U25] `self` names the implementing type in the assignments
        // of associated types as well as in the signatures and bodies.
        let mut map = HashMap::from([("self".to_string(), ty.clone())]);
        let mut assigned = HashMap::new();
        let mut controls: Vec<&SurfaceControl> = Vec::new();
        for item in &implementation.items {
            match item {
                TraitItem::Blank | TraitItem::Comment(_) => {}
                TraitItem::Type(member) => {
                    let name = &member.name;
                    if !declared.types.contains(name) {
                        return fail(
                            member.line,
                            "U25",
                            format!("the trait `{trait_name}` has no associated type `{name}`"),
                        );
                    }
                    if assigned.insert(name.as_str(), member).is_some() {
                        return fail(
                            member.line,
                            "U25",
                            format!("the type `{name}` is given twice"),
                        );
                    }
                }
                TraitItem::Control(control) => {
                    if !declared.controls.iter().any(|c| c.name == control.name) {
                        return fail(
                            control.line,
                            "U25",
                            format!("the trait `{trait_name}` has no control `{}`", control.name),
                        );
                    }
                    if controls.iter().any(|c| c.name == control.name) {
                        return fail(
                            control.line,
                            "U25",
                            format!("the control `{}` is given twice", control.name),
                        );
                    }
                    controls.push(control);
                }
            }
        }
        for name in &declared.types {
            if !assigned.contains_key(name.as_str()) {
                return fail(
                    line,
                    "U25",
                    format!("the implementation gives no type `{name}` of `{trait_name}`"),
                );
            }
        }
        for control in &declared.controls {
            if !controls.iter().any(|c| c.name == control.name) {
                return fail(
                    line,
                    "U25",
                    format!(
                        "the implementation has no control `{}` of `{trait_name}`",
                        control.name
                    ),
                );
            }
        }
        let key = (trait_name.clone(), ty.clone());
        if self.implementations.contains_key(&key) {
            return fail(
                line,
                "U25",
                format!("`{trait_name}` is implemented for `{ty}` twice"),
            );
        }
        if self.implementations.len() >= MAX_IMPLEMENTATIONS {
            return fail(
                line,
                "U25",
                format!(
                    "a program has at most {MAX_IMPLEMENTATIONS} concrete trait implementations"
                ),
            );
        }
        let mut sizes = HashMap::new();
        let mut types = HashMap::new();
        for member in associated_order(&declared.types, &assigned)? {
            let name = &member.name;
            let mut value = member
                .value
                .clone()
                .expect("an implementation gives the type");
            if !sizes.contains_key("self")
                && super::written_components(&value)
                    .any(|ty| matches!(ty, Type::Named(name) if name == "self"))
            {
                sizes.insert(
                    "self".to_string(),
                    associated_size(&implementation.ty, &HashMap::new(), line)?,
                );
            }
            let size = associated_size(&value, &sizes, member.line)?;
            // Names in an assignment are checked before substitution.
            // The assignment may be absent from every signature.
            let others: Vec<String> = declared
                .types
                .iter()
                .filter(|other| *other != name)
                .cloned()
                .collect();
            self.walk_type(
                &mut value,
                member.line,
                Some(&TraitScope {
                    types: Some(&others),
                    names,
                }),
            )?;
            names.require_owned(&value, &others, trait_name == ITERATOR, member.line)?;
            substitute(&mut value, &map, member.line)?;
            no_cell(
                &format!("the associated type `{name}` of an implementation is"),
                &value,
                member.line,
            )?;
            self.close_type(&mut value, member.line)?;
            sizes.insert(name.clone(), size);
            map.insert(name.clone(), value.clone());
            types.insert(name.clone(), value);
        }
        let replace = |control: &SurfaceControl| -> Result<SurfaceControl, Error> {
            let mut decl = TopDecl::Control(control.clone());
            each_type(&mut decl, &mut |ty, line| {
                substitute(ty, &map, line)?;
                self.close_type(ty, line)
            })?;
            let TopDecl::Control(control) = decl else {
                unreachable!("a control stays a control")
            };
            Ok(control)
        };
        let mut out = Vec::with_capacity(controls.len());
        for signature in &declared.controls {
            let control = controls
                .iter()
                .find(|c| c.name == signature.name)
                .expect("checked above");
            let mut made = replace(control)?;
            made.name = implementation_control(trait_name, &ty, &control.name);
            made.public = true;
            out.push((replace(signature)?, made));
        }
        self.implementations.insert(key, types);
        Ok(out)
    }

    /// The bound of each type parameter of `name` that a trait bounds is
    /// implemented for the type given for it ([U25]).
    fn check_bounds(&self, name: &str, generics: &[Generic], types: &[Type]) -> Result<(), String> {
        for (generic, ty) in generics.iter().zip(types) {
            if let Some(bound) = &generic.bound
                && !self
                    .implementations
                    .contains_key(&(bound.clone(), ty.clone()))
            {
                return Err(format!(
                    "`{ty}` has no implementation of `{bound}`, which bounds the type parameter `{}` of `{name}`",
                    generic.name
                ));
            }
        }
        Ok(())
    }

    /// Names the abstract instance of every generic declaration, by which it
    /// is checked once, against its bounds (section 4 of the core), whether
    /// or not anything uses it. Each type parameter `p` of `f` is the host
    /// resource `‹f.p›`, which has the kind `must` and is not
    /// fault-releasable ([T1a]); a bound `t` of `p` has an implementation for
    /// it, whose associated types `x` are resources `‹f.p.x›` and whose
    /// controls are host signatures: the trait's, with `self` and the
    /// associated types replaced. A parameter that `iterator` bounds is the
    /// view struct `‹f.p›` instead, of the kind `drop`: a shared and an
    /// exclusive borrow of its item, in fields that no program names, so
    /// that lending it reads and writes behind borrows as an implementation
    /// may ([U24]). Gives the declarations of those types and the controls;
    /// the instances are made as any other.
    pub(super) fn abstract_instances(
        &mut self,
    ) -> Result<(Vec<TopDecl>, Vec<SurfaceControl>), Error> {
        let mut ids: Vec<_> = (0..self.templates.len()).map(TemplateId).collect();
        ids.sort_by_key(|id| self.templates[id.0].name());
        let mut types = Vec::new();
        let mut witnesses = Vec::new();
        for id in ids {
            let template = &self.templates[id.0];
            let name = template.name();
            // The stand-in resources of two templates cannot be
            // shared, even when both declare the same parameter.
            let prefix = if !template.callable() && self.calls.contains_key(name) {
                format!("{name}#type")
            } else {
                name.to_string()
            };
            let line = super::modules::line_of(&template.decl);
            let mut arguments = Vec::with_capacity(template.generics.len());
            for generic in &template.generics {
                let ty = Type::Named(format!("‹{prefix}.{}›", generic.name));
                let resource = |name: String| {
                    TopDecl::Resource(
                        ResourceDecl {
                            name,
                            on_fault_release: false,
                            line,
                        },
                        Default::default(),
                    )
                };
                if generic.bound.as_deref() != Some(ITERATOR) {
                    types.push(resource(ty.to_string()));
                }
                if let Some(bound) = &generic.bound {
                    let Some(declared) = self.traits.get(bound).cloned() else {
                        return fail(
                            line,
                            "U25",
                            format!(
                                "`{bound}` is no trait, and bounds the type parameter `{}` of `{name}`",
                                generic.name
                            ),
                        );
                    };
                    let mut map: HashMap<String, Type> = HashMap::new();
                    for member in &declared.types {
                        let member_type =
                            Type::Named(format!("‹{prefix}.{}.{member}›", generic.name));
                        types.push(resource(member_type.to_string()));
                        map.insert(member.clone(), member_type);
                    }
                    if bound == ITERATOR {
                        let item = Box::new(map["item"].clone());
                        let fields = ABSTRACT_FIELDS
                            .iter()
                            .map(|&(field, mode)| Parameter {
                                name: field.to_string(),
                                ty: Type::Ref(mode, item.clone()),
                                origins: Vec::new(),
                            })
                            .collect();
                        let view = StructDecl {
                            name: ty.to_string(),
                            public: false,
                            is_copy: false,
                            is_view: true,
                            fields,
                            line,
                        };
                        types.push(TopDecl::Struct(view, Vec::new(), StructLayout::default()));
                    }
                    self.implementations
                        .insert((bound.clone(), ty.clone()), map.clone());
                    map.insert("self".to_string(), ty.clone());
                    for signature in &declared.controls {
                        let mut decl = TopDecl::Control(signature.clone());
                        each_type(&mut decl, &mut |t, line| {
                            substitute(t, &map, line)?;
                            self.close_type(t, line)
                        })?;
                        let TopDecl::Control(mut witness) = decl else {
                            unreachable!("a control stays a control")
                        };
                        witness.name = implementation_control(bound, &ty, &signature.name);
                        witness.external = true;
                        witnesses.push(witness);
                    }
                }
                arguments.push(ty);
            }
            self.need(id, arguments);
        }
        Ok((types, witnesses))
    }

    pub(super) fn has_bounded_controls(&self) -> bool {
        self.templates.iter().any(|t| {
            matches!(t.decl, TopDecl::Control(_)) && t.generics.iter().any(|g| g.bound.is_some())
        })
    }

    /// The instance for checking a control with its own distinct type
    /// parameters. It has already been requested by abstract_instances.
    pub(super) fn inferred_instance(&self, control: &SurfaceControl) -> Option<String> {
        let id = self.calls.get(&control.name)?;
        let arguments = control
            .generics
            .iter()
            .map(|g| Type::Named(format!("‹{}.{}›", control.name, g.name)))
            .collect();
        self.made.borrow().names.get(&(*id, arguments)).cloned()
    }

    /// [G3] Recover the type a written contract would have given. Turn
    /// each data instance back into an application, including the ones
    /// inside it. Only this trial may know those names, even a concrete one.
    pub(super) fn inferred_field(
        &self,
        control: &str,
        ty: &mut Type,
        line: u32,
    ) -> Result<(), Error> {
        fn open(ty: &mut Type, made: &Made, prefix: &str, line: u32) -> Result<(), Error> {
            replace_names(ty, &|name| {
                if let Some((data, arguments)) = made.of.get(name) {
                    let mut arguments = arguments.clone();
                    for arg in &mut arguments {
                        open(arg, made, prefix, line)?;
                    }
                    return Ok(Some(Type::Applied(data.clone(), arguments)));
                }
                if let Some(parameter) = name.strip_prefix(prefix).and_then(|s| s.strip_suffix('›'))
                {
                    return Ok(Some(Type::Named(parameter.to_owned())));
                }
                if stands_for_parameter(name) {
                    return fail(
                        line,
                        "G3",
                        format!("cannot infer an origin for the type `{name}` in this contract"),
                    );
                }
                Ok(None)
            })
        }
        open(ty, &self.made.borrow(), &format!("‹{control}."), line)
    }

    /// Whether the program has no generic declaration.
    pub(super) fn is_empty(&self) -> bool {
        self.templates.is_empty()
    }

    /// The number of instances named.
    pub(super) fn count(&self) -> usize {
        self.made.borrow().names.len()
    }

    /// The name of the instance at `arguments`. Queue it once,
    /// keeping its declaration even if another has the same name.
    fn need(&self, id: TemplateId, arguments: Vec<Type>) -> String {
        let mut made = self.made.borrow_mut();
        let key = (id, arguments);
        if let Some(name) = made.names.get(&key) {
            return name.clone();
        }
        let template = &self.templates[id.0];
        let base = template
            .instance_base
            .as_deref()
            .unwrap_or_else(|| template.name());
        let name = instance_name(base, &key.1);
        if !template.callable() {
            made.of
                .insert(name.clone(), (template.name().to_string(), key.1.clone()));
        }
        made.names.insert(key.clone(), name.clone());
        made.pending.push(key);
        name
    }

    /// The next instance to make, with its own template.
    pub(super) fn next_pending(&self) -> Option<(String, &Template, Vec<Type>)> {
        let mut made = self.made.borrow_mut();
        if made.pending.is_empty() {
            return None;
        }
        let key = made.pending.remove(0);
        let name = made.names[&key].clone();
        let (id, arguments) = key;
        Some((name, &self.templates[id.0], arguments))
    }

    pub(super) fn has_pending(&self) -> bool {
        !self.made.borrow().pending.is_empty()
    }

    /// Effect inference needs the instances of callable names.
    pub(super) fn aliases(&self) -> HashMap<String, Vec<String>> {
        let mut out: HashMap<String, Vec<String>> = HashMap::new();
        for ((id, _), name) in &self.made.borrow().names {
            let template = &self.templates[id.0];
            if template.callable() {
                out.entry(template.name().to_string())
                    .or_default()
                    .push(name.clone());
            }
        }
        out
    }

    /// Closed merge, movement helper, and concrete trait method. All three are
    /// taken from the registry that actually instantiated the standard declarations.
    pub(super) fn merge_instances(
        &self,
        module: &super::modules::OrderingModule,
    ) -> Vec<[String; 3]> {
        let made = self.made.borrow();
        made.names
            .iter()
            .filter_map(|((id, arguments), merge)| {
                if id != self.calls.get(&module.merge)? {
                    return None;
                }
                let [order] = arguments.as_slice() else {
                    return None;
                };
                let implementation = self
                    .implementations
                    .get(&(module.comparator.clone(), order.clone()))?;
                let item = implementation.get("item")?;
                let slide = made
                    .names
                    .get(&(*self.calls.get(&module.slide)?, vec![item.clone()]))?;
                let compare = implementation_control(&module.comparator, order, "compare");
                Some([merge.clone(), slide.clone(), compare])
            })
            .collect()
    }

    /// Gives each written type `S<τ̄>` of a declaration that is not generic
    /// the name of its instance.
    pub(super) fn close(&self, decl: &mut TopDecl) -> Result<(), Error> {
        each_type(decl, &mut |ty, line| self.close_type(ty, line))
    }

    fn close_type(&self, ty: &mut Type, line: u32) -> Result<(), Error> {
        self.walk_type(ty, line, None)
    }

    /// [U24] Check type arguments in a trait too. Its parameters
    /// are still local names, so leave instances to the substitution
    /// of the implementing type and associated types [U25].
    fn walk_type(
        &self,
        ty: &mut Type,
        line: u32,
        associated: Option<&TraitScope<'_>>,
    ) -> Result<(), Error> {
        match ty {
            Type::Applied(name, arguments) => {
                for argument in arguments.iter_mut() {
                    self.walk_type(argument, line, associated)?;
                }
                let Some(&id) = self
                    .data
                    .get(name.as_str())
                    .or_else(|| self.calls.get(name.as_str()))
                else {
                    return fail(
                        line,
                        "U24",
                        format!("`{name}` is no generic struct or variant, and takes no types"),
                    );
                };
                let template = &self.templates[id.0];
                if !is_data(&template.decl) {
                    return fail(
                        line,
                        "U24",
                        format!("`{name}` is no struct or variant, and is no type"),
                    );
                }
                if template.generics.len() != arguments.len() {
                    return fail(
                        line,
                        "U24",
                        format!(
                            "`{name}` takes {} types, and {} are given",
                            template.generics.len(),
                            arguments.len()
                        ),
                    );
                }
                if associated.is_none() {
                    *ty = Type::Named(self.need(id, arguments.clone()));
                }
                Ok(())
            }
            Type::Named(name)
                if associated
                    .and_then(|scope| scope.types)
                    .is_some_and(|types| name == "self" || types.contains(name)) =>
            {
                Ok(())
            }
            Type::Named(name) if self.data.contains_key(name.as_str()) => fail(
                line,
                "U24",
                format!("`{name}` is generic, and a type names it with its types: `{name}<…>`"),
            ),
            Type::Named(name)
                if associated.is_some_and(|scope| {
                    !scope.names.has_data(name) && Type::from_name(name).is_none()
                }) =>
            {
                fail(line, "C1", format!("`{name}` is not a declared type"))
            }
            Type::OutcomeNamed(name)
                if associated.is_some_and(|scope| !scope.names.has_contract(name)) =>
            {
                fail(
                    line,
                    "C1",
                    format!("`{name}` is not a declared outcome or control"),
                )
            }
            Type::TasksNamed(_) if associated.is_some() => fail(
                line,
                "W11",
                "`tasks⟨f⟩` is only allowed as the type of a mutable local bound by `~x : tasks⟨f⟩ := tasks⟨f⟩()`",
            ),
            Type::Vector(inner)
            | Type::Ref(_, inner)
            | Type::Box(inner)
            | Type::Cell(inner)
            | Type::Promise(inner)
            | Type::Future(inner) => self.walk_type(inner, line, associated),
            Type::Map(key, value) => {
                self.walk_type(key, line, associated)?;
                self.walk_type(value, line, associated)
            }
            Type::Callable(callable) => {
                for ty in callable.types_mut() {
                    self.walk_type(ty, line, associated)?;
                }
                Ok(())
            }
            _ => Ok(()),
        }
    }

    /// The types `types`, which the generic control `control` writes for
    /// the payloads of its contract, as a caller's binders hold them: at the
    /// instance that `given`, the types of the arguments where they are
    /// known, gives ([U24], RS19). A type whose type parameters the
    /// arguments all give is the type they stand for, each `S<τ̄>` in it
    /// closed to the instance that it names. For an associated type, its
    /// receiver must also select an implementation of the declared bound.
    pub(super) fn instance_types(
        &self,
        control: &str,
        given: &[Option<Type>],
        types: &mut [&mut Type],
        line: u32,
    ) -> Result<(), Error> {
        let Some(id) = self.calls.get(control) else {
            return Ok(());
        };
        let template = &self.templates[id.0];
        let TopDecl::Control(declaration) = &template.decl else {
            return Ok(());
        };
        if declaration.parameters.len() != given.len() {
            return Ok(());
        }
        let parameters: Vec<&str> = template.generics.iter().map(|g| g.name.as_str()).collect();
        let mut bound = HashMap::new();
        {
            let made = self.made.borrow();
            for (parameter, given) in declaration.parameters.iter().zip(given) {
                if let Some(given) = given {
                    unify(&parameter.ty, given, &parameters, &mut bound, &made.of);
                }
            }
        }
        // A caller can use an associated payload before core resolution,
        // for example as the input of an owned walk. A still-open receiver
        // must wait for its instance, as before.
        let mut open_members = Vec::new();
        for generic in &template.generics {
            if let Some(trait_name) = &generic.bound
                && let Some(receiver) = bound.get(&generic.name)
                && let Some(members) = self
                    .implementations
                    .get(&(trait_name.clone(), receiver.clone()))
            {
                bind_members(&generic.name, members, &mut bound);
            } else {
                open_members.push(generic.name.as_str());
            }
        }
        for ty in types.iter_mut() {
            if names_parameter(ty, &open_members, true) {
                continue;
            }
            let mut instance = (**ty).clone();
            substitute(&mut instance, &bound, line)?;
            if names_parameter(&instance, &parameters, false) {
                continue;
            }
            self.close_type(&mut instance, line)?;
            **ty = instance;
        }
        Ok(())
    }

    /// The instance `name` of the generic declaration `template` at
    /// `arguments`: the declaration with its parameters replaced, `p.x` by
    /// the type that the implementation of the bound of `p` gives, and its
    /// written types closed; and the bounds of its parameters.
    pub(super) fn instantiate(
        &self,
        name: &str,
        template: &Template,
        arguments: &[Type],
    ) -> Result<(TopDecl, Bounds), Error> {
        let template_name = template.written_name();
        let mut decl = template.decl.clone();
        if let Err(message) = self.check_bounds(template_name, &template.generics, arguments) {
            return fail(super::modules::line_of(&decl), "U25", message);
        }
        let mut map: HashMap<String, Type> = HashMap::new();
        let mut bounds = Vec::new();
        for (generic, ty) in template.generics.iter().zip(arguments) {
            map.insert(generic.name.clone(), ty.clone());
            if let Some(bound) = &generic.bound {
                let members = &self.implementations[&(bound.clone(), ty.clone())];
                bind_members(&generic.name, members, &mut map);
                bounds.push((ty.clone(), bound.clone()));
            }
        }
        match &mut decl {
            TopDecl::Struct(st, generics, _) => {
                st.name = name.to_string();
                generics.clear();
            }
            TopDecl::Variant(var) => {
                var.name = name.to_string();
                var.generics.clear();
            }
            TopDecl::Function(function, _, generics, _) => {
                function.name = name.to_string();
                generics.clear();
            }
            TopDecl::Control(control) => {
                control.name = name.to_string();
                control.generics.clear();
            }
            _ => unreachable!("a template is a struct, a variant, a function or a control"),
        }
        each_type(&mut decl, &mut |ty, line| {
            substitute(ty, &map, line)?;
            self.close_type(ty, line)
        })?;
        Ok((decl, bounds))
    }
}

/// Qualify each associated type with the type parameter of this call.
fn bind_members(
    parameter: &str,
    members: &HashMap<String, Type>,
    bindings: &mut HashMap<String, Type>,
) {
    for (name, ty) in members {
        bindings.insert(format!("{parameter}.{name}"), ty.clone());
    }
}

/// Replaces each type parameter in `ty` by its type, and each associated
/// type `p.x` by the type of the implementation ([U20]).
fn substitute(ty: &mut Type, map: &HashMap<String, Type>, line: u32) -> Result<(), Error> {
    replace_names(ty, &|name| {
        if let Some(replacement) = map.get(name) {
            return Ok(Some(replacement.clone()));
        }
        if let Some((head, member)) = name.split_once('.')
            && map.contains_key(head)
        {
            return fail(
                line,
                "U20",
                format!("no trait that bounds `{head}` declares a type `{member}`"),
            );
        }
        Ok(None)
    })
}

/// The same type positions are visited in both directions. A substituted
/// name belongs to the new context, so leave it alone on this walk.
fn replace_names(
    ty: &mut Type,
    replace: &impl Fn(&str) -> Result<Option<Type>, Error>,
) -> Result<(), Error> {
    match ty {
        Type::Named(name) => {
            if let Some(replacement) = replace(name)? {
                *ty = replacement;
            }
            Ok(())
        }
        Type::Applied(_, arguments) => {
            for argument in arguments {
                replace_names(argument, replace)?;
            }
            Ok(())
        }
        Type::Vector(inner)
        | Type::Ref(_, inner)
        | Type::Box(inner)
        | Type::Cell(inner)
        | Type::Promise(inner)
        | Type::Future(inner) => replace_names(inner, replace),
        Type::Map(key, value) => {
            replace_names(key, replace)?;
            replace_names(value, replace)
        }
        Type::Callable(callable) => {
            for ty in callable.types_mut() {
                replace_names(ty, replace)?;
            }
            Ok(())
        }
        _ => Ok(()),
    }
}

/// Whether `ty` names one of `parameters` itself, or, with `members`, an
/// associated type `p.x` of one instead ([U20]).
fn names_parameter(ty: &Type, parameters: &[&str], members: bool) -> bool {
    match ty {
        Type::Named(name) => match name.split_once('.') {
            Some((head, _)) => members && parameters.contains(&head),
            None => !members && parameters.contains(&name.as_str()),
        },
        Type::Applied(_, arguments) => arguments
            .iter()
            .any(|argument| names_parameter(argument, parameters, members)),
        Type::Vector(inner)
        | Type::Ref(_, inner)
        | Type::Box(inner)
        | Type::Cell(inner)
        | Type::Promise(inner)
        | Type::Future(inner) => names_parameter(inner, parameters, members),
        Type::Map(key, value) => {
            names_parameter(key, parameters, members) || names_parameter(value, parameters, members)
        }
        Type::Callable(callable) => {
            let mut callable = (**callable).clone();
            callable
                .types_mut()
                .into_iter()
                .any(|ty| names_parameter(ty, parameters, members))
        }
        _ => false,
    }
}

/// A type of the typed core as the syntax names it: a declared type by its
/// name.
fn unresolve(ty: &Type) -> Type {
    match ty {
        Type::Struct(_, name) | Type::Variant(_, name) | Type::Resource(_, name) => {
            Type::Named(name.clone())
        }
        Type::Outcome(_, name) => Type::OutcomeNamed(name.clone()),
        Type::Tasks(_, name) => Type::TasksNamed(name.clone()),
        Type::Vector(inner) => Type::Vector(Box::new(unresolve(inner))),
        Type::Map(key, value) => Type::Map(Box::new(unresolve(key)), Box::new(unresolve(value))),
        Type::Ref(mode, inner) => Type::Ref(*mode, Box::new(unresolve(inner))),
        Type::Box(inner) => Type::Box(Box::new(unresolve(inner))),
        Type::Cell(inner) => Type::Cell(Box::new(unresolve(inner))),
        Type::Promise(inner) => Type::Promise(Box::new(unresolve(inner))),
        Type::Future(inner) => Type::Future(Box::new(unresolve(inner))),
        Type::Callable(callable) => Type::Callable(Box::new(callable.map_types(unresolve))),
        other => other.clone(),
    }
}

/// Binds the type parameters in `pattern`, a type of a parameter or a field
/// of a template, to the parts of `actual`, the type of the value given for
/// it ([U20]). A borrow in the pattern is matched by what it borrows; the
/// type of a name of borrow type is already the type borrowed (`kind` in
/// `resolve`). A parameter that two arguments bind keeps the first type; the
/// call is then refused by its argument types once the instance is made.
fn unify(
    pattern: &Type,
    actual: &Type,
    parameters: &[&str],
    bound: &mut HashMap<String, Type>,
    of: &HashMap<String, (String, Vec<Type>)>,
) {
    match (pattern, actual) {
        (Type::Ref(_, pattern), Type::Ref(_, actual)) => {
            unify(pattern, actual, parameters, bound, of)
        }
        (Type::Ref(_, pattern), actual) => unify(pattern, actual, parameters, bound, of),
        (Type::Named(name), actual) if parameters.contains(&name.as_str()) => {
            bound.entry(name.clone()).or_insert_with(|| actual.clone());
        }
        (Type::Vector(pattern), Type::Vector(actual)) => {
            unify(pattern, actual, parameters, bound, of);
        }
        (Type::Map(pattern_key, pattern_value), Type::Map(key, value)) => {
            unify(pattern_key, key, parameters, bound, of);
            unify(pattern_value, value, parameters, bound, of);
        }
        (Type::Box(pattern), Type::Box(actual))
        | (Type::Cell(pattern), Type::Cell(actual))
        | (Type::Promise(pattern), Type::Promise(actual))
        | (Type::Future(pattern), Type::Future(actual)) => {
            unify(pattern, actual, parameters, bound, of)
        }
        // A callable type is matched part by part: its parameter types in
        // order, and the result or each alternative's payload types in
        // order ([U27]); a part that does not match gives nothing, and the
        // operand is refused once the instance is made.
        (Type::Callable(pattern), Type::Callable(actual)) => {
            if pattern.parameters.len() == actual.parameters.len() {
                for (pattern, actual) in pattern.parameters.iter().zip(&actual.parameters) {
                    unify(pattern, actual, parameters, bound, of);
                }
            }
            match (&pattern.result, &actual.result) {
                (CallableResult::Function(pattern), CallableResult::Function(actual)) => {
                    unify(pattern, actual, parameters, bound, of);
                }
                (CallableResult::Control(patterns), CallableResult::Control(actuals))
                    if patterns.len() == actuals.len() =>
                {
                    for ((_, patterns), (_, actuals)) in patterns.iter().zip(actuals) {
                        if patterns.len() == actuals.len() {
                            for ((_, pattern), (_, actual)) in patterns.iter().zip(actuals) {
                                unify(pattern, actual, parameters, bound, of);
                            }
                        }
                    }
                }
                _ => {}
            }
        }
        (Type::Applied(name, patterns), Type::Named(instance)) => {
            if let Some((template, arguments)) = of.get(instance)
                && template == name
                && arguments.len() == patterns.len()
            {
                for (pattern, argument) in patterns.iter().zip(arguments) {
                    unify(pattern, argument, parameters, bound, of);
                }
            }
        }
        _ => {}
    }
}

impl resolve::Instances for Instances {
    fn generic_at(&self, name: &str, at: resolve::TemplateUse<'_>) -> bool {
        match at {
            resolve::TemplateUse::Call => self.calls.contains_key(name),
            resolve::TemplateUse::Data(_) => self.data.contains_key(name),
        }
    }

    fn is_generic(&self, name: &str) -> bool {
        self.calls.contains_key(name) || self.data.contains_key(name)
    }

    fn instance(
        &self,
        name: &str,
        member: Option<&str>,
        arguments: &[Option<Type>],
    ) -> Result<String, (&'static str, String)> {
        let at = if member.is_none() && self.calls.contains_key(name) {
            resolve::TemplateUse::Call
        } else {
            resolve::TemplateUse::Data(member)
        };
        self.instance_for(name, at, arguments)
    }

    fn instance_for(
        &self,
        name: &str,
        at: resolve::TemplateUse<'_>,
        arguments: &[Option<Type>],
    ) -> Result<String, (&'static str, String)> {
        let (id, member) = match at {
            resolve::TemplateUse::Call => (self.calls.get(name), None),
            resolve::TemplateUse::Data(member) => (self.data.get(name), member),
        };
        let Some(&id) = id else {
            return Err(("U20", format!("`{name}` is no generic declaration here")));
        };
        let template = &self.templates[id.0];
        let name = template.written_name();
        let fields = |fields: &'_ [Parameter]| fields.iter().map(|p| p.ty.clone()).collect();
        let refuse = |message: String| Err(("U20", message));
        let patterns: Vec<Type> = match (&template.decl, member) {
            (TopDecl::Control(control), _) => fields(&control.parameters),
            (TopDecl::Function(function, ..), _) => fields(&function.parameters),
            (TopDecl::Struct(st, ..), _) => fields(&st.fields),
            (TopDecl::Variant(var), Some(member)) => {
                match var.constructors.iter().find(|c| c.ctor.name == member) {
                    Some(constructor) => fields(&constructor.ctor.fields),
                    None => {
                        return refuse(format!("variant `{name}` has no constructor `{member}`"));
                    }
                }
            }
            _ => return refuse(format!("the types of `{name}` are not given here")),
        };
        if patterns.len() != arguments.len() {
            return refuse(format!(
                "`{name}` takes {} arguments, and {} are given",
                patterns.len(),
                arguments.len()
            ));
        }
        let parameters: Vec<&str> = template.generics.iter().map(|g| g.name.as_str()).collect();
        let mut bound = HashMap::new();
        {
            let made = self.made.borrow();
            for (pattern, argument) in patterns.iter().zip(arguments) {
                if let Some(argument) = argument {
                    unify(
                        pattern,
                        &unresolve(argument),
                        &parameters,
                        &mut bound,
                        &made.of,
                    );
                }
            }
        }
        let mut types = Vec::with_capacity(parameters.len());
        for parameter in parameters {
            match bound.remove(parameter) {
                Some(ty) => types.push(ty),
                None => {
                    return refuse(format!(
                        "the type parameter `{parameter}` of `{name}` is not given by the types of its arguments"
                    ));
                }
            }
        }
        if let Err(message) = self.check_bounds(name, &template.generics, &types) {
            return Err(("U25", message));
        }
        Ok(self.need(id, types))
    }

    fn instance_of(&self, instance: &str, name: &str) -> bool {
        self.made
            .borrow()
            .of
            .get(instance)
            .is_some_and(|(template, _)| template == name)
    }
}

type Visit<'f> = dyn FnMut(&mut Type, u32) -> Result<(), Error> + 'f;

/// Calls `visit` on every type written in a declaration, with its line.
fn each_type(decl: &mut TopDecl, visit: &mut Visit<'_>) -> Result<(), Error> {
    match decl {
        TopDecl::Blank
        | TopDecl::Comment(_)
        | TopDecl::Import(_)
        | TopDecl::Resource(..)
        | TopDecl::Trait(_)
        | TopDecl::Implement(_)
        | TopDecl::AssociatedType(..) => Ok(()),
        TopDecl::Struct(st, ..) => parameters(&mut st.fields, st.line, visit),
        TopDecl::Variant(var) => {
            for constructor in &mut var.constructors {
                parameters(&mut constructor.ctor.fields, var.line, visit)?;
            }
            Ok(())
        }
        TopDecl::Outcome(outcome) => {
            for alternative in &mut outcome.alternatives {
                parameters(&mut alternative.alt.fields, alternative.line, visit)?;
            }
            Ok(())
        }
        TopDecl::Function(function, ..) => {
            parameters(&mut function.parameters, function.line, visit)?;
            visit(&mut function.result, function.line)
        }
        TopDecl::Boundary(boundary) => {
            parameters(&mut boundary.parameters, boundary.line, visit)?;
            visit(&mut boundary.message.ty, boundary.contingency_line)?;
            items(&mut boundary.body, visit)?;
            items(&mut boundary.contingency, visit)
        }
        TopDecl::Control(control) => {
            signature_types(control, visit)?;
            items(&mut control.body, visit)
        }
    }
}

fn signature_types(control: &mut SurfaceControl, visit: &mut Visit<'_>) -> Result<(), Error> {
    parameters(&mut control.parameters, control.line, visit)?;
    if let SurfaceContract::Entries(entries) = &mut control.contract {
        for entry in entries {
            if let SurfaceContractEntry::Alt(alternative, line) = entry {
                parameters(&mut alternative.fields, *line, visit)?;
            }
        }
    }
    Ok(())
}

fn parameters(parameters: &mut [Parameter], line: u32, visit: &mut Visit<'_>) -> Result<(), Error> {
    for parameter in parameters {
        visit(&mut parameter.ty, line)?;
    }
    Ok(())
}

fn items(items: &mut [SurfaceItem], visit: &mut Visit<'_>) -> Result<(), Error> {
    for item in items {
        match item {
            SurfaceItem::Blank | SurfaceItem::Comment(_) => {}
            SurfaceItem::Stmt(stmt) => statement(stmt, visit)?,
            SurfaceItem::Label { body, .. } => statements(body, visit)?,
        }
    }
    Ok(())
}

fn statements(stmts: &mut [SurfaceStmt], visit: &mut Visit<'_>) -> Result<(), Error> {
    for stmt in stmts {
        statement(stmt, visit)?;
    }
    Ok(())
}

fn statement(stmt: &mut SurfaceStmt, visit: &mut Visit<'_>) -> Result<(), Error> {
    match stmt {
        SurfaceStmt::Written { stmt, .. } => statement(stmt, visit),
        SurfaceStmt::MethodCall {
            line,
            gives: Some(ValueSlot::Bind { ty, .. }),
            ..
        }
        | SurfaceStmt::Bind { line, ty, .. }
        | SurfaceStmt::Capture { line, ty, .. } => match ty {
            Some(ty) => visit(ty, *line),
            None => Ok(()),
        },
        SurfaceStmt::Test { body, .. } => statements(body, visit),
        SurfaceStmt::Decide {
            line, arms, gives, ..
        } => {
            if let Some(ValueSlot::Bind { ty: Some(ty), .. }) = gives {
                visit(ty, *line)?;
            }
            for arm in arms {
                for pattern in arm.patterns.iter_mut().flatten() {
                    if let Some(ty) = &mut pattern.ty {
                        visit(ty, arm.line)?;
                    }
                }
                match &mut arm.target {
                    ArmTarget::Stmt(stmt) => statement(stmt, visit)?,
                    ArmTarget::Block(stmts) => statements(stmts, visit)?,
                    ArmTarget::None
                    | ArmTarget::Name(_)
                    | ArmTarget::AdaptExit(..)
                    | ArmTarget::SameExit
                    | ArmTarget::Value(_) => {}
                }
            }
            Ok(())
        }
        SurfaceStmt::Loop {
            line,
            parameters,
            body,
            ..
        } => {
            for parameter in parameters {
                visit(&mut parameter.ty, *line)?;
            }
            items(body, visit)
        }
        SurfaceStmt::ForAll { body, .. } => items(body, visit),
        _ => Ok(()),
    }
}
