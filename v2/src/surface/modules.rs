//! The files of a program and the names that cross them ([U21] to [U23] of
//! `docs/v2/surface.md`).
//!
//! A program is its entry file and every file it imports. [`load`] reads them,
//! each once, and [`merge`] makes one list of declarations of them for the
//! elaborator: the declarations of the entry file keep their names, a file
//! that another imports gets names of its own (`stem__name`, unique in the
//! program), a qualified name `a.m` becomes the name of the `pub` declaration
//! `m` of the file imported as `a`, and the host's declarations (`extern
//! control`, `extern resource`) keep their names in every file ([U23]).

use super::{
    ArmTarget, Error, ImportDecl, LeaveOut, Pattern, SurfaceArm, SurfaceCall, SurfaceContract,
    SurfaceContractEntry, SurfaceControl, SurfaceItem, SurfaceOperand, SurfaceStmt, TopDecl,
    ValueSlot, fail, parse_surface_file, source_identifiers,
};
use crate::origins::{Origins, Written};
use crate::syntax::{CallMode, Expr, Parameter, Place, PlaceStep};
use crate::typed::{CallableResult, Type};
use std::collections::{HashMap, HashSet};
use std::path::{Component, Path, PathBuf};

/// The built-in operations of the core (section 6.6 of `core.md`). A defined
/// control of a file with one of their names gets a name of its own in the
/// core program, as a control of an imported file does, so that it is called
/// by its name while the method form reaches the built-in ([U12]). A host
/// declaration with one takes the built-in's place, as in a core program.
pub(super) const BUILTIN_OPERATIONS: [&str; 21] = [
    "push",
    "pop",
    "take",
    "promise",
    "give",
    "abandon",
    "swap",
    "slide",
    "split_off",
    "append",
    "get",
    "insert",
    "remove",
    "entry_at",
    "pop_first",
    "emit",
    "as_text",
    "checked_add",
    "checked_sub",
    "checked_mul",
    "checked_div",
];

/// [U22] An unqualified built-in expression belongs to its
/// own file. A function of the same name elsewhere cannot supply
/// its meaning, even when that function is in the entry file.
fn builtin_expression(name: &str) -> bool {
    matches!(
        name,
        "cell"
            | "open"
            | "contents"
            | "is_scalar_boundary"
            | "bytes"
            | "trim"
            | "len"
            | "clone"
            | "count"
    ) || matches!(Type::from_name(name), Some(Type::Int(_) | Type::Float(_)))
}

/// [U21]: the most files and the most text of one program.
const MAX_FILES: usize = 256;
const MAX_BYTES: usize = 8 << 20;

/// A file of the program as [`load`] read it.
pub(super) struct File {
    /// The path as [U21] makes it from the entry; empty for a program read
    /// from a text alone.
    path: String,
    source: String,
    decls: Vec<TopDecl>,
    /// Each import's name, and the index of the file it names in the list.
    imports: HashMap<String, usize>,
}

/// The declarations of every file, each with the path of its file where that
/// is not the entry, and every identifier of the sources (for the hidden names
/// of the elaborator, which must not meet one).
pub(super) struct Merged {
    pub decls: Vec<(Option<String>, TopDecl)>,
    pub source_names: HashSet<String>,
    /// Qualified declarations from a byte-identical copy of the embedded standard module.
    pub ordering_modules: Vec<OrderingModule>,
    /// The controls of the entry file whose name in the core program is
    /// another, by their names in the file.
    pub renamed: HashMap<String, String>,
    /// The name in its file of each declaration whose name in the core
    /// program is another, by that name.
    pub surface_names: HashMap<String, String>,
    pub interface_aliases: HashMap<String, String>,
    pub origins: Origins,
}

pub(super) struct OrderingModule {
    pub merge: String,
    pub slide: String,
    pub comparator: String,
}

/// The path of an imported file: `path` relative to the directory of the
/// importing file, with `.` and `..` taken out, so that two paths to one file
/// name one module ([U21]).
fn import_path(importer: &str, path: &str) -> String {
    let base = Path::new(importer).parent().unwrap_or(Path::new(""));
    normalized(&base.join(path)).to_string_lossy().into_owned()
}

fn normalized(path: &Path) -> PathBuf {
    let mut out = PathBuf::new();
    for component in path.components() {
        match component {
            Component::CurDir => {}
            Component::ParentDir => {
                if matches!(out.components().next_back(), Some(Component::Normal(_))) {
                    out.pop();
                } else if !out.has_root() {
                    out.push("..");
                }
            }
            other => out.push(other.as_os_str()),
        }
    }
    out
}

/// Reads the program whose entry is `entry`: the entry first, then each file
/// it imports, once ([U21]). The list has every file after the files it
/// imports, so the entry is last.
pub(super) fn load(
    directory: Option<&Path>,
    entry: &str,
    read: &mut dyn FnMut(&str) -> Result<String, String>,
) -> Result<Vec<File>, Error> {
    let mut loader = Loader {
        directory,
        read,
        files: Vec::new(),
        index: HashMap::new(),
        open: Vec::new(),
        bytes: 0,
    };
    let source = (loader.read)(entry).map_err(|error| Error {
        line: 1,
        clause: "U21",
        message: format!("cannot read `{entry}`: {error}"),
    })?;
    loader.visit(entry.to_string(), loader.key(entry), source)?;
    Ok(loader.files)
}

struct Loader<'r> {
    directory: Option<&'r Path>,
    read: &'r mut dyn FnMut(&str) -> Result<String, String>,
    files: Vec<File>,
    index: HashMap<PathBuf, usize>,
    /// Original spellings for diagnostics and keys for cycle detection.
    open: Vec<(String, PathBuf)>,
    bytes: usize,
}

impl Loader<'_> {
    // Only the disk reader has a working directory. A path that goes
    // above it and comes back can name a file we have already read.
    // Keep absolute keys out of diagnostics and the caller's reader.
    fn key(&self, path: &str) -> PathBuf {
        match self.directory {
            Some(base) => normalized(&base.join(path)),
            None => normalized(Path::new(path)),
        }
    }

    fn visit(&mut self, path: String, key: PathBuf, source: String) -> Result<usize, Error> {
        let label = (!self.open.is_empty()).then(|| path.clone());
        self.bytes += source.len();
        if self.bytes > MAX_BYTES {
            return Err(Error {
                line: 1,
                clause: "U21",
                message: format!("the program has more than {MAX_BYTES} bytes of text"),
            }
            .within(label.as_deref()));
        }
        let decls = parse_surface_file(&source).map_err(|error| error.within(label.as_deref()))?;
        self.open.push((path.clone(), key));
        let mut imports = HashMap::new();
        for decl in &decls {
            let TopDecl::Import(ImportDecl {
                path: target,
                alias,
                line,
                ..
            }) = decl
            else {
                continue;
            };
            let at = |message: String| Error {
                line: *line,
                clause: "U21",
                message,
            };
            if target.is_empty() {
                return Err(at("an import names a file".to_string()).within(label.as_deref()));
            }
            if imports.contains_key(alias) {
                return Err(at(format!("two imports are named `{alias}`")).within(label.as_deref()));
            }
            let target_path = import_path(&path, target);
            let target_key = self.key(&target_path);
            let index = if let Some(&index) = self.index.get(&target_key) {
                index
            } else if let Some(start) = self.open.iter().position(|(_, open)| *open == target_key) {
                let mut cycle: Vec<&str> = self.open[start..]
                    .iter()
                    .map(|(name, _)| name.as_str())
                    .collect();
                cycle.push(&target_path);
                return Err(
                    at(format!("the imports form a cycle: {}", cycle.join(" → ")))
                        .within(label.as_deref()),
                );
            } else {
                if self.files.len() + self.open.len() >= MAX_FILES {
                    return Err(at(format!("the program has more than {MAX_FILES} files"))
                        .within(label.as_deref()));
                }
                let text = (self.read)(&target_path).map_err(|error| {
                    at(format!("cannot read `{target_path}`: {error}")).within(label.as_deref())
                })?;
                self.visit(target_path, target_key, text)?
            };
            imports.insert(alias.clone(), index);
        }
        let (_, key) = self.open.pop().expect("the file being read");
        let index = self.files.len();
        self.files.push(File {
            path,
            source,
            decls,
            imports,
        });
        self.index.insert(key, index);
        Ok(index)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Kind {
    Struct,
    Variant,
    Outcome,
    Function,
    Control,
    Boundary,
    /// `extern control` or `extern resource` ([U23]).
    Host,
    Trait,
    Policy,
}

impl Kind {
    fn describe(self) -> &'static str {
        match self {
            Kind::Struct => "a struct",
            Kind::Variant => "a variant",
            Kind::Outcome => "an outcome",
            Kind::Function => "a function",
            Kind::Control => "a control",
            Kind::Boundary => "a boundary",
            Kind::Host => "a host declaration",
            Kind::Trait => "a trait",
            Kind::Policy => "a policy",
        }
    }
}

#[derive(Clone, Debug)]
struct Decl {
    kind: Kind,
    public: bool,
    /// The name of the declaration in the core program.
    core: String,
}

/// [U22] Declarations can share a spelling. A type, an outcome
/// and a control can each be public or private independently.
type Table = HashMap<String, Vec<Decl>>;

fn select<'a>(declarations: &'a [Decl], kinds: &[Kind]) -> Option<&'a Decl> {
    kinds
        .iter()
        .find_map(|kind| declarations.iter().find(|d| d.kind == *kind))
}

fn lookup<'a>(table: &'a Table, name: &str, kinds: &[Kind]) -> Option<&'a Decl> {
    select(table.get(name)?, kinds)
}

fn declared(decl: &TopDecl) -> Option<(String, Kind, bool)> {
    Some(match decl {
        TopDecl::Blank
        | TopDecl::Comment(_)
        | TopDecl::Import(_)
        | TopDecl::Implement(_)
        | TopDecl::Require(_)
        | TopDecl::AssociatedType(..) => return None,
        TopDecl::Policy(policy) => (policy.name.clone(), Kind::Policy, policy.public),
        TopDecl::Trait(declaration) => (declaration.name.clone(), Kind::Trait, declaration.public),
        TopDecl::Struct(st, ..) => (st.name.clone(), Kind::Struct, st.public),
        TopDecl::Variant(var) => (var.name.clone(), Kind::Variant, var.public),
        TopDecl::Resource(res, _) => (res.name.clone(), Kind::Host, true),
        TopDecl::Boundary(bnd) => (bnd.name.clone(), Kind::Boundary, false),
        TopDecl::Outcome(outcome) => (outcome.name.clone(), Kind::Outcome, outcome.public),
        TopDecl::Function(function, public, ..) => (function.name.clone(), Kind::Function, *public),
        TopDecl::Control(control) if control.external => (control.name.clone(), Kind::Host, true),
        TopDecl::Control(control) => (control.name.clone(), Kind::Control, control.public),
    })
}

pub(super) fn line_of(decl: &TopDecl) -> u32 {
    match decl {
        TopDecl::Blank | TopDecl::Comment(_) => 1,
        TopDecl::Trait(declaration) => declaration.line,
        TopDecl::Implement(implementation) => implementation.line,
        TopDecl::AssociatedType(item) => item.line,
        TopDecl::Import(import) => import.line,
        TopDecl::Struct(st, ..) => st.line,
        TopDecl::Variant(var) => var.line,
        TopDecl::Resource(res, _) => res.line,
        TopDecl::Policy(policy) => policy.line,
        TopDecl::Require(require) => require.line,
        TopDecl::Boundary(bnd) => bnd.line,
        TopDecl::Outcome(outcome) => outcome.line,
        TopDecl::Function(function, ..) => function.line,
        TopDecl::Control(control) => control.line,
    }
}

/// `a.b.c` for a receiver that is a name and the fields after it: the
/// name that `await a.b.c(…)` gave its operation before the method form
/// could be awaited.
fn name_chain(receiver: &Expr) -> Option<String> {
    match receiver {
        Expr::Name(name) => Some(name.clone()),
        Expr::Field(base, field) => Some(format!("{}.{field}", name_chain(base)?)),
        _ => None,
    }
}

/// The stem of a file's name as the start of an identifier.
fn stem(path: &str) -> String {
    let stem = Path::new(path)
        .file_stem()
        .map(|stem| stem.to_string_lossy().into_owned())
        .unwrap_or_default();
    let mut out: String = stem
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || c == '_' {
                c
            } else {
                '_'
            }
        })
        .collect();
    if !out.starts_with(|c: char| c.is_ascii_alphabetic()) {
        out.insert(0, 'm');
    }
    out
}

/// Check type arguments against these names after qualification,
/// while the argument still exists. A template may have no field
/// of the type it was given [U24].
fn argument_names<'a>(files: &'a [File], tables: &'a [Table]) -> super::generics::TraitNames<'a> {
    let mut names = super::generics::TraitNames::default();
    for (file, table) in files.iter().zip(tables) {
        for decl in &file.decls {
            if let Some((name, kind, _)) = declared(decl) {
                let d = lookup(table, &name, &[kind]).expect("the declaration of the file");
                names.record(decl, Some(&d.core));
            }
        }
    }
    names
}

/// A control can share its name with a built-in expression [U6].
/// Keep the declared outcome with the control for captures [C4].
/// Allocate these names after naming the other files, and keep the
/// earlier entry points in C.
fn separate_controls(
    file: &File,
    table: &mut Table,
    taken: &mut HashSet<String>,
    aliases: &mut HashMap<String, String>,
) {
    for decl in &file.decls {
        let TopDecl::Control(control) = decl else {
            continue;
        };
        let name = &control.name;
        if control.external || (!builtin_expression(name) && name != "total_order") {
            continue;
        }
        let declarations = table.get_mut(name).expect("a control");
        if select(declarations, &[Kind::Control]).is_none_or(|d| d.core != *name) {
            continue;
        }
        let prefix = if file.path.is_empty() {
            "program".to_string()
        } else {
            stem(&file.path)
        };
        let core = fresh(taken, format!("{prefix}__{name}"));
        aliases.insert(core.clone(), name.clone());
        for d in declarations {
            if matches!(d.kind, Kind::Control | Kind::Function | Kind::Outcome) {
                d.core.clone_from(&core);
            }
        }
    }
}

/// [U27] A callable parameter can take a call that was meant
/// as a decision on a variant, even without any named control.
/// Only a defined control has such a parameter ([W14]).
fn parameter_operations(files: &[File]) -> HashSet<String> {
    let mut names = HashSet::new();
    for decl in files.iter().flat_map(|file| &file.decls) {
        let TopDecl::Control(control) = decl else {
            continue;
        };
        for p in &control.parameters {
            if matches!(p.ty, Type::Callable(_)) {
                names.insert(p.name.clone());
            }
        }
    }
    names
}

/// The core spells a decision on a variant like a call. Give
/// the variant a separate spelling when a call and a decision
/// would share an operation. Allocate these names last so a previously chosen name
/// of another file does not change. Keep the original C spelling.
fn separate_operations(
    files: &[File],
    parameters: &HashSet<String>,
    tables: &mut [Table],
    taken: &mut HashSet<String>,
) -> HashMap<String, String> {
    let mut aliases = HashMap::new();
    for (file, table) in files.iter().zip(tables) {
        for decl in &file.decls {
            let TopDecl::Variant(v) = decl else { continue };
            let declarations = table.get_mut(&v.name).expect("a variant");
            let old = &select(declarations, &[Kind::Variant])
                .expect("the variant")
                .core;
            if aliases.contains_key(old)
                || (select(declarations, &[Kind::Control]).is_none()
                    && !parameters.contains(old)
                    && !BUILTIN_OPERATIONS.contains(&old.as_str()))
            {
                continue;
            }
            let core = fresh(taken, format!("{old}_variant"));
            aliases.insert(core.clone(), old.clone());
            // [C1] must still see a struct and a variant with the same name.
            for d in declarations {
                if matches!(d.kind, Kind::Struct | Kind::Variant) {
                    d.core.clone_from(&core);
                }
            }
        }
    }
    aliases
}

fn fresh(taken: &mut HashSet<String>, base: String) -> String {
    let mut core = base.clone();
    let mut n = 2;
    while !taken.insert(core.clone()) {
        core = format!("{base}_{n}");
        n += 1;
    }
    core
}

/// A name chosen for a variant can occur in an instance of a
/// struct or a control too. Replace whole identifiers in the
/// type arguments and leave unrelated names alone.
pub(super) fn interface_names(
    program: &mut crate::typed::Program,
    aliases: &HashMap<String, String>,
) {
    if aliases.is_empty() {
        return;
    }
    let names = program
        .controls
        .iter()
        .map(|c| &c.name)
        .chain(program.structs.iter().map(|s| &s.name))
        .chain(program.variants.iter().map(|v| &v.name))
        .chain(program.outcomes.iter().map(|o| &o.name));
    for name in names {
        if let Some(original) = aliases.get(name) {
            program
                .interface_names
                .insert(name.clone(), original.clone());
        } else if name.contains('⟨') {
            let separator = |c: char| !c.is_ascii_alphanumeric() && c != '_';
            let mut original = String::new();
            for part in name.split_inclusive(separator) {
                let id = part.trim_end_matches(separator);
                original.push_str(aliases.get(id).map_or(id, String::as_str));
                original.push_str(&part[id.len()..]);
            }
            if original != *name {
                program.interface_names.insert(name.clone(), original);
            }
        }
    }
}

/// One list of the declarations of every file, with the names of the core
/// program ([U21] to [U23]).
pub(super) fn merge(files: Vec<File>) -> Result<Merged, Error> {
    let entry = files.len() - 1;
    let label = |index: usize| (index != entry).then(|| files[index].path.clone());
    let mut source_names = HashSet::new();
    for file in &files {
        source_names.extend(source_identifiers(&file.source));
    }

    // [U23]: the host's declarations belong to the program.
    let mut hosts: HashMap<String, (usize, &TopDecl)> = HashMap::new();
    for (index, file) in files.iter().enumerate() {
        for decl in &file.decls {
            if let Some((name, Kind::Host, _)) = declared(decl)
                && let Some(&(other, _)) = hosts.get(&name)
                && other != index
            {
                return Err(Error {
                    line: line_of(decl),
                    clause: "U23",
                    message: format!(
                        "the host declaration `{name}` is in two files of the program: here and in {}",
                        match label(other) {
                            Some(path) => format!("`{path}`"),
                            None => "the entry file".to_string(),
                        }
                    ),
                }
                .within(label(index).as_deref()));
            }
            if let Some((name, Kind::Host, _)) = declared(decl) {
                hosts.insert(name, (index, decl));
            }
        }
    }

    // The names of each file's declarations in the core program.
    let mut taken: HashSet<String> = source_names.clone();
    let mut tables: Vec<Table> = Vec::new();
    for (index, file) in files.iter().enumerate() {
        let mut table = Table::new();
        let prefix = if file.path.is_empty() {
            "program".to_string()
        } else {
            stem(&file.path)
        };
        for decl in &file.decls {
            let Some((name, kind, public)) = declared(decl) else {
                continue;
            };
            if kind != Kind::Host
                && let Some(&(host, _)) = hosts.get(&name)
            {
                return Err(Error {
                    line: line_of(decl),
                    clause: "U23",
                    message: format!(
                        "`{name}` is the name of a host declaration{}, which every file of the program sees",
                        match label(host) {
                            Some(path) => format!(" in `{path}`"),
                            None => String::new(),
                        }
                    ),
                }
                .within(label(index).as_deref()));
            }
            if kind == Kind::Trait && name == super::generics::ITERATOR {
                return Err(Error {
                    line: line_of(decl),
                    clause: "U25",
                    message: format!(
                        "`{name}` is the trait of the prelude, which no file declares"
                    ),
                }
                .within(label(index).as_deref()));
            }
            // Check the written type name before an import or a
            // generic instance gives it a new spelling [C1].
            if matches!(kind, Kind::Struct | Kind::Variant) && Type::from_name(&name).is_some() {
                return Err(Error {
                    line: line_of(decl),
                    clause: "C1",
                    message: format!("type `{name}` is declared twice"),
                }
                .within(label(index).as_deref()));
            }
            let declarations = table.entry(name.clone()).or_default();
            if declarations.iter().any(|d| d.kind == kind) {
                continue;
            }
            // Each spelling of an imported file gets a fresh core
            // spelling. Keep it across kinds. A capture of a control
            // uses a matching declared outcome of that name [C4],
            // and [C1] must still see conflicting declarations.
            let shared = if index != entry {
                declarations.first()
            } else if matches!(kind, Kind::Function | Kind::Control) {
                select(declarations, &[Kind::Function, Kind::Control])
            } else {
                None
            };
            let builtin = (kind == Kind::Control && BUILTIN_OPERATIONS.contains(&name.as_str()))
                || (kind == Kind::Function && builtin_expression(&name));
            let core = if let Some(previous) = shared {
                previous.core.clone()
            } else if (index == entry && !builtin) || kind == Kind::Host {
                name.clone()
            } else {
                fresh(&mut taken, format!("{prefix}__{name}"))
            };
            declarations.push(Decl { kind, public, core });
        }
        tables.push(table);
    }
    let parameters = parameter_operations(&files);
    let mut interface_aliases = separate_operations(&files, &parameters, &mut tables, &mut taken);
    separate_controls(
        &files[entry],
        &mut tables[entry],
        &mut taken,
        &mut interface_aliases,
    );
    // Each built-in has a single spelling in the core. Give a
    // callable parameter of that name a spelling which cannot
    // occur in the sources. The same choice works in every
    // control because the parameters are local [U27].
    let parameter_names: HashMap<_, _> = BUILTIN_OPERATIONS
        .into_iter()
        .chain(["trim", "len", "clone", "count"])
        .filter(|name| parameters.contains(*name))
        .map(|name| {
            (
                name.to_string(),
                fresh(&mut taken, format!("{name}_parameter")),
            )
        })
        .collect();
    source_names.extend(taken);

    let argument_names = argument_names(&files, &tables);
    let imported: HashSet<usize> = files
        .iter()
        .flat_map(|file| file.imports.values().copied())
        .collect();
    let mut decls = Vec::new();
    let mut next_method = 0;
    for (index, file) in files.iter().enumerate() {
        // An import's name is not the name of a declaration of its file.
        for decl in &file.decls {
            if let TopDecl::Import(import) = decl
                && tables[index].contains_key(&import.alias)
            {
                return Err(Error {
                    line: import.line,
                    clause: "U21",
                    message: format!(
                        "`{}` names an import and a declaration of this file",
                        import.alias
                    ),
                }
                .within(label(index).as_deref()));
            }
        }
        let mut renamer = Renamer {
            next_method: &mut next_method,
            own: &tables[index],
            entry: &tables[entry],
            aliases: &file.imports,
            tables: &tables,
            hosts: &hosts,
            interface: imported.contains(&index),
            public: None,
            exposing: None,
            parameters: Vec::new(),
            view_parameters: Vec::new(),
            values: HashSet::new(),
            callables: HashSet::new(),
            parameter_names: &parameter_names,
            argument_names: &argument_names,
        };
        for decl in &file.decls {
            let mut decl = decl.clone();
            renamer
                .decl(&mut decl)
                .map_err(|error| error.within(label(index).as_deref()))?;
            decls.push((label(index), decl));
        }
    }
    let renamed = tables[entry]
        .iter()
        .filter_map(|(name, decls)| select(decls, &[Kind::Control]).map(|d| (name, d)))
        .filter(|(name, decl)| **name != decl.core)
        .map(|(name, decl)| (name.clone(), decl.core.clone()))
        .collect();
    let origins = Origins {
        files: files
            .iter()
            .enumerate()
            .map(|(index, file)| Written {
                path: label(index),
                stem: stem(&file.path),
                imports: file.imports.clone().into_iter().collect(),
            })
            .collect(),
        declarations: tables
            .iter()
            .enumerate()
            .flat_map(|(index, table)| table.iter().map(move |(name, decls)| (index, name, decls)))
            .flat_map(|(index, name, decls)| decls.iter().map(move |d| (index, name, d)))
            .filter(|(_, name, decl)| **name != decl.core)
            .map(|(index, name, decl)| (decl.core.clone(), (index, name.clone())))
            .collect(),
        hosts: hosts
            .iter()
            .map(|(name, (index, _))| (name.clone(), *index))
            .collect(),
        parameters: parameter_names
            .iter()
            .map(|(written, core)| (core.clone(), written.clone()))
            .collect(),
    };
    let surface_names = tables
        .iter()
        .flat_map(|table| table.iter())
        .flat_map(|(name, decls)| decls.iter().map(move |d| (name, d)))
        .filter(|(name, decl)| **name != decl.core)
        .map(|(name, decl)| (decl.core.clone(), name.clone()))
        .chain(
            parameter_names
                .into_iter()
                .map(|(written, core)| (core, written)),
        )
        .collect();
    let ordering_modules = files
        .iter()
        .zip(&tables)
        .filter_map(|(file, declarations)| {
            if !is_standard_ordering(&file.source) {
                return None;
            }
            Some(OrderingModule {
                merge: lookup(declarations, "merge_adjacent", &[Kind::Control])?
                    .core
                    .clone(),
                slide: lookup(declarations, "slide_owner", &[Kind::Control])?
                    .core
                    .clone(),
                comparator: lookup(declarations, "comparator", &[Kind::Trait])?
                    .core
                    .clone(),
            })
        })
        .collect();
    Ok(Merged {
        ordering_modules,
        decls,
        source_names,
        renamed,
        surface_names,
        interface_aliases,
        origins,
    })
}

/// An input has to match every byte. Pin the embedded text as well, so a change
/// to the library keeps its ordinary implementation until its lowering is reviewed.
fn is_standard_ordering(source: &str) -> bool {
    const STANDARD: &str = include_str!("../../library/ordering.rails");
    const EXPECTED: u64 = 0x0b56b537a6d53cd9;
    const fn checksum(bytes: &[u8]) -> u64 {
        let mut i = 0;
        let mut hash = 0xcbf29ce484222325u64;
        while i < bytes.len() {
            hash = (hash ^ bytes[i] as u64).wrapping_mul(0x100000001b3);
            i += 1;
        }
        hash
    }
    const REVIEWED: bool = checksum(STANDARD.as_bytes()) == EXPECTED;
    REVIEWED && source == STANDARD
}

/// Gives every name of one file's declarations its name in the core program.
struct Renamer<'a> {
    /// Method calls keep their identity across all instances, including
    /// calls on the same line and in different files ([U20], RS58).
    next_method: &'a mut usize,
    own: &'a Table,
    /// Entry declarations keep their source names in the core program.
    /// An unresolved name in another file must never pick one up.
    entry: &'a Table,
    aliases: &'a HashMap<String, usize>,
    tables: &'a [Table],
    hosts: &'a HashMap<String, (usize, &'a TopDecl)>,
    /// Whether another file imports this one, so that its `pub`
    /// declarations are an interface ([U22]).
    interface: bool,
    /// The `pub` declaration whose signature is being read, in a file that
    /// is an interface.
    public: Option<String>,
    /// The associated type being read of an implementation that is visible
    /// outside its file, as an error names it: it names only `pub`
    /// declarations of the file ([U25]).
    exposing: Option<String>,
    /// The type parameters of the declaration being read ([U24]): a type
    /// `item` or `order.item` that names one is no declaration of a file.
    parameters: Vec<String>,
    // [U24] Parameters bound by iterator stand for views.
    view_parameters: Vec<String>,
    /// Names in scope that can hide declarations of this file. A value
    /// hides a callable operand ([U27]) or the head of a constructor
    /// written without its braces (surface section 4).
    values: HashSet<String>,
    /// Only callable parameters can stand in for the operation of a
    /// call. An ordinary value with its name does not do so.
    callables: HashSet<String>,
    parameter_names: &'a HashMap<String, String>,
    argument_names: &'a super::generics::TraitNames<'a>,
}

type Done = Result<(), Error>;

fn callable_signature(name: &str, parameters: &[Parameter], line: u32) -> Done {
    crate::resolve::callable_signature(name, parameters, line).map_err(|e| Error {
        line: e.line,
        clause: e.clause,
        message: e.message,
    })
}

impl Renamer<'_> {
    fn method_site(&mut self, site: &mut usize) {
        *self.next_method += 1;
        *site = *self.next_method;
    }

    /// The core name of a declaration of this file of one of `kinds`.
    fn own_name(&self, name: &str, kinds: &[Kind], line: u32) -> Result<Option<String>, Error> {
        let Some(decl) = lookup(self.own, name, kinds) else {
            return Ok(None);
        };
        if let Some(public) = &self.public
            && !decl.public
            && decl.kind != Kind::Host
        {
            return fail(
                line,
                "U22",
                format!(
                    "the `pub` declaration `{public}` names `{name}`, which is not `pub` in its file"
                ),
            );
        }
        if let Some(exposing) = &self.exposing
            && !decl.public
            && decl.kind != Kind::Host
        {
            return fail(
                line,
                "U25",
                format!("{exposing} names `{name}`, which is not `pub` in its file"),
            );
        }
        Ok(Some(decl.core.clone()))
    }

    /// The core name of `a.m`, for an import `a`: the `pub` declaration `m`
    /// of that file, of one of `kinds`. `None` where `a` is no import.
    fn qualified(&self, name: &str, kinds: &[Kind], line: u32) -> Result<Option<String>, Error> {
        let Some((head, member)) = name.split_once('.') else {
            return Ok(None);
        };
        let Some(&module) = self.aliases.get(head) else {
            return Ok(None);
        };
        if member.contains('.') {
            return fail(line, "U22", format!("`{name}` names no declaration"));
        }
        let Some(decls) = self.tables[module].get(member) else {
            return fail(
                line,
                "U22",
                format!("the file imported as `{head}` has no declaration `{member}`"),
            );
        };
        // Without a match, report the first declaration as before.
        let decl = select(decls, kinds).unwrap_or(&decls[0]);
        if decl.kind == Kind::Host {
            return fail(
                line,
                "U23",
                format!("`{member}` is a host declaration, which every file names as `{member}`"),
            );
        }
        if !kinds.contains(&decl.kind) {
            return fail(
                line,
                "U22",
                format!(
                    "`{name}` is {}, where {} is expected",
                    decl.kind.describe(),
                    kinds
                        .iter()
                        .map(|kind| kind.describe())
                        .collect::<Vec<_>>()
                        .join(" or ")
                ),
            );
        }
        if !decl.public {
            return fail(
                line,
                "U22",
                format!("`{member}` is not `pub` in the file imported as `{head}`"),
            );
        }
        Ok(Some(decl.core.clone()))
    }

    /// A name of a declaration where one of `kinds` stands: qualified, or of
    /// this file, or left as it is (a built-in, a host declaration, or a name
    /// that the elaborator refuses).
    fn rename(&self, name: &mut String, kinds: &[Kind], line: u32) -> Done {
        if let Some(core) = self.qualified(name, kinds, line)? {
            *name = core;
        } else if let Some(core) = self.own_name(name, kinds, line)? {
            *name = core;
        } else if self.interface
            && let Some(decl) = lookup(self.entry, name, kinds)
            && decl.core == *name
            && decl.kind != Kind::Host
        {
            return fail(
                line,
                "U22",
                format!(
                    "`{name}` names {} in the entry file, outside this file",
                    decl.kind.describe()
                ),
            );
        }
        Ok(())
    }

    /// [U27] A parameter of callable type can have the same name as
    /// a declaration. Give the call the local name of the parameter.
    fn operation(&self, name: &mut String, kinds: &[Kind], line: u32) -> Done {
        if self.callables.contains(name.as_str()) {
            self.parameter_name(name);
            return Ok(());
        }
        self.rename(name, kinds, line)
    }

    /// A name that a statement binds: never the name of an import ([U21]).
    fn binder(&mut self, name: &str, line: u32) -> Done {
        if self.aliases.contains_key(name) {
            return fail(
                line,
                "U21",
                format!("`{name}` names an import and cannot name a value"),
            );
        }
        if self.own.contains_key(name)
            || self.entry.contains_key(name)
            || self.callables.contains(name)
        {
            self.values.insert(name.to_string());
        }
        Ok(())
    }

    /// A loop sees the enclosing values, and only its named leaves
    /// bind names outside ([W4], [U9]). Lambdas and conditions can
    /// also add names for one expression.
    fn nested(&mut self, visit: impl FnOnce(&mut Self) -> Done) -> Done {
        let outer = self.values.clone();
        let callables = self.callables.clone();
        let result = visit(self);
        self.values = outer;
        self.callables = callables;
        result
    }

    /// The operands of a call of a control. A name of a function or a
    /// control, of this file or `a.f` of an import, may be the operand for a
    /// callable parameter ([U27]), and is renamed as its declaration is,
    /// unless a value of that name is bound before it.
    fn operands(&mut self, arguments: &mut [Expr], line: u32) -> Done {
        const CALLABLE: [Kind; 2] = [Kind::Function, Kind::Control];
        for argument in arguments {
            match argument {
                Expr::Name(name)
                    if !self.values.contains(name.as_str())
                        && !self.aliases.contains_key(name.as_str()) =>
                {
                    self.rename(name, &CALLABLE, line)?;
                }
                Expr::Field(base, member) if matches!(base.as_ref(), Expr::Name(head) if self.aliases.contains_key(head.as_str())) =>
                {
                    let Expr::Name(head) = base.as_ref() else {
                        unreachable!();
                    };
                    let qualified = format!("{head}.{member}");
                    let core = self
                        .qualified(&qualified, &CALLABLE, line)?
                        .expect("an import");
                    *argument = Expr::Name(core);
                }
                other => self.expr(other, line)?,
            }
        }
        Ok(())
    }

    fn decl(&mut self, decl: &mut TopDecl) -> Done {
        self.values.clear();
        self.callables.clear();
        let names = |generics: &[super::Generic]| -> Vec<String> {
            generics
                .iter()
                .map(|generic| generic.name.clone())
                .collect()
        };
        self.parameters = match &*decl {
            TopDecl::Struct(_, generics, _) | TopDecl::Function(_, _, generics, _) => {
                names(generics)
            }
            TopDecl::Variant(var) => names(&var.generics),
            TopDecl::Control(control) => names(&control.generics),
            _ => Vec::new(),
        };
        // The trait that bounds a type parameter ([G11]), which a `pub`
        // declaration names in its signature ([U22]).
        let line = line_of(decl);
        let owner = match &*decl {
            TopDecl::Struct(st, ..) => Some((st.public, st.name.clone())),
            TopDecl::Function(function, public, ..) => Some((*public, function.name.clone())),
            TopDecl::Variant(var) => Some((var.public, var.name.clone())),
            TopDecl::Control(control) => Some((control.public, control.name.clone())),
            _ => None,
        };
        if let Some((public, name)) = owner {
            self.signature(public, &name);
        }
        let generics = match decl {
            TopDecl::Struct(_, generics, _) | TopDecl::Function(_, _, generics, _) => {
                Some(generics)
            }
            TopDecl::Variant(var) => Some(&mut var.generics),
            TopDecl::Control(control) => Some(&mut control.generics),
            _ => None,
        };
        self.view_parameters.clear();
        for generic in generics.into_iter().flatten() {
            if let Some(bound) = &mut generic.bound {
                self.rename(bound, &[Kind::Trait], line)?;
                if bound == super::generics::ITERATOR {
                    self.view_parameters.push(generic.name.clone());
                }
            }
        }
        self.public = None;
        match decl {
            TopDecl::Blank | TopDecl::Comment(_) | TopDecl::Import(_) => Ok(()),
            TopDecl::AssociatedType(..) => Ok(()),
            TopDecl::Trait(declaration) => {
                let line = declaration.line;
                let written = declaration.name.clone();
                self.signature(declaration.public, &declaration.name);
                self.rename(&mut declaration.name, &[Kind::Trait], line)?;
                self.public = None;
                self.trait_items(
                    &mut declaration.items,
                    declaration.public.then_some(&written),
                    None,
                )
            }
            TopDecl::Implement(implementation) => {
                let line = implementation.line;
                // [U25]: the file of an implementation declares its trait or
                // its type.
                let owned = |name: &str, kinds: &[Kind]| lookup(self.own, name, kinds).is_some();
                let type_name = match &implementation.ty {
                    Type::Named(name) | Type::Applied(name, _) => Some(name.as_str()),
                    _ => None,
                };
                if !owned(&implementation.trait_name, &[Kind::Trait])
                    && !type_name.is_some_and(|name| owned(name, &[Kind::Struct, Kind::Variant]))
                {
                    return fail(
                        line,
                        "U25",
                        format!(
                            "an implementation of `{}` is in the file that declares the trait or the type",
                            implementation.trait_name
                        ),
                    );
                }
                if implementation.trait_name.contains('.')
                    && self
                        .qualified(&implementation.trait_name, &[Kind::Trait], line)?
                        .is_none()
                {
                    return fail(
                        line,
                        "U22",
                        format!("`{}` names no trait", implementation.trait_name),
                    );
                }
                // [U25]: an implementation is visible outside its file where
                // its trait and its type are; its associated types then name
                // only `pub` declarations of the file. A qualified name and
                // a built-in type are visible.
                let visible = |name: &str, kinds: &[Kind]| match lookup(self.own, name, kinds) {
                    Some(decl) => decl.public,
                    _ => true,
                };
                let exposed = (self.interface
                    && visible(&implementation.trait_name, &[Kind::Trait])
                    && type_name.is_none_or(|name| visible(name, &[Kind::Struct, Kind::Variant])))
                .then(|| {
                    format!(
                        "the implementation of `{}` for `{}` is visible outside its file, and its type",
                        implementation.trait_name,
                        super::format_surface_type(&implementation.ty)
                    )
                });
                self.rename(&mut implementation.trait_name, &[Kind::Trait], line)?;
                self.ty(&mut implementation.ty, line)?;
                self.trait_items(&mut implementation.items, None, exposed.as_deref())
            }
            TopDecl::Struct(st, ..) => {
                let line = st.line;
                self.signature(st.public, &st.name);
                self.rename(&mut st.name, &[Kind::Struct], line)?;
                self.fields(&mut st.fields, line)?;
                self.public = None;
                Ok(())
            }
            TopDecl::Variant(var) => {
                let line = var.line;
                self.signature(var.public, &var.name);
                self.rename(&mut var.name, &[Kind::Variant], line)?;
                for constructor in &mut var.constructors {
                    self.fields(&mut constructor.ctor.fields, line)?;
                }
                self.public = None;
                Ok(())
            }
            TopDecl::Resource(resource, _) => self.policies(&mut resource.keeps, resource.line),
            // What a policy speaks of is no part of a signature, so one that
            // is `pub` may name what its file keeps to itself ([U22]).
            TopDecl::Policy(policy) => {
                let line = policy.line;
                self.rename(&mut policy.name, &[Kind::Policy], line)?;
                policy.each_name(&mut |name, is_group, line| {
                    let (kinds, clause, what) = if is_group {
                        ([Kind::Outcome], "U30", "names no outcome")
                    } else {
                        ([Kind::Control], "U22", "names no control")
                    };
                    if name.contains('.') && self.qualified(name, &kinds, line)?.is_none() {
                        return fail(line, clause, format!("`{name}` {what}"));
                    }
                    self.rename(name, &kinds, line)
                })
            }
            // [U31]: a control of this file.
            TopDecl::Require(require) => {
                let line = require.line;
                let Some(control) = self.own_name(&require.control, &[Kind::Control], line)? else {
                    return fail(
                        line,
                        "U31",
                        format!("`{}` is no control that this file defines", require.control),
                    );
                };
                require.control = control;
                self.policies(&mut require.policies, line)
            }
            TopDecl::Outcome(outcome) => {
                let line = outcome.line;
                self.signature(outcome.public, &outcome.name);
                self.rename(&mut outcome.name, &[Kind::Outcome], line)?;
                for alternative in &mut outcome.alternatives {
                    self.fields(&mut alternative.alt.fields, alternative.line)?;
                }
                self.public = None;
                Ok(())
            }
            TopDecl::Function(function, public, ..) => {
                let line = function.line;
                callable_signature(&function.name, &function.parameters, line)?;
                self.signature(*public, &function.name);
                self.rename(&mut function.name, &[Kind::Function], line)?;
                self.parameters(&mut function.parameters, line)?;
                self.ty(&mut function.result, line)?;
                self.public = None;
                if let Some(pre) = &mut function.precondition {
                    self.expr(pre, line)?;
                }
                self.expr(&mut function.body, line)
            }
            TopDecl::Boundary(bnd) => {
                let line = bnd.line;
                self.rename(&mut bnd.name, &[Kind::Boundary], line)?;
                self.parameters(&mut bnd.parameters, line)?;
                self.ty(&mut bnd.message.ty, bnd.contingency_line)?;
                self.items(&mut bnd.body)?;
                self.values.clear();
                for name in &bnd.retains {
                    self.binder(name, line)?;
                }
                self.binder(&bnd.message.name, bnd.contingency_line)?;
                self.items(&mut bnd.contingency)
            }
            TopDecl::Control(control) => {
                callable_signature(&control.name, &control.parameters, control.line)?;
                if !control.external {
                    self.signature(control.public, &control.name);
                    self.rename(&mut control.name, &[Kind::Control], control.line)?;
                }
                self.control(control)
            }
        }
    }

    /// Starts the signature of a declaration: one that is `pub` in a file
    /// that another imports names only `pub` declarations of its file
    /// ([U22]).
    fn signature(&mut self, public: bool, name: &str) {
        self.public = (public && self.interface).then(|| name.to_string());
    }

    fn control(&mut self, control: &mut SurfaceControl) -> Done {
        // Each control of a trait or implementation starts a fresh body too.
        self.values.clear();
        let line = control.line;
        self.parameters(&mut control.parameters, line)?;
        if let SurfaceContract::Entries(entries) = &mut control.contract {
            let single = entries.len() == 1;
            for entry in entries {
                match entry {
                    SurfaceContractEntry::Group(group, line)
                    | SurfaceContractEntry::Named(group, line) => {
                        if self.qualified(group, &[Kind::Outcome], *line)?.is_none()
                            && group.contains('.')
                        {
                            return fail(*line, "G2", format!("`{group}` names no outcome"));
                        }
                        self.rename(group, &[Kind::Outcome], *line)?;
                    }
                    SurfaceContractEntry::Alt(alternative, line) => {
                        // [G2] Only this file can tell whether a bare
                        // name denotes a group or a single alternative.
                        let name = &alternative.name;
                        if single
                            && alternative.fields.is_empty()
                            && alternative.condition.is_none()
                        {
                            let core = if name.contains('.') {
                                self.qualified(name, &[Kind::Outcome], *line)?
                            } else {
                                self.own_name(name, &[Kind::Outcome], *line)?
                            };
                            if let Some(core) = core {
                                *entry = SurfaceContractEntry::Named(core, *line);
                                continue;
                            }
                        }
                        if name.contains('.') {
                            return fail(
                                *line,
                                "G1",
                                format!(
                                    "`{name}` is not an alternative, nor the one outcome of a contract"
                                ),
                            );
                        }
                        self.fields(&mut alternative.fields, *line)?;
                        if let Some(condition) = &mut alternative.condition {
                            self.nested(|this| {
                                for field in &alternative.fields {
                                    this.callables.remove(&field.name);
                                    this.binder(&field.name, *line)?;
                                }
                                this.expr(condition, *line)
                            })?;
                        }
                    }
                }
            }
        }
        self.public = None;
        if let Some(pre) = &mut control.precondition {
            self.expr(pre, line)?;
        }
        self.items(&mut control.body)
    }

    /// The items of a trait or an implementation: `self` and the associated
    /// types are no declarations of a file, and a control is named by the
    /// trait. The signatures of the `pub` trait `public` name `pub`
    /// declarations only ([U22]).
    /// The items of a trait, whose signatures are those of `public` where it
    /// is `pub`, or of an implementation, whose associated types name only
    /// `pub` declarations where it is visible outside its file (`exposed`
    /// begins the error).
    /// The policies that a requirement or a resource names ([U31]).
    fn policies(&self, names: &mut [String], line: u32) -> Done {
        for name in names {
            let of = self.qualified(name, &[Kind::Policy], line)?;
            if of.is_none() && lookup(self.own, name, &[Kind::Policy]).is_none() {
                return fail(
                    line,
                    "U31",
                    format!("`{name}` is no policy of this file or of one it imports"),
                );
            }
            self.rename(name, &[Kind::Policy], line)?;
        }
        Ok(())
    }

    fn trait_items(
        &mut self,
        items: &mut [super::TraitItem],
        public: Option<&str>,
        exposed: Option<&str>,
    ) -> Done {
        let parameters = super::trait_parameters(items);
        for item in items {
            self.parameters = parameters.clone();
            match item {
                super::TraitItem::Blank | super::TraitItem::Comment(_) => {}
                super::TraitItem::Type(super::AssociatedType {
                    name, value, line, ..
                }) => {
                    if let Some(value) = value {
                        // [U25] A type cannot be given by itself. Its own
                        // name is the type of this file, where it has one,
                        // or a resource of the host. A caller's type does
                        // not count, so decide it before the files merge.
                        if lookup(self.own, name, &[Kind::Struct, Kind::Variant]).is_some()
                            || matches!(self.hosts.get(name), Some((_, TopDecl::Resource(..))))
                        {
                            self.parameters.retain(|parameter| parameter != name);
                        } else if super::written_components(value)
                            .any(|ty| matches!(ty, Type::Named(own) if own == name))
                        {
                            return fail(
                                *line,
                                "U25",
                                format!("the associated type `{name}` depends on itself"),
                            );
                        }
                        self.exposing = exposed.map(|exposed| format!("{exposed} `{name}`"));
                        let renamed = self.ty(value, *line);
                        self.exposing = None;
                        renamed?;
                    }
                }
                super::TraitItem::Control(control) => {
                    callable_signature(&control.name, &control.parameters, control.line)?;
                    // A trait names its controls. Only the types and
                    // the body look up declarations of this file.
                    if let Some(owner) = public {
                        self.signature(true, owner);
                    }
                    self.control(control)?;
                }
            }
        }
        self.parameters.clear();
        Ok(())
    }

    fn parameters(&mut self, parameters: &mut [Parameter], line: u32) -> Done {
        for parameter in parameters.iter() {
            if matches!(parameter.ty, Type::Callable(_)) {
                self.callables.insert(parameter.name.clone());
            }
        }
        for parameter in parameters {
            self.variable(&mut parameter.name, line)?;
            self.ty(&mut parameter.ty, line)?;
        }
        Ok(())
    }

    /// [W4] Use the same name at every binder of one variable.
    /// This also keeps an invalid second binding visible to the core.
    fn variable(&mut self, name: &mut String, line: u32) -> Done {
        self.binder(name, line)?;
        self.parameter_name(name);
        Ok(())
    }

    fn parameter_name(&self, name: &mut String) {
        if self.callables.contains(name.as_str())
            && let Some(local) = self.parameter_names.get(name.as_str())
        {
            name.clone_from(local);
        }
    }

    /// The fields of a struct, a constructor or an alternative: their names
    /// are no values of the file.
    fn fields(&mut self, fields: &mut [Parameter], line: u32) -> Done {
        for field in fields {
            self.ty(&mut field.ty, line)?;
        }
        Ok(())
    }

    fn ty(&mut self, ty: &mut Type, line: u32) -> Done {
        self.component(ty, line, false)
    }

    // [W6] Check the written argument, even when no field uses
    // the parameter. The iterator state in [U25] is inferred at a
    // call and can still be a view.
    fn check_view_argument(&self, name: &str, line: u32, argument: bool) -> Done {
        if argument && self.argument_names.is_view(name) {
            return fail(
                line,
                "W6",
                format!("view type `{name}` may not occur inside a type argument"),
            );
        }
        Ok(())
    }

    fn component(&mut self, ty: &mut Type, line: u32, argument: bool) -> Done {
        match ty {
            Type::Named(name)
                if self
                    .parameters
                    .iter()
                    .any(|parameter| name.split('.').next() == Some(parameter.as_str())) =>
            {
                if argument && self.view_parameters.contains(name) {
                    return fail(
                        line,
                        "W6",
                        format!("iterator state `{name}` may not occur inside a type argument"),
                    );
                }
                Ok(())
            }
            Type::Applied(name, arguments) => {
                self.rename(name, &[Kind::Struct, Kind::Variant], line)?;
                self.check_view_argument(name, line, argument)?;
                for argument in arguments {
                    self.component(argument, line, true)?;
                }
                Ok(())
            }
            Type::Named(name) => {
                let types = &[Kind::Struct, Kind::Variant];
                if lookup(self.own, name, types).is_none()
                    && lookup(self.own, name, &[Kind::Outcome, Kind::Control]).is_some()
                {
                    return fail(
                        line,
                        "C1",
                        format!(
                            "`{name}` is not a declared type. Write `outcome<{name}>` for a captured value"
                        ),
                    );
                }
                self.rename(name, types, line)?;
                self.check_view_argument(name, line, argument)?;
                if argument && !self.argument_names.has_data(name) {
                    return fail(line, "C1", format!("`{name}` is not a declared type"));
                }
                Ok(())
            }
            Type::OutcomeNamed(name) => {
                self.rename(name, &[Kind::Outcome, Kind::Control], line)?;
                if argument && !self.argument_names.has_contract(name) {
                    return fail(
                        line,
                        "C1",
                        format!("`{name}` is not a declared outcome or control"),
                    );
                }
                Ok(())
            }
            Type::TasksNamed(_) if argument => fail(
                line,
                "W11",
                "`tasks⟨f⟩` is only allowed as the type of a mutable local bound by `~x : tasks⟨f⟩ := tasks⟨f⟩()`",
            ),
            Type::Ref(_, _) if argument => fail(
                line,
                "W6",
                "borrow types `&τ` and `&~τ` may not occur inside a type argument",
            ),
            Type::TasksNamed(name) => self.rename(name, &[Kind::Control], line),
            Type::Vector(element)
            | Type::Box(element)
            | Type::Cell(element)
            | Type::Promise(element)
            | Type::Future(element) => self.component(element, line, argument),
            Type::Map(key, value) => {
                self.component(key, line, argument)?;
                self.component(value, line, argument)
            }
            Type::Ref(_, inner) => self.component(inner, line, argument),
            Type::Callable(callable) => {
                for parameter in &mut callable.parameters {
                    self.component(parameter, line, argument)?;
                }
                match &mut callable.result {
                    CallableResult::Function(result) => self.component(result, line, argument),
                    CallableResult::Control(alternatives) => {
                        for (_, fields) in alternatives {
                            for (_, ty) in fields {
                                self.component(ty, line, argument)?;
                            }
                        }
                        Ok(())
                    }
                }
            }
            Type::Bool
            | Type::Int(_)
            | Type::Float(_)
            | Type::String
            | Type::Struct(..)
            | Type::Variant(..)
            | Type::Resource(..)
            | Type::Outcome(..)
            | Type::Tasks(..) => Ok(()),
        }
    }

    /// [U12, U22] Only the method spelling can have a module
    /// as its receiver. A bare call has not been resolved yet.
    fn imported_method(&self, expr: &Expr) -> Option<String> {
        let (head, member) = match expr {
            Expr::Len(value) | Expr::Clone(value) => {
                let Expr::Name(head) = value.as_ref() else {
                    return None;
                };
                (
                    head,
                    if matches!(expr, Expr::Len(_)) {
                        "len"
                    } else {
                        "clone"
                    },
                )
            }
            Expr::Count(head) => (head, "count"),
            Expr::Call(name, args) if name == super::TRIM_METHOD => {
                let [Expr::Name(head)] = args.as_slice() else {
                    return None;
                };
                (head, "trim")
            }
            _ => return None,
        };
        self.aliases
            .contains_key(head)
            .then(|| format!("{head}.{member}"))
    }

    fn expr(&mut self, expr: &mut Expr, line: u32) -> Done {
        if let Some(name) = self.imported_method(expr) {
            *expr = Expr::Call(name, Vec::new());
        }
        match expr {
            Expr::Integer(_)
            | Expr::Float(_)
            | Expr::Boolean(_)
            | Expr::String(_)
            | Expr::EmptyMap => Ok(()),
            Expr::TasksEmpty(_) => Ok(()),
            Expr::Old(name) | Expr::Count(name) => {
                self.parameter_name(name);
                Ok(())
            }
            Expr::Name(name) => {
                if self.aliases.contains_key(name.as_str()) {
                    return fail(
                        line,
                        "U21",
                        format!("`{name}` names an import, not a value"),
                    );
                }
                self.parameter_name(name);
                Ok(())
            }
            Expr::Field(base, member) => {
                // `V.c`, a constructor without a payload ([G7b]), and
                // `a.V.c` of an import.
                if let Expr::Name(variant) = base.as_mut() {
                    if self.aliases.contains_key(variant.as_str()) {
                        return fail(line, "U22", format!("`{variant}.{member}` is not a value"));
                    }
                    // Bind the type before checking its constructor. Even an
                    // unknown member belongs to the variant of this file.
                    if !self.values.contains(variant.as_str()) {
                        self.rename(variant, &[Kind::Variant], line)?;
                    } else {
                        self.parameter_name(variant);
                    }
                    return Ok(());
                }
                if let Expr::Field(inner, variant) = base.as_mut()
                    && let Expr::Name(head) = inner.as_ref()
                    && self.aliases.contains_key(head.as_str())
                {
                    let qualified = format!("{head}.{variant}");
                    let core = self
                        .qualified(&qualified, &[Kind::Variant], line)?
                        .expect("an import");
                    *base.as_mut() = Expr::Name(core);
                    return Ok(());
                }
                self.expr(base, line)
            }
            Expr::Call(name, arguments) if name == super::TRIM_METHOD => {
                *name = "trim".to_string();
                self.operands(arguments, line)
            }
            Expr::Call(name, arguments) => {
                if let Some((head, member)) = name.split_once('.')
                    && !self.aliases.contains_key(head)
                {
                    // `p.m(ā)` in an expression where `p` is no import
                    // ([U12]).
                    return fail(
                        line,
                        "U12",
                        format!("`{member}` is not a built-in method callable in an expression"),
                    );
                }
                // A built-in expression in an operand can still be
                // hidden by a function or a parameter of this file.
                if !builtin_expression(name)
                    || self.callables.contains(name.as_str())
                    || lookup(self.own, name, &[Kind::Function]).is_some()
                {
                    self.operation(name, &[Kind::Function, Kind::Control], line)?;
                } else if matches!(name.as_str(), "len" | "clone" | "count") {
                    if arguments.len() != 1 {
                        return fail(line, "G8", format!("`{name}` takes one argument"));
                    }
                    let mut value = arguments.pop().expect("one argument");
                    self.expr(&mut value, line)?;
                    *expr = match name.as_str() {
                        "len" => Expr::Len(Box::new(value)),
                        "clone" => Expr::Clone(Box::new(value)),
                        _ => {
                            let Expr::Name(set) = value else {
                                return fail(line, "U19", "`count` takes a task set name");
                            };
                            Expr::Count(set)
                        }
                    };
                    return Ok(());
                } else if name == "bytes" && self.has_control(name) {
                    // A control is not called here, and the call must
                    // not turn into the view (surface section 4.3).
                    return fail(
                        line,
                        "C1",
                        "the bytes of a text stand only in a byte view `&bytes(p)` \
                         where `bytes` is a control",
                    );
                }
                self.operands(arguments, line)
            }
            Expr::Struct(name, fields) => {
                self.rename(name, &[Kind::Struct], line)?;
                for field in fields {
                    self.expr(field, line)?;
                }
                Ok(())
            }
            Expr::Variant(variant, constructor, fields) => {
                if self.aliases.contains_key(variant.as_str()) {
                    // `a.S {ē}`: a struct of an import.
                    let qualified = format!("{variant}.{constructor}");
                    let core = self
                        .qualified(&qualified, &[Kind::Struct], line)?
                        .expect("an import");
                    let fields = std::mem::take(fields);
                    *expr = Expr::Struct(core, fields);
                    return self.expr(expr, line);
                }
                if variant.contains('.')
                    && self.qualified(variant, &[Kind::Variant], line)?.is_none()
                {
                    return fail(line, "U22", format!("`{variant}` names no variant"));
                }
                self.rename(variant, &[Kind::Variant], line)?;
                for field in fields {
                    self.expr(field, line)?;
                }
                Ok(())
            }
            Expr::Borrow(_, inner) => {
                if let Expr::Call(name, arguments) = inner.as_mut()
                    && name == "bytes"
                    && !self.callables.contains(name.as_str())
                    && lookup(self.own, name, &[Kind::Function]).is_none()
                {
                    return self.operands(arguments, line);
                }
                self.expr(inner, line)
            }
            Expr::Move(inner)
            | Expr::Len(inner)
            | Expr::Clone(inner)
            | Expr::Box(inner)
            | Expr::Unary(_, inner) => self.expr(inner, line),
            Expr::Index(base, index) => {
                self.expr(base, line)?;
                self.expr(index, line)
            }
            Expr::Binary(_, left, right) => {
                self.expr(left, line)?;
                self.expr(right, line)
            }
            Expr::Cond(_, condition, chosen, other) | Expr::Slice(condition, chosen, other) => {
                self.expr(condition, line)?;
                self.expr(chosen, line)?;
                self.expr(other, line)
            }
            Expr::Lambda(names, body) => self.nested(|this| {
                for name in names {
                    this.callables.remove(name);
                    this.binder(name, line)?;
                }
                this.expr(body, line)
            }),
            Expr::Vector(items) => {
                for item in items {
                    self.expr(item, line)?;
                }
                Ok(())
            }
        }
    }

    fn exprs(&mut self, exprs: &mut [Expr], line: u32) -> Done {
        for expr in exprs {
            self.expr(expr, line)?;
        }
        Ok(())
    }

    /// A call: `a.f(ā)` for an import `a` is the call of the control `f` of
    /// that file ([U12], [U22]), and `await a.f(ā)` its awaited call. For a
    /// receiver that is a chain of names which starts at no import, only
    /// `take` of a future is awaited in the method form: any other `f`
    /// calls nothing.
    fn call(&mut self, call: &mut SurfaceCall, line: u32) -> Done {
        if let SurfaceCall::AwaitMethod(awaited) = call {
            if let Expr::Name(head) = &awaited.receiver
                && self.aliases.contains_key(head.as_str())
            {
                let qualified = format!("{head}.{}", awaited.method);
                let operation = self
                    .qualified(&qualified, &[Kind::Control], line)?
                    .expect("an import");
                *call = SurfaceCall::Direct {
                    mode: CallMode::Await,
                    operation,
                    arguments: std::mem::take(&mut awaited.arguments),
                };
            } else if awaited.method != "take"
                && let Some(chain) = name_chain(&awaited.receiver)
            {
                return fail(
                    line,
                    "U22",
                    format!("`{chain}.{}` names no control", awaited.method),
                );
            }
        }
        if let SurfaceCall::Method {
            receiver: Expr::Name(head),
            method,
            arguments,
            ..
        } = call
            && self.aliases.contains_key(head.as_str())
        {
            let qualified = format!("{head}.{method}");
            let operation = self
                .qualified(&qualified, &[Kind::Control], line)?
                .expect("an import");
            *call = SurfaceCall::Direct {
                mode: CallMode::Sync,
                operation,
                arguments: std::mem::take(arguments),
            };
        }
        match call {
            SurfaceCall::Direct {
                operation,
                arguments,
                ..
            } => {
                if operation.contains('.')
                    && self.qualified(operation, &[Kind::Control], line)?.is_none()
                {
                    return fail(line, "U22", format!("`{operation}` names no control"));
                }
                self.operation(operation, &[Kind::Control], line)?;
                self.operands(arguments, line)
            }
            SurfaceCall::Method {
                receiver,
                arguments,
                site,
                ..
            } => {
                self.expr(receiver, line)?;
                self.method_site(site);
                self.operands(arguments, line)
            }
            SurfaceCall::AwaitMethod(awaited) => {
                self.expr(&mut awaited.receiver, line)?;
                self.operands(&mut awaited.arguments, line)
            }
        }
    }

    fn items(&mut self, items: &mut [SurfaceItem]) -> Done {
        for item in items {
            match item {
                SurfaceItem::Blank | SurfaceItem::Comment(_) => {}
                SurfaceItem::Stmt(stmt) => self.stmt(stmt)?,
                SurfaceItem::Label { body, .. } => self.stmts(body)?,
            }
        }
        Ok(())
    }

    /// [U23] Both a local control and a host control can supply
    /// the entire value of a binding or an assignment.
    fn has_control(&self, name: &str) -> bool {
        lookup(self.own, name, &[Kind::Control]).is_some()
            || matches!(self.hosts.get(name), Some((_, TopDecl::Control(_))))
    }

    /// [U6, U22] A Boolean decision can start with the spelling
    /// of a control call. Read a function in its own file. Leave
    /// awaited calls and trait receivers to the usual call rules.
    fn boolean_call(&self, call: &mut SurfaceCall) -> Option<Expr> {
        let imported = |head: &str, member: &str| {
            self.aliases.get(head).is_some_and(|&module| {
                lookup(&self.tables[module], member, &[Kind::Function]).is_some()
            })
        };
        let (name, args) = match call {
            SurfaceCall::Method {
                receiver: Expr::Name(head),
                method,
                arguments,
                ..
            } if imported(head, method) => (format!("{head}.{method}"), arguments),
            SurfaceCall::Direct {
                operation,
                arguments,
                mode: CallMode::Sync,
            } if !self.callables.contains(operation.as_str()) => {
                let name = operation.as_str();
                let expression = if let Some((head, member)) = name.split_once('.') {
                    imported(head, member)
                } else if self.has_control(name) {
                    false
                } else if lookup(self.own, name, &[Kind::Function]).is_some() {
                    true
                } else if matches!(Type::from_name(name), Some(Type::Int(_))) {
                    // A float-to-integer decision has truncated and
                    // outside arms. A function in the entry file
                    // cannot take that decision from another file.
                    false
                } else {
                    // Reject a function visible only in the entry file.
                    builtin_expression(name)
                        || (self.interface
                            && !BUILTIN_OPERATIONS.contains(&name)
                            && name != "total_order"
                            && lookup(self.entry, name, &[Kind::Function]).is_some())
                };
                if !expression {
                    return None;
                }
                (std::mem::take(operation), arguments)
            }
            _ => return None,
        };
        Some(Expr::Call(name, std::mem::take(args)))
    }

    /// The arms of a decision: the outcome groups they name, their
    /// patterns and their targets.
    fn arms(&mut self, arms: &mut [SurfaceArm]) -> Done {
        for arm in arms {
            if arm.is_group {
                // `…g`: an outcome group of the callee's contract
                // ([U7]).
                if arm.name.contains('.')
                    && self
                        .qualified(&arm.name, &[Kind::Outcome], arm.line)?
                        .is_none()
                {
                    return fail(arm.line, "U7", format!("`{}` names no outcome", arm.name));
                }
                self.rename(&mut arm.name, &[Kind::Outcome], arm.line)?;
            }
            if let Some(patterns) = &mut arm.patterns {
                self.patterns(patterns, arm.line)?;
            }
            match &mut arm.target {
                ArmTarget::None | ArmTarget::Name(_) | ArmTarget::SameExit => {}
                ArmTarget::AdaptExit(_, payload) => self.exprs(payload, arm.line)?,
                ArmTarget::Value(value) => self.expr(value, arm.line)?,
                ArmTarget::Stmt(stmt) => self.stmt(stmt)?,
                ArmTarget::Block(stmts) => self.stmts(stmts)?,
            }
        }
        Ok(())
    }

    fn stmts(&mut self, stmts: &mut [SurfaceStmt]) -> Done {
        for stmt in stmts {
            self.stmt(stmt)?;
        }
        Ok(())
    }

    fn patterns(&mut self, patterns: &mut [Pattern], line: u32) -> Done {
        for pattern in patterns {
            self.variable(&mut pattern.name, line)?;
            if let Some(ty) = &mut pattern.ty {
                self.ty(ty, line)?;
            }
        }
        Ok(())
    }

    fn place(&mut self, place: &mut Place, line: u32) -> Done {
        self.variable(&mut place.root, line)?;
        for step in &mut place.steps {
            if let PlaceStep::Index(index) = step {
                self.expr(index, line)?;
            }
        }
        Ok(())
    }

    /// [U6] A call supplying the whole value of a binding or assignment can
    /// be a control, even if an expression of that name remains
    /// available inside another expression (surface section 4.3).
    fn binding_value(&mut self, value: &mut Expr, line: u32) -> Done {
        if let Expr::Call(name, arguments) = value
            && builtin_expression(name)
            && self.has_control(name)
        {
            self.operation(name, &[Kind::Control], line)?;
            return self.operands(arguments, line);
        }
        self.expr(value, line)
    }

    fn stmt(&mut self, stmt: &mut SurfaceStmt) -> Done {
        match stmt {
            SurfaceStmt::Written { stmt, .. } => self.stmt(stmt),
            SurfaceStmt::Blank | SurfaceStmt::Comment(_) => Ok(()),
            SurfaceStmt::Bind {
                line,
                name,
                ty,
                value,
                ..
            } => {
                if let Some(ty) = ty {
                    self.ty(ty, *line)?;
                }
                self.binding_value(value, *line)?;
                self.variable(name, *line)
            }
            SurfaceStmt::Unpack {
                line,
                struct_name,
                names,
                value,
            } => {
                self.rename(struct_name, &[Kind::Struct], *line)?;
                self.expr(value, *line)?;
                for name in names {
                    self.variable(name, *line)?;
                }
                Ok(())
            }
            SurfaceStmt::Capture {
                line,
                name,
                ty,
                call,
                ..
            } => {
                if let Some(ty) = ty {
                    self.ty(ty, *line)?;
                }
                self.call(call, *line)?;
                self.variable(name, *line)
            }
            SurfaceStmt::Assign { line, name, value } => {
                self.variable(name, *line)?;
                self.binding_value(value, *line)
            }
            SurfaceStmt::AssignPlace {
                line,
                target,
                value,
            } => {
                self.place(target, *line)?;
                self.binding_value(value, *line)
            }
            SurfaceStmt::Oblige { line, formula } => self.expr(formula, *line),
            SurfaceStmt::Test {
                line,
                condition,
                body,
                ..
            } => {
                self.expr(condition, *line)?;
                self.stmts(body)
            }
            SurfaceStmt::Decide {
                line,
                operand,
                arms,
                gives,
                ..
            } => {
                let line = *line;
                match gives {
                    None | Some(ValueSlot::Bind { ty: None, .. }) => {}
                    Some(ValueSlot::Bind { ty: Some(ty), .. }) => self.ty(ty, line)?,
                    Some(ValueSlot::Assign(name)) => self.variable(name, line)?,
                    Some(ValueSlot::AssignPlace(target)) => self.place(target, line)?,
                }
                if let SurfaceOperand::Call(call) = operand
                    && let Some(expr) = self.boolean_call(call)
                {
                    *operand = SurfaceOperand::Expr(expr);
                }
                match operand {
                    SurfaceOperand::Call(call) => self.call(call, line)?,
                    SurfaceOperand::AwaitNext(_) => {}
                    SurfaceOperand::Expr(expr) => self.expr(expr, line)?,
                    // The operands of `await first` and their arms ([U28]).
                    SurfaceOperand::First(lines) => {
                        // Every operand precedes every binder ([U28]).
                        for first in lines.iter_mut() {
                            if let SurfaceOperand::Call(call) = &mut first.operand {
                                self.call(call, first.line)?;
                            }
                        }
                        for first in lines {
                            self.arms(&mut first.arms)?;
                        }
                    }
                }
                self.arms(arms)?;
                if let Some(ValueSlot::Bind { name, .. }) = gives {
                    self.variable(name, line)?;
                }
                Ok(())
            }
            SurfaceStmt::Forward { line, call } => self.call(call, *line),
            SurfaceStmt::Call {
                line,
                operation,
                arguments,
                ..
            } => {
                if operation.contains('.')
                    && self
                        .qualified(operation, &[Kind::Control], *line)?
                        .is_none()
                {
                    return fail(*line, "U22", format!("`{operation}` names no control"));
                }
                self.operation(operation, &[Kind::Control], *line)?;
                self.operands(arguments, *line)
            }
            SurfaceStmt::Spawn {
                line,
                operation,
                arguments,
                ..
            } => {
                if operation.contains('.')
                    && self
                        .qualified(operation, &[Kind::Control], *line)?
                        .is_none()
                {
                    return fail(*line, "U22", format!("`{operation}` names no control"));
                }
                self.operation(operation, &[Kind::Control], *line)?;
                self.exprs(arguments, *line)
            }
            SurfaceStmt::Cancel { .. } => Ok(()),
            SurfaceStmt::MethodCall {
                line,
                gives,
                receiver,
                site,
                method,
                arguments,
            } => {
                if let Expr::Name(head) = receiver
                    && self.aliases.contains_key(head.as_str())
                {
                    let qualified = format!("{head}.{method}");
                    if let Some(slot) = gives {
                        // The right side names an imported declaration, which
                        // may be a function as well as a control [U22].
                        *stmt =
                            slot.statement(*line, Expr::Call(qualified, std::mem::take(arguments)));
                        return self.stmt(stmt);
                    }
                    let operation = self
                        .qualified(&qualified, &[Kind::Control], *line)?
                        .expect("an import");
                    let mut arguments = std::mem::take(arguments);
                    self.operands(&mut arguments, *line)?;
                    *stmt = SurfaceStmt::Call {
                        line: *line,
                        mode: CallMode::Sync,
                        operation,
                        arguments,
                    };
                    return Ok(());
                }
                match gives {
                    Some(ValueSlot::Bind { ty: Some(ty), .. }) => self.ty(ty, *line)?,
                    Some(ValueSlot::Assign(name)) => self.variable(name, *line)?,
                    Some(ValueSlot::AssignPlace(target)) => self.place(target, *line)?,
                    _ => {}
                }
                self.expr(receiver, *line)?;
                self.method_site(site);
                self.operands(arguments, *line)?;
                if let Some(ValueSlot::Bind { name, .. }) = gives {
                    self.variable(name, *line)?;
                }
                Ok(())
            }
            SurfaceStmt::Loop {
                line,
                parameters,
                invariant,
                body,
                ..
            } => {
                let line = *line;
                for parameter in parameters.iter_mut() {
                    self.ty(&mut parameter.ty, line)?;
                    self.expr(&mut parameter.initial, line)?;
                }
                self.nested(|this| {
                    for parameter in parameters {
                        this.variable(&mut parameter.name, line)?;
                    }
                    if let Some(invariant) = invariant {
                        this.expr(&mut invariant.formula, invariant.line)?;
                    }
                    this.items(body)
                })?;
                self.loop_exports(body)
            }
            SurfaceStmt::ForAll {
                line,
                names,
                collection,
                until,
                body,
            } => {
                self.expr(collection, *line)?;
                if let Some(until) = until {
                    self.expr(until, *line)?;
                }
                self.nested(|this| {
                    for name in names {
                        this.variable(name, *line)?;
                    }
                    this.items(body)
                })?;
                self.loop_exports(body)
            }
            SurfaceStmt::Supervise {
                line,
                boundary,
                arguments,
            } => {
                self.rename(boundary, &[Kind::Boundary], *line)?;
                self.exprs(arguments, *line)
            }
            SurfaceStmt::Again {
                line, arguments, ..
            } => self.exprs(arguments, *line),
            SurfaceStmt::Leave { line, outputs, .. } => {
                for LeaveOut { name, value, .. } in outputs {
                    self.parameter_name(name);
                    self.expr(value, *line)?;
                }
                Ok(())
            }
            SurfaceStmt::Exit { line, payload, .. } => self.exprs(payload, *line),
            SurfaceStmt::ExitOutcome { .. } => Ok(()),
            SurfaceStmt::Fault { line, message, .. } => self.expr(message, *line),
            SurfaceStmt::Terminate { line, value } => match value {
                Some(value) => self.expr(value, *line),
                None => Ok(()),
            },
            SurfaceStmt::Escalate { .. }
            | SurfaceStmt::Recover { .. }
            | SurfaceStmt::Impossible { .. } => Ok(()),
        }
    }

    fn loop_exports(&mut self, body: &[SurfaceItem]) -> Done {
        let mut leaves = Vec::new();
        super::collect_loop_leaves(body, &mut leaves);
        for (line, alternative, outputs) in leaves {
            if alternative.is_some() {
                for output in outputs {
                    self.binder(&output.name, line)?;
                }
            }
        }
        Ok(())
    }
}
