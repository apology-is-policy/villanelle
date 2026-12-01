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

use super::{ArmTarget, Error, Generic, SurfaceContract, SurfaceContractEntry, SurfaceItem};
use super::{SurfaceStmt, TopDecl, fail};
use crate::resolve;
use crate::syntax::Parameter;
use crate::typed::Type;
use std::cell::RefCell;
use std::collections::{BTreeMap, HashMap};

/// At most this many instances in a program ([U24]): a generic control that
/// calls itself at a larger type would otherwise make instances without end.
pub(super) const MAX_INSTANCES: usize = 256;

#[derive(Clone, Debug)]
struct Template {
    generics: Vec<Generic>,
    decl: TopDecl,
    /// The index of the declaration among those of the program, for the file
    /// that an error names.
    index: usize,
}

#[derive(Clone, Debug, Default)]
struct Made {
    /// The name of each instance, by its generic declaration and its type
    /// arguments.
    names: BTreeMap<(String, Vec<Type>), String>,
    /// The generic declaration and the type arguments of each instance, by
    /// its name.
    of: HashMap<String, (String, Vec<Type>)>,
    /// The instances named and not made yet, in the order they were named.
    pending: Vec<String>,
}

/// The generic declarations of a program and the instances named of them.
#[derive(Clone, Debug, Default)]
pub(super) struct Instances {
    templates: HashMap<String, Template>,
    made: RefCell<Made>,
}

/// The name of the instance of `template` at `arguments`, as the core writes
/// it (`f⟨τ̄⟩`).
fn instance_name(template: &str, arguments: &[Type]) -> String {
    let arguments: Vec<String> = arguments.iter().map(Type::to_string).collect();
    format!("{template}⟨{}⟩", arguments.join(", "))
}

fn generics_of(decl: &TopDecl) -> &[Generic] {
    match decl {
        TopDecl::Struct(_, generics) | TopDecl::Function(_, _, generics) => generics,
        TopDecl::Variant(var) => &var.generics,
        TopDecl::Control(control) => &control.generics,
        _ => &[],
    }
}

fn name_of(decl: &TopDecl) -> Option<&str> {
    match decl {
        TopDecl::Struct(st, _) => Some(&st.name),
        TopDecl::Function(function, ..) => Some(&function.name),
        TopDecl::Variant(var) => Some(&var.name),
        TopDecl::Control(control) => Some(&control.name),
        _ => None,
    }
}

fn is_data(decl: &TopDecl) -> bool {
    matches!(decl, TopDecl::Struct(..) | TopDecl::Variant(_))
}

impl Instances {
    /// Takes `decl` as a template if it is generic, and says whether it is.
    pub(super) fn add(&mut self, decl: &TopDecl, index: usize) -> bool {
        let generics = generics_of(decl);
        let Some(name) = name_of(decl) else {
            return false;
        };
        if generics.is_empty() {
            return false;
        }
        self.templates.insert(
            name.to_string(),
            Template {
                generics: generics.to_vec(),
                decl: decl.clone(),
                index,
            },
        );
        true
    }

    /// Whether the program has no generic declaration.
    pub(super) fn is_empty(&self) -> bool {
        self.templates.is_empty()
    }

    /// The number of instances named.
    pub(super) fn count(&self) -> usize {
        self.made.borrow().of.len()
    }

    /// The name of the instance of `template` at `arguments`, which is made
    /// later if it is new.
    fn need(&self, template: &str, arguments: Vec<Type>) -> String {
        let mut made = self.made.borrow_mut();
        let key = (template.to_string(), arguments);
        if let Some(name) = made.names.get(&key) {
            return name.clone();
        }
        let name = instance_name(template, &key.1);
        made.of.insert(name.clone(), key.clone());
        made.names.insert(key, name.clone());
        made.pending.push(name.clone());
        name
    }

    /// The next instance to make: its name, its generic declaration and its
    /// type arguments.
    pub(super) fn next_pending(&self) -> Option<(String, String, Vec<Type>)> {
        let mut made = self.made.borrow_mut();
        if made.pending.is_empty() {
            return None;
        }
        let name = made.pending.remove(0);
        let (template, arguments) = made.of[&name].clone();
        Some((name, template, arguments))
    }

    pub(super) fn has_pending(&self) -> bool {
        !self.made.borrow().pending.is_empty()
    }

    /// The instances of each generic declaration, by its name.
    pub(super) fn aliases(&self) -> HashMap<String, Vec<String>> {
        let mut out: HashMap<String, Vec<String>> = HashMap::new();
        for (name, (template, _)) in &self.made.borrow().of {
            out.entry(template.clone()).or_default().push(name.clone());
        }
        out
    }

    /// The index among the declarations of the program of the template
    /// `name`.
    pub(super) fn index_of(&self, name: &str) -> usize {
        self.templates[name].index
    }

    /// Gives each written type `S<τ̄>` of a declaration that is not generic
    /// the name of its instance.
    pub(super) fn close(&self, decl: &mut TopDecl) -> Result<(), Error> {
        each_type(decl, &mut |ty, line| self.close_type(ty, line))
    }

    fn close_type(&self, ty: &mut Type, line: u32) -> Result<(), Error> {
        match ty {
            Type::Applied(name, arguments) => {
                for argument in arguments.iter_mut() {
                    self.close_type(argument, line)?;
                }
                let Some(template) = self.templates.get(name.as_str()) else {
                    return fail(
                        line,
                        "U24",
                        format!("`{name}` is no generic struct or variant, and takes no types"),
                    );
                };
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
                *ty = Type::Named(self.need(name, arguments.clone()));
                Ok(())
            }
            Type::Named(name)
                if self
                    .templates
                    .get(name.as_str())
                    .is_some_and(|template| is_data(&template.decl)) =>
            {
                fail(
                    line,
                    "U24",
                    format!("`{name}` is generic, and a type names it with its types: `{name}<…>`"),
                )
            }
            Type::Vector(inner) | Type::Ref(_, inner) => self.close_type(inner, line),
            Type::Map(key, value) => {
                self.close_type(key, line)?;
                self.close_type(value, line)
            }
            _ => Ok(()),
        }
    }

    /// The instance `name` of the generic declaration `template` at
    /// `arguments`: the declaration with its parameters replaced and its
    /// written types closed.
    pub(super) fn instantiate(
        &self,
        name: &str,
        template: &str,
        arguments: &[Type],
    ) -> Result<TopDecl, Error> {
        let template = &self.templates[template];
        let mut decl = template.decl.clone();
        let map: HashMap<&str, &Type> = template
            .generics
            .iter()
            .map(|generic| generic.name.as_str())
            .zip(arguments)
            .collect();
        match &mut decl {
            TopDecl::Struct(st, generics) => {
                st.name = name.to_string();
                generics.clear();
            }
            TopDecl::Variant(var) => {
                var.name = name.to_string();
                var.generics.clear();
            }
            TopDecl::Function(function, _, generics) => {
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
        Ok(decl)
    }
}

/// Replaces each type parameter in `ty` by its type.
fn substitute(ty: &mut Type, map: &HashMap<&str, &Type>, line: u32) -> Result<(), Error> {
    match ty {
        Type::Named(name) => {
            if let Some(&replacement) = map.get(name.as_str()) {
                *ty = replacement.clone();
            } else if let Some((head, member)) = name.split_once('.')
                && map.contains_key(head)
            {
                return fail(
                    line,
                    "G11",
                    format!(
                        "`{head}.{member}` is a type of a trait, which the reader does not have yet"
                    ),
                );
            }
            Ok(())
        }
        Type::Applied(_, arguments) => {
            for argument in arguments {
                substitute(argument, map, line)?;
            }
            Ok(())
        }
        Type::Vector(inner) | Type::Ref(_, inner) => substitute(inner, map, line),
        Type::Map(key, value) => {
            substitute(key, map, line)?;
            substitute(value, map, line)
        }
        _ => Ok(()),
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
    fn is_generic(&self, name: &str) -> bool {
        self.templates.contains_key(name)
    }

    fn instance(
        &self,
        name: &str,
        member: Option<&str>,
        arguments: &[Option<Type>],
    ) -> Result<String, String> {
        let template = &self.templates[name];
        let fields = |fields: &'_ [Parameter]| fields.iter().map(|p| p.ty.clone()).collect();
        let patterns: Vec<Type> = match (&template.decl, member) {
            (TopDecl::Control(control), _) => fields(&control.parameters),
            (TopDecl::Function(function, ..), _) => fields(&function.parameters),
            (TopDecl::Struct(st, _), _) => fields(&st.fields),
            (TopDecl::Variant(var), Some(member)) => {
                match var.constructors.iter().find(|c| c.name == member) {
                    Some(constructor) => fields(&constructor.fields),
                    None => return Err(format!("variant `{name}` has no constructor `{member}`")),
                }
            }
            _ => return Err(format!("the types of `{name}` are not given here")),
        };
        if patterns.len() != arguments.len() {
            return Err(format!(
                "`{name}` takes {} arguments, and {} are given",
                patterns.len(),
                arguments.len()
            ));
        }
        if let Some(generic) = template.generics.iter().find(|g| g.bound.is_some()) {
            return Err(format!(
                "the type parameter `{}` of `{name}` is bound by a trait, which the reader does not have yet",
                generic.name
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
                    return Err(format!(
                        "the type parameter `{parameter}` of `{name}` is not given by the types of its arguments"
                    ));
                }
            }
        }
        Ok(self.need(name, types))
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
        TopDecl::Blank | TopDecl::Comment(_) | TopDecl::Import(_) | TopDecl::Resource(_) => Ok(()),
        TopDecl::Struct(st, _) => parameters(&mut st.fields, st.line, visit),
        TopDecl::Variant(var) => {
            for constructor in &mut var.constructors {
                parameters(&mut constructor.fields, var.line, visit)?;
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
            parameters(&mut control.parameters, control.line, visit)?;
            if let SurfaceContract::Entries(entries) = &mut control.contract {
                for entry in entries {
                    if let SurfaceContractEntry::Alt(alternative, line) = entry {
                        parameters(&mut alternative.fields, *line, visit)?;
                    }
                }
            }
            items(&mut control.body, visit)
        }
    }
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
        SurfaceStmt::Bind { line, ty, .. } | SurfaceStmt::Capture { line, ty, .. } => match ty {
            Some(ty) => visit(ty, *line),
            None => Ok(()),
        },
        SurfaceStmt::Test { body, .. } => statements(body, visit),
        SurfaceStmt::Decide { arms, .. } => {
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
                    | ArmTarget::SameExit => {}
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
