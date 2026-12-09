//! Generic declarations and their closed instances ([U20], [U24] of
//! `docs/v2/surface.md`; section 4 of `docs/v2/core.md`), and traits and
//! their implementations ([G11], [Y11], [U25]): the files of
//! `tests/generics/` run in the oracle and the checker accepts them, or they
//! are refused by the clause they break.

use villanelle_v2::{expand, script, surface, text};

const DIR: &str = "tests/generics";

/// Each refused file, the clause that refuses it, and a part of the message,
/// so that a refusal for another reason fails.
const REFUSALS: &[(&str, &str, &str)] = &[
    (
        "reject_u11_unmarked_instance_argument.rails",
        "U11",
        "line 12: moving a value whose type holds an obligation requires the move mark `▾`",
    ),
    (
        "reject_u11_marked_parameter_value.rails",
        "U11",
        "line 4: `▾` is only written when moving a value whose type holds an obligation",
    ),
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
    (
        "reject_u25_missing_type.rails",
        "U25",
        "line 9: the implementation gives no type `item` of `measure`",
    ),
    (
        "reject_u25_unknown_type.rails",
        "U25",
        "line 11: the trait `measure` has no associated type `other`",
    ),
    (
        "reject_u25_type_twice.rails",
        "U25",
        "line 11: the type `item` is given twice",
    ),
    (
        "reject_u25_missing_control.rails",
        "U25",
        "line 9: the implementation has no control `size` of `measure`",
    ),
    (
        "reject_u25_unknown_control.rails",
        "U25",
        "line 15: the trait `measure` has no control `extra`",
    ),
    (
        "reject_u25_control_twice.rails",
        "U25",
        "line 15: the control `size` is given twice",
    ),
    (
        "reject_u25_twice.rails",
        "U25",
        "line 26: `measure` is implemented for `up_to` twice",
    ),
    (
        "reject_u25_no_implementation.rails",
        "U25",
        "line 25: `other` has no implementation of `measure`, which bounds the type parameter `kind` of `count`",
    ),
    (
        "reject_u25_parameters.rails",
        "U25",
        "the parameters of `size` have the types (&up_to, u8), and the trait gives (&up_to, &u8)",
    ),
    (
        "reject_u25_alternatives.rails",
        "U25",
        "the contract of `size` has the alternatives big, small, and the trait gives large, small",
    ),
    (
        "reject_u25_payload.rails",
        "U25",
        "the payload of `large` of `size` has the types (u16), and the trait gives (u8)",
    ),
    (
        "reject_u25_uses.rails",
        "U25",
        "`size` uses `io`, which the control of the trait does not use",
    ),
    (
        "reject_u25_faults.rails",
        "U25",
        "`size` may fault, and the control of the trait may not",
    ),
    (
        "reject_u25_async.rails",
        "U25",
        "`size` is `async` exactly where the control of the trait is",
    ),
    (
        "reject_u25_trait_type_twice.rails",
        "U25",
        "line 4: the trait `measure` declares the type `item` twice",
    ),
    (
        "reject_u25_trait_control_twice.rails",
        "U25",
        "line 5: the trait `measure` declares the control `size` twice",
    ),
    (
        "reject_u25_not_a_trait.rails",
        "U25",
        "line 9: `up_to` is no trait",
    ),
    (
        "reject_u25_orphan.rails",
        "U25",
        "line 4: an implementation of `m.measure` is in the file that declares the trait or the type",
    ),
    (
        "reject_u25_origins.rails",
        "U25",
        "line 16: the payload of `chosen` of `pick` has the types (&u8 ∈ parameter 3), and the trait gives (&u8 ∈ parameter 2)",
    ),
    (
        "reject_u25_no_implementation_data.rails",
        "U25",
        "line 28: `other` has no implementation of `measure`, which bounds the type parameter `kind` of `holder`",
    ),
    (
        "reject_u12_concrete_receiver.rails",
        "U12",
        "line 23: `size` is not a built-in method of `up_to`",
    ),
    (
        "reject_u25_precondition.rails",
        "U25",
        "line 12: `apply` has a precondition, and the control of the trait has none",
    ),
    (
        "reject_u25_other_precondition.rails",
        "U25",
        "line 11: `apply` has the precondition `amount ≤ 2000`, and the trait's is `amount ≤ 1000` \
         in the names of this control",
    ),
    (
        "reject_u25_no_precondition.rails",
        "U25",
        "line 10: `apply` has no precondition, and the trait's is `value ≤ 1000` in the names of \
         this control",
    ),
    (
        "reject_u25_no_condition.rails",
        "U25",
        "line 14: `large` of `size` has no condition, and the trait's is `excess > 0` in the names \
         of this control",
    ),
    (
        "reject_u25_extra_condition.rails",
        "U25",
        "line 12: `large` of `size` has a condition, and the trait's has none",
    ),
    (
        "reject_u25_other_condition.rails",
        "U25",
        "line 12: `grown` of `apply` has the condition `out > value`, and the trait's is \
         `out ≥ value` in the names of this control",
    ),
    (
        "reject_p3_trait_precondition.rails",
        "P3",
        "unchecked⟨‹unchecked.kind›⟩:17: precondition of `grow⟨‹unchecked.kind›⟩.apply` may not hold",
    ),
    (
        "reject_u25_private_item.rails",
        "U25",
        "line 13: in `tests/generics/lib/private_item.txt`: the implementation of `gauge` for \
         `holder` is visible outside its file, and its type `item` names `secret`, which is not \
         `pub` in its file",
    ),
    (
        "reject_u22_private_type.rails",
        "U22",
        "the `pub` declaration `reveal` names `secret`, which is not `pub` in its file",
    ),
    (
        "reject_u22_private_bound.rails",
        "U22",
        "the `pub` declaration `leak` names `hidden`, which is not `pub` in its file",
    ),
    (
        "reject_u20_associated.rails",
        "U20",
        "line 17: no trait that bounds `kind` declares a type `other`",
    ),
    (
        "reject_g11_receiver.rails",
        "G11",
        "the first parameter of `size` is its receiver, of the type `self`, `&self` or `&~self`",
    ),
    (
        "reject_g11_auto.rails",
        "G11",
        "a control of a trait writes its contract",
    ),
    (
        "reject_g11_self_type.rails",
        "G11",
        "`self` is the implementing type, and no associated type",
    ),
    (
        "reject_g11_pub_control.rails",
        "G11",
        "a control of a trait is a signature, without `extern`, `pub` or type parameters",
    ),
    (
        "reject_g11_pub_implementation.rails",
        "G11",
        "an implementation is not `pub`",
    ),
    (
        "reject_g11_other_item.rails",
        "G11",
        "a trait holds associated types and controls only",
    ),
    (
        "reject_o5_drop_parameter.rails",
        "O5",
        "say⟨‹say.item›⟩:7: `value` holds an unconsumed obligation when its scope ends",
    ),
    (
        "reject_c1_clone_parameter.rails",
        "C1",
        "line 5: type `‹first.item›` cannot be cloned",
    ),
    (
        "reject_u12_unbound_method.rails",
        "U12",
        "line 13: `check` is not a built-in method of `‹probe.kind›`",
    ),
    (
        "reject_u25_bound_not_trait.rails",
        "U25",
        "line 4: `up_to` is no trait, and bounds the type parameter `kind` of `probe`",
    ),
    (
        "reject_y11_off_rail.rails",
        "Y11",
        "line 3: the items of `measure` stand on its rail `│ `, which `╵` in the first column closes",
    ),
    (
        "reject_y11_unclosed.rails",
        "Y11",
        "line 5: the rail of `measure` is not closed with `╵`",
    ),
];

/// The files that run, with their number of runs.
const RUNS: &[(&str, usize)] = &[
    ("pairs.rails", 4),
    ("choices.rails", 3),
    ("corpus_traversal.rails", 2),
    ("corpus_batches.rails", 9),
    ("effects.rails", 1),
    ("traits.rails", 10),
    ("corpus_search.rails", 5),
    ("corpus_ordering.rails", 7),
    ("corpus_reduction.rails", 3),
    ("corpus_partition.rails", 3),
    ("assigned_places.rails", 1),
    ("private_items.rails", 2),
    ("conditions.rails", 5),
    ("boxes.rails", 2),
    ("resources.rails", 3),
    ("instances_in_bodies.rails", 5),
    ("binders.rails", 5),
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
            let error = match villanelle_v2::load_surface_file_with_templates(&path) {
                Err(error) => error,
                Ok((program, templates)) => {
                    villanelle_v2::check_with_templates(&program, templates.as_ref())
                        .expect_err("a refused file")
                        .to_string()
                }
            };
            assert!(error.contains(part), "{name}: {error}");
        } else {
            let (_, runs) = RUNS.iter().find(|(file, _)| file == name).expect("listed");
            assert_eq!(report.runs, *runs, "{name}");
            assert_eq!(report.compared, *runs, "{name}");
            // Every file that runs is accepted by the checker as well, each
            // instance as the core declaration it is, and each generic
            // declaration once, as its abstract instance (section 4 of the
            // core).
            let (program, templates) =
                villanelle_v2::load_surface_file_with_templates(&path).expect("it reads");
            let templates = templates.expect("generic declarations");
            let checked = villanelle_v2::check_with_templates(&program, Some(&templates));
            assert!(checked.is_ok(), "{name}: {}", checked.err().unwrap());
        }
    }
}

/// The directive lines of a file, which the core text writes as the surface
/// does.
fn directives(source: &str) -> String {
    source
        .lines()
        .filter(|line| line.starts_with("//!"))
        .map(|line| format!("{line}\n"))
        .collect()
}

#[test]
fn a_generic_program_prints_as_core_text_that_reads_back_and_runs_u24() {
    // `vn2 print` and `vn2 expand` write the core program, in which each use
    // of a generic declaration names its instance. The core reader reads the
    // names of instances back (`f⟨τ̄⟩`, and `t⟨τ⟩.m` where an operation
    // stands), and the printed program, with the runs of the file, runs as
    // the file does, expanded or not.
    let mut seen = String::new();
    for (name, runs) in RUNS {
        let path = format!("{DIR}/{name}");
        let source = std::fs::read_to_string(&path).expect("a test file");
        let closed = surface::elaborate_file(&path)
            .expect("it reads")
            .closed_program()
            .unwrap_or_else(|error| panic!("{name}: {error}"));
        let printed = closed.print();
        let reread = text::parse(&printed).unwrap_or_else(|error| panic!("{name}: {error}"));
        assert_eq!(reread.print(), printed, "{name}");
        let expanded = expand::expand(&closed).expect("it expands").print();
        for (form, core) in [("printed", &printed), ("expanded", &expanded)] {
            let report = script::check(&format!("{core}\n{}", directives(&source)));
            assert!(
                report.failures.is_empty(),
                "{name}, {form}: {:?}",
                report.failures
            );
            assert_eq!(report.runs, *runs, "{name}, {form}");
        }
        seen.push_str(&printed);
    }
    // Among them: an instance of two types, an instance of an instance, a
    // control of an implementation where an operation stands, and a
    // constructor of a generic variant in an expression, with fields and
    // without, a struct instance taken apart, and a call in the index of an
    // assigned place.
    for written in [
        "Δ excesses⟨up_to, by_length⟩(&x, &p, &y, &q)",
        "pair⟨pair⟨u8⟩⟩ {pair⟨u8⟩ {a, 1}, pair⟨u8⟩ {2, 3}}",
        "Δ swap⟨pair⟨u8⟩⟩(w)",
        "Δ measure⟨up_to⟩.size(rule, &source[0])",
        "■ picked {choice⟨u16⟩.some {value}}",
        "■ picked {choice⟨u16⟩.none}",
        "pair⟨u8⟩ {left, right} := result",
        "length_of⟨string⟩(b)",
        "v[first_index⟨u8⟩(v)] ← 7",
    ] {
        assert!(seen.contains(written), "{written}");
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
            "sizes",
            "swap⟨pair⟨u8⟩⟩",
            "swap⟨string⟩",
            "swap⟨u8⟩",
            "texts"
        ]
    );
    let mut functions: Vec<&str> = program.functions.iter().map(|f| f.name.as_str()).collect();
    functions.sort();
    assert_eq!(functions, ["length_of⟨string⟩", "length_of⟨u8⟩"]);
    // A generic declaration that nothing uses has no instance, and the core
    // program has nothing of it.
    let unused = "struct pair<item> {left: item, right: item}\n\n\
                  control main() ■ done\n│ ■ done\n╵\n";
    let program = villanelle_v2::load_surface(unused).expect("reads");
    assert!(program.structs.is_empty());
}

#[test]
fn an_implementation_is_a_control_named_by_its_trait_and_type_u25() {
    let program = villanelle_v2::load_surface_file(&format!("{DIR}/traits.rails")).expect("reads");
    let mut controls: Vec<&str> = program.controls.iter().map(|c| c.name.as_str()).collect();
    controls.sort();
    assert_eq!(
        controls,
        [
            "count_large⟨by_length⟩",
            "count_large⟨up_to⟩",
            "excesses⟨up_to, by_length⟩",
            "first_number",
            "first_size⟨up_to⟩",
            "larger_of⟨by_length⟩",
            "longer",
            "measure⟨by_length⟩.check",
            "measure⟨by_length⟩.larger",
            "measure⟨by_length⟩.size",
            "measure⟨up_to⟩.check",
            "measure⟨up_to⟩.larger",
            "measure⟨up_to⟩.size",
            "mixed",
            "numbers",
            "words"
        ]
    );
    // Each instance calls the control of the implementation that its type
    // selects, with the receiver as the first argument ([U20]), and its
    // associated type is the implementation's.
    for (instance, element, callees) in [
        (
            "count_large⟨up_to⟩",
            "U8",
            ["measure⟨up_to⟩.check", "measure⟨up_to⟩.size"],
        ),
        (
            "count_large⟨by_length⟩",
            "String",
            ["measure⟨by_length⟩.check", "measure⟨by_length⟩.size"],
        ),
    ] {
        let control = program
            .controls
            .iter()
            .find(|c| c.name == instance)
            .expect("the instance");
        let parameters = format!("{:?}", control.parameters);
        assert!(parameters.contains(element), "{instance}: {parameters}");
        let body = format!("{:?}", control.body);
        let mut called: Vec<&str> = program
            .controls
            .iter()
            .enumerate()
            .filter(|(index, _)| body.contains(&format!("op_kind: Control({index}),")))
            .map(|(_, callee)| callee.name.as_str())
            .collect();
        called.sort();
        assert_eq!(called, callees, "{instance}");
        // A decision on a control of an implementation is a site named
        // after the control of the trait ([U1]).
        let sites: Vec<&str> = control
            .body
            .as_ref()
            .expect("a defined control")
            .sites
            .iter()
            .map(|site| site.name.as_str())
            .filter(|name| !name.starts_with('_'))
            .collect();
        assert_eq!(sites, ["check", "size"], "{instance}");
    }
}

#[test]
fn each_generic_declaration_is_checked_once_as_its_abstract_instance_t1a() {
    // The program that runs has the instances that its uses name; the
    // program of the templates has, besides, the instance of each generic
    // declaration at resources that stand for its parameters, and an
    // implementation of each bound whose controls are host signatures.
    let (program, templates) =
        villanelle_v2::load_surface_file_with_templates(&format!("{DIR}/traits.rails"))
            .expect("reads");
    let templates = templates.expect("generic declarations");
    let names = |program: &villanelle_v2::typed::Program| -> Vec<String> {
        let mut names: Vec<String> = program.controls.iter().map(|c| c.name.clone()).collect();
        names.sort();
        names
    };
    let (running, all) = (names(&program), names(&templates));
    assert!(
        running.iter().all(|name| !name.contains('‹')),
        "{running:?}"
    );
    for name in [
        "count_large⟨‹count_large.kind›⟩",
        "excesses⟨‹excesses.one›, ‹excesses.two›⟩",
        "measure⟨‹count_large.kind›⟩.size",
        "measure⟨‹excesses.two›⟩.size",
    ] {
        assert!(all.iter().any(|n| n == name), "{name}: {all:?}");
    }
    let witness = templates
        .controls
        .iter()
        .find(|c| c.name == "measure⟨‹count_large.kind›⟩.size")
        .expect("the witness");
    assert!(witness.body.is_none(), "a host signature");
    let resources: Vec<&str> = templates
        .resources
        .iter()
        .map(|r| r.name.as_str())
        .filter(|name| name.starts_with("‹count_large."))
        .collect();
    assert_eq!(resources, ["‹count_large.kind›", "‹count_large.kind.item›"]);
    // An unused generic declaration is checked too.
    let unused = "struct pair<item> {left: item, right: item}\n\n\
                  control drop_one<item>(p: pair<item>) ■ done\n\
                  │ pair {left, right} := p\n\
                  │ ■ done\n\
                  ╵\n\n\
                  control main() ■ done\n│ ■ done\n╵\n";
    let (program, templates) = villanelle_v2::load_surface_with_templates(unused).expect("reads");
    assert!(program.controls.iter().all(|c| c.name == "main"));
    let error = villanelle_v2::check_with_templates(&program, templates.as_ref())
        .expect_err("a value of a parameter type is dropped");
    assert_eq!(error.clause, "O5", "{error}");
}

#[test]
fn the_formatter_keeps_type_parameters_and_arguments_u24() {
    for name in [
        "pairs.rails",
        "choices.rails",
        "traits.rails",
        "corpus_search.rails",
        "corpus_ordering.rails",
        "corpus_reduction.rails",
        "corpus_partition.rails",
        "conditions.rails",
    ] {
        let path = format!("{DIR}/{name}");
        let source = std::fs::read_to_string(&path).expect("a test file");
        let formatted = surface::format_file(&path).expect("formats");
        assert_eq!(formatted, source, "{name}: canonical text");
    }
}

#[test]
fn the_formatter_moves_the_comments_of_a_trait_with_its_items_y11() {
    // A signature on one line too wide for the rail becomes three; the
    // comments after it stay with the items they precede.
    let source = "trait measure\n\
                  │ type item\n\
                  │ control size(rule: &self, value: &item) ■ within_the_limit_of_the_rule │ beyond_the_limit_of_the_rule\n\
                  │ ┄ After the signature.\n\
                  │ control check(rule: &self) ■ ok\n\
                  ╵\n\
                  \n\
                  struct up_to {limit: u8}\n\
                  \n\
                  implement measure for up_to\n\
                  │ type item := u8\n\
                  │ control size(rule: &self, value: &u8) ■ within_the_limit_of_the_rule │ beyond_the_limit_of_the_rule\n\
                  │ │ ┄ Within the limit.\n\
                  │ │ ? value ≤ rule.limit → ■ within_the_limit_of_the_rule\n\
                  │ │ ■ beyond_the_limit_of_the_rule\n\
                  │ ╵\n\
                  │ ┄ The other control.\n\
                  │ control check(rule: &self) ■ ok\n\
                  │ │ ■ ok\n\
                  │ ╵\n\
                  ╵\n";
    let expected = "trait measure\n\
                    │ type item\n\
                    │ control size(rule: &self, value: &item)\n\
                    │     ■ within_the_limit_of_the_rule\n\
                    │     ■ beyond_the_limit_of_the_rule\n\
                    │ ┄ After the signature.\n\
                    │ control check(rule: &self) ■ ok\n\
                    ╵\n\
                    \n\
                    struct up_to {limit: u8}\n\
                    \n\
                    implement measure for up_to\n\
                    │ type item := u8\n\
                    │ control size(rule: &self, value: &u8)\n\
                    │     ■ within_the_limit_of_the_rule\n\
                    │     ■ beyond_the_limit_of_the_rule\n\
                    │ │ ┄ Within the limit.\n\
                    │ │ ? value ≤ rule.limit → ■ within_the_limit_of_the_rule\n\
                    │ │ ■ beyond_the_limit_of_the_rule\n\
                    │ ╵\n\
                    │ ┄ The other control.\n\
                    │ control check(rule: &self) ■ ok\n\
                    │ │ ■ ok\n\
                    │ ╵\n\
                    ╵\n";
    assert_eq!(surface::format(source).expect("formats"), expected);
    assert_eq!(surface::format(expected).expect("formats"), expected);
}
