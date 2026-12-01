//! Generic declarations and their closed instances ([U20], [U24] of
//! `docs/v2/surface.md`; section 4 of `docs/v2/core.md`): the files of
//! `tests/generics/` run in the oracle and the checker accepts them, or they
//! are refused by the clause they break.

use villanelle_v2::{check, script, surface};

const DIR: &str = "tests/generics";

/// Each refused file, the clause that refuses it, and a part of the message,
/// so that a refusal for another reason fails.
const REFUSALS: &[(&str, &str, &str)] = &[
    (
        "reject_u20_not_given.rails",
        "U20",
        "line 7: the type parameter `item` of `make` is not given by the types of its arguments",
    ),
    (
        "reject_c1_two_types.rails",
        "C1",
        "`b` has the type string, and u8 is expected",
    ),
    (
        "reject_u20_taken_apart.rails",
        "U20",
        "the value taken apart is no instance of `pair`",
    ),
    (
        "reject_u24_arity.rails",
        "U24",
        "`pair` takes 1 types, and 2 are given",
    ),
    (
        "reject_u24_without_types.rails",
        "U24",
        "`pair` is generic, and a type names it with its types",
    ),
    (
        "reject_u24_not_generic.rails",
        "U24",
        "`point` is no generic struct or variant",
    ),
    (
        "reject_u24_listed_twice.rails",
        "U24",
        "the type parameter `item` is listed twice",
    ),
    (
        "reject_u24_builtin_name.rails",
        "U24",
        "`u8` is a built-in type, not a parameter",
    ),
    (
        "reject_u24_host.rails",
        "U24",
        "a host declaration has no type parameters",
    ),
    (
        "reject_u24_without_end.rails",
        "U24",
        "line 8: the program needs more than 256 instances of generic declarations, the last of `grow`",
    ),
];

/// The files that run, with their number of runs.
const RUNS: &[(&str, usize)] = &[
    ("pairs.rails", 3),
    ("choices.rails", 3),
    ("corpus_traversal.rails", 2),
    ("corpus_batches.rails", 9),
    ("effects.rails", 1),
];

fn entries() -> Vec<String> {
    let mut files: Vec<String> = std::fs::read_dir(DIR)
        .expect("tests/generics")
        .filter_map(|entry| {
            let name = entry.ok()?.file_name().to_string_lossy().into_owned();
            name.ends_with(".rails").then_some(name)
        })
        .collect();
    files.sort();
    files
}

#[test]
fn generic_declarations_run_as_their_instances_u24() {
    let files = entries();
    assert_eq!(files.len(), REFUSALS.len() + RUNS.len(), "{files:?}");
    for name in &files {
        let path = format!("{DIR}/{name}");
        let source = std::fs::read_to_string(&path).expect("a test file");
        let report = script::check_surface_file(&path, &source);
        assert!(report.failures.is_empty(), "{name}: {:?}", report.failures);
        if let Some((_, clause, part)) = REFUSALS.iter().find(|(file, ..)| file == name) {
            assert_eq!(report.rejected.as_deref(), Some(*clause), "{name}");
            let error = villanelle_v2::load_surface_file(&path).expect_err("a refused file");
            assert!(error.contains(part), "{name}: {error}");
        } else {
            let (_, runs) = RUNS.iter().find(|(file, _)| file == name).expect("listed");
            assert_eq!(report.runs, *runs, "{name}");
            assert_eq!(report.compared, *runs, "{name}");
            // Every file that runs is accepted by the checker as well, each
            // instance as the core declaration it is.
            let program = villanelle_v2::load_surface_file(&path).expect("it reads");
            let checked = check::check(&program);
            assert!(checked.is_ok(), "{name}: {}", checked.err().unwrap());
        }
    }
}

#[test]
fn an_instance_is_a_closed_core_declaration_named_with_its_types_u24() {
    let program = villanelle_v2::load_surface_file(&format!("{DIR}/pairs.rails")).expect("reads");
    let mut structs: Vec<&str> = program.structs.iter().map(|s| s.name.as_str()).collect();
    structs.sort();
    assert_eq!(structs, ["pair⟨pair⟨u8⟩⟩", "pair⟨string⟩", "pair⟨u8⟩"]);
    let nested = program
        .structs
        .iter()
        .find(|s| s.name == "pair⟨pair⟨u8⟩⟩")
        .expect("the nested instance");
    for field in &nested.fields {
        assert_eq!(field.ty.to_string(), "pair⟨u8⟩", "{}", field.name);
    }
    let mut controls: Vec<&str> = program.controls.iter().map(|c| c.name.as_str()).collect();
    controls.sort();
    assert_eq!(
        controls,
        [
            "main",
            "nested",
            "swap⟨pair⟨u8⟩⟩",
            "swap⟨string⟩",
            "swap⟨u8⟩",
            "texts"
        ]
    );
    let mut functions: Vec<&str> = program.functions.iter().map(|f| f.name.as_str()).collect();
    functions.sort();
    assert_eq!(functions, ["first⟨string⟩", "first⟨u8⟩"]);
    // A generic declaration that nothing uses has no instance, and the core
    // program has nothing of it.
    let unused = "struct pair<item> {left: item, right: item}\n\n\
                  control main() ■ done\n│ ■ done\n╵\n";
    let program = villanelle_v2::load_surface(unused).expect("reads");
    assert!(program.structs.is_empty());
}

#[test]
fn the_formatter_keeps_type_parameters_and_arguments_u24() {
    for name in ["pairs.rails", "choices.rails"] {
        let source = std::fs::read_to_string(format!("{DIR}/{name}")).expect("a test file");
        let formatted = surface::format(&source).expect("formats");
        assert_eq!(formatted, source, "{name}: canonical text");
        assert_eq!(
            surface::format(&formatted).expect("formats again"),
            formatted
        );
    }
}
