//! Where each declaration of a core program was written, and how the files
//! of the program write its name.
//!
//! The declarations of an imported file have names of their own in the core
//! (`unit__half`), and so has a declaration of the entry file that shares
//! its name with a built-in operation. A message speaks of the program that
//! was written, so it names a declaration as the file it is about would.

use std::collections::{BTreeMap, HashMap};

/// A file of a program: its path, unless it is the entry file, and the
/// positions of the files it imports, by the names it gives them.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct Written {
    pub path: Option<String>,
    pub stem: String,
    pub imports: BTreeMap<String, usize>,
}

/// The files of a program, the entry file last, and its core names.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Origins {
    pub(crate) files: Vec<Written>,
    /// By the core name of a declaration, its file and its name there.
    pub(crate) declarations: HashMap<String, (usize, String)>,
    /// The file of each declaration that keeps its name in the core: those of
    /// the host, which every file of the program sees under it ([U23]).
    pub(crate) hosts: HashMap<String, usize>,
    /// Names that the reader gave a parameter, as they were written.
    pub(crate) parameters: HashMap<String, String>,
}

impl Origins {
    /// The position of the file that holds the declaration. The name of an
    /// instance begins with its template's ([U24]). The entry file holds
    /// what has no origin of its own.
    fn file_of(&self, declaration: &str) -> usize {
        let template = declaration.split('⟨').next().unwrap_or_default();
        let named = |name: &str| match self.declarations.get(name) {
            Some((file, _)) => Some(*file),
            None => self.hosts.get(name).copied(),
        };
        named(declaration)
            .or_else(|| named(template))
            .unwrap_or(self.files.len().saturating_sub(1))
    }

    /// The text as the entry file would write its names.
    pub fn shown(&self, text: &str) -> String {
        self.shown_in(text, self.files.len().saturating_sub(1))
    }

    /// The message of the reader. It says which file it is about, unless
    /// that is the entry file ([U21]).
    pub(crate) fn shown_message(&self, message: &str) -> String {
        let named = message
            .strip_prefix("in `")
            .and_then(|rest| rest.split_once("`: "))
            .and_then(|(path, _)| {
                let is_it = |file: &Written| file.path.as_deref() == Some(path);
                self.files.iter().position(is_it)
            });
        match named {
            Some(file) => self.shown_in(message, file),
            None => self.shown(message),
        }
    }

    /// Notes that the file `path` holds the control `name` of an
    /// implementation, whose name begins with that of its trait ([U25]).
    pub(crate) fn implemented_in(&mut self, name: &str, path: Option<&str>) {
        let is_it = |file: &Written| file.path.as_deref() == path;
        if let Some(file) = self.files.iter().position(is_it) {
            self.declarations
                .insert(name.to_string(), (file, name.to_string()));
        }
    }

    /// A message about the declaration, as its file would write the names.
    pub(crate) fn shown_about(&self, text: &str, declaration: &str) -> String {
        self.shown_in(text, self.file_of(declaration))
    }

    /// The path of the file that holds the declaration, unless it is the
    /// entry file.
    pub(crate) fn imported_from(&self, declaration: &str) -> Option<&str> {
        self.files.get(self.file_of(declaration))?.path.as_deref()
    }

    /// Replaces whole identifiers outside string literals.
    fn shown_in(&self, text: &str, file: usize) -> String {
        if self.declarations.is_empty() && self.parameters.is_empty() {
            return text.to_string();
        }
        let mut shown = String::with_capacity(text.len());
        let mut rest = text;
        while let Some(first) = rest.chars().next() {
            let length = if first == '"' {
                string_length(rest)
            } else if first.is_alphanumeric() || first == '_' {
                rest.find(|c: char| !c.is_alphanumeric() && c != '_')
                    .unwrap_or(rest.len())
            } else {
                first.len_utf8()
            };
            let (piece, after) = rest.split_at(length);
            match self.written(piece, file) {
                Some(name) => shown.push_str(&name),
                None => shown.push_str(piece),
            }
            rest = after;
        }
        shown
    }

    fn written(&self, core: &str, file: usize) -> Option<String> {
        if let Some(parameter) = self.parameters.get(core) {
            return Some(parameter.clone());
        }
        let (home, name) = self.declarations.get(core)?;
        if *home == file {
            return Some(name.clone());
        }
        let mut modules = self.files[file].imports.iter();
        let module = modules
            .find(|(_, imported)| *imported == home)
            .map_or(&self.files[*home].stem, |(module, _)| module);
        Some(format!("{module}.{name}"))
    }

    /// Whether `written`, a name of the entry file, means the declaration
    /// that the core names `core`. A file may be imported under two names.
    pub(crate) fn is_called(&self, core: &str, written: &str) -> bool {
        self.shown(core) == self.with_first_imports(written)
    }

    /// `text` with each import that it names called by the first name that
    /// the entry file gives that import, as [`Origins::shown`] calls it.
    fn with_first_imports(&self, text: &str) -> String {
        let Some(entry) = self.files.last() else {
            return text.to_string();
        };
        let first = |name: &str| {
            let file = entry.imports.get(name)?;
            entry.imports.iter().find(|(_, other)| *other == file)
        };
        let mut out = String::with_capacity(text.len());
        let mut rest = text;
        while !rest.is_empty() {
            let is_part = |c: char| c.is_alphanumeric() || c == '_';
            let end = rest.find(|c| !is_part(c)).unwrap_or(rest.len());
            let (name, after) = rest.split_at(end);
            match first(name).filter(|_| after.starts_with('.') && !out.ends_with('.')) {
                Some((module, _)) => out.push_str(module),
                None => out.push_str(name),
            }
            let next = after.chars().next().map_or(0, char::len_utf8);
            out.push_str(&after[..next]);
            rest = &after[next..];
        }
        out
    }
}

/// The length of the string literal that `text` begins with.
fn string_length(text: &str) -> usize {
    let mut escaped = false;
    for (at, c) in text.char_indices().skip(1) {
        match c {
            _ if escaped => escaped = false,
            '\\' => escaped = true,
            '"' => return at + 1,
            _ => {}
        }
    }
    text.len()
}
