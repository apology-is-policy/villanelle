//! Villanelle v2.
//!
//! The specification is in `docs/v2/`. This crate is built beside v1 and
//! shares no code with it. It grows by slices; each slice passes through the
//! oracle, the checker and the backend before the next begins.
//!
//! | Module | Holds |
//! | --- | --- |
//! | `int` | Mathematical integers |
//! | `syntax`, `text` | The core text form: its tree, printer and reader |
//! | `surface` | The Rails surface syntax: layout, grammar and elaboration into the core |
//! | `typed`, `resolve` | The typed core, and the way to it from the tree |
//! | `bdd`, `facts`, `kernel` | The ROBDD engine, the fact logic `Th_Z` with its search, and the certificate kernel, which is told the query by the checker and trusts nothing of the search |
//! | `certificate` | The text of certificates ([V5]): a writer, and a reader that gives what a text states to the kernel |
//! | `terms`, `lia`, `rational` | Terms, rows and proofs; the theory check on integers; the rationals of its simplex method |
//! | `counts` | The work of the search as counts, so that it is measured without a clock |
//! | `check` | The Phase 3 checker: coverage, acknowledgement, availability, obligations and effects |
//! | `closing` | The closed program: a control with callable parameters as the instances its operands give (section 4.3 of the core) |
//! | `expand` | Theorem 4 call expansion: in-place expansion of decisions on defined controls |
//! | `codegen` | The Phase 4 typed LLVM IR and C ABI backend under the erased semantics ([R1] to [R3]) |
//! | `oracle`, `host` | The instrumented semantics and the hosts of a run |
//! | `erased` | The erased semantics, which release code implements |
//! | `differential` | The comparison of the two semantics, run by run |
//! | `script` | Test directives written beside a program |
//! | `rng` | A seeded source of pseudo-random numbers |
//! | `generate` | Random core programs and construct coverage |
//! | `fuzz` | Generated programs and their mutants against reader, semantics and checker |
//! | `mutate` | Single-step mutations of valid programs, classified by the oracle |
//! | `audit` | A random sample of the accepted mutants of a slice, run harder, for the audit of the phase 3 exit |

pub mod audit;
pub mod bdd;
mod bounds;
pub mod certificate;
pub mod check;
pub mod closing;
pub mod codegen;
pub mod counts;
pub mod differential;
pub mod erased;
pub mod expand;
pub mod facts;
pub mod flow;
pub mod fuzz;
pub mod generate;
pub mod host;
pub mod int;
pub mod kernel;
pub mod lia;
pub mod mutate;
pub mod oracle;
pub mod origins;
pub mod rational;
mod reads;
pub mod resolve;
pub mod rng;
pub mod script;
pub mod skeleton;
pub mod surface;
pub mod syntax;
pub mod terms;
pub mod text;
pub mod typed;
pub mod ways;

/// Reads and resolves a program in the core text form.
pub fn load(source: &str) -> Result<typed::Program, String> {
    let tree = text::parse(source).map_err(|error| error.to_string())?;
    resolve::resolve(&tree).map_err(|error| error.to_string())
}

/// Reads, elaborates and resolves a program in the Rails surface syntax.
pub fn load_surface(source: &str) -> Result<typed::Program, String> {
    Ok(load_surface_with_templates(source)?.0)
}

/// Reads, elaborates and resolves the Rails program whose entry file is at
/// `path`, with the files it imports ([U21] of the surface).
pub fn load_surface_file(path: &str) -> Result<typed::Program, String> {
    Ok(load_surface_file_with_templates(path)?.0)
}

/// [`load_surface`], with the program of the abstract instances of its
/// generic declarations where it has any, by which each is checked once
/// against its bounds (section 4 of the core); a program whose abstract
/// instances do not resolve is refused.
pub fn load_surface_with_templates(source: &str) -> Result<Programs, String> {
    resolve_elaborated(
        &surface::elaborate_with_warnings(source).map_err(|error| error.to_string())?,
    )
}

/// [`load_surface_file`], with the program of the abstract instances, as
/// [`load_surface_with_templates`] gives it.
pub fn load_surface_file_with_templates(path: &str) -> Result<Programs, String> {
    Ok(load_surface_file_with_warnings(path)?.0)
}

/// [`load_surface_file_with_templates`], with the warnings of the reader
/// (section 8 of the surface). The checker has those of [U16].
pub fn load_surface_file_with_warnings(
    path: &str,
) -> Result<(Programs, Vec<surface::Warning>), String> {
    let elaborated = surface::elaborate_file(path).map_err(|error| error.to_string())?;
    Ok((resolve_elaborated(&elaborated)?, elaborated.warnings))
}

/// A program that runs, and the program of the abstract instances of its
/// generic declarations, which does not run, where it has any.
pub type Programs = (typed::Program, Option<typed::Program>);

fn resolve_elaborated(elaborated: &surface::Elaborated) -> Result<Programs, String> {
    let program = elaborated.resolve().map_err(|error| error.to_string())?;
    let templates = elaborated
        .resolve_templates()
        .transpose()
        .map_err(|error| error.to_string())?;
    Ok((program, templates))
}

/// Checks a program, and then the program of the abstract instances of its
/// generic declarations where it has one (section 4 of the core). Both hold
/// the controls that are not generic, whose warnings are given once.
pub fn check_with_templates(
    program: &typed::Program,
    templates: Option<&typed::Program>,
) -> Result<Vec<check::CheckedProgram>, check::Error> {
    let mut checked = vec![check::check(program)?];
    if let Some(templates) = templates {
        let mut abstract_ones = check::check(templates)?;
        abstract_ones
            .warnings
            .retain(|warning| !checked[0].warnings.contains(warning));
        checked.push(abstract_ones);
    }
    Ok(checked)
}
