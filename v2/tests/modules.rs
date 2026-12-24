//! The files of a program and the names that cross them ([U21] to [U23] of
//! `docs/v2/surface.md`): the files of `tests/modules/` run in the oracle and
//! the checker accepts them, or they are refused by the clause they break.

use std::path::Path;
use villanelle_v2::{check, resolve, script, surface};

const DIR: &str = "tests/modules";

/// Each refused entry file, the clause that refuses it, and a part of the
/// message, so that a refusal for another reason fails.
const REFUSALS: &[(&str, &str, &str)] = &[
    (
        "reject_u21_missing_file.rails",
        "U21",
        "cannot read `tests/modules/lib/absent.rails`",
    ),
    ("reject_u21_cycle.rails", "U21", "the imports form a cycle"),
    (
        "reject_u21_alias_twice.rails",
        "U21",
        "two imports are named `numbers`",
    ),
    (
        "reject_u21_alias_declared.rails",
        "U21",
        "names an import and a declaration",
    ),
    (
        "reject_u21_alias_value.rails",
        "U21",
        "`numbers` names an import, not a value",
    ),
    (
        "reject_u21_alias_binder.rails",
        "U21",
        "`numbers` names an import and cannot name a value",
    ),
    ("reject_u22_not_pub.rails", "U22", "`secret` is not `pub`"),
    (
        "reject_u22_no_such.rails",
        "U22",
        "has no declaration `absent`",
    ),
    (
        "reject_u22_wrong_kind.rails",
        "U22",
        "`shapes.box` is a struct, where a control is expected",
    ),
    (
        "reject_u22_exposes_private.rails",
        "U22",
        "names `hidden`, which is not `pub`",
    ),
    (
        "reject_u23_host_twice.rails",
        "U23",
        "the host declaration `log` is in two files",
    ),
    (
        "reject_u23_host_name.rails",
        "U23",
        "`log` is the name of a host declaration",
    ),
    (
        "reject_u23_qualified_host.rails",
        "U23",
        "`log` is a host declaration",
    ),
    (
        "reject_w7_field_in_condition.rails",
        "W7",
        "names `value`, which is a parameter and a payload field",
    ),
];

/// The files that run, with their number of runs.
const RUNS: &[(&str, usize)] = &[
    ("app.rails", 14),
    ("builtin_names.rails", 4),
    ("field_named_as_parameter.rails", 1),
    ("unpack.rails", 4),
    ("fieldless.rails", 8),
    ("shadow.rails", 20),
    ("scoped_events.rails", 3),
    ("two_names.rails", 5),
    ("parent.rails", 2),
];

fn entries() -> Vec<String> {
    let mut files: Vec<String> = std::fs::read_dir(DIR)
        .expect("tests/modules")
        .filter_map(|entry| {
            let name = entry.ok()?.file_name().to_string_lossy().into_owned();
            name.ends_with(".rails").then_some(name)
        })
        .collect();
    files.sort();
    files
}

#[test]
fn the_files_of_a_program_import_each_other_u21_to_u23() {
    let files = entries();
    assert_eq!(files.len(), REFUSALS.len() + RUNS.len(), "{files:?}");
    for name in &files {
        let path = format!("{DIR}/{name}");
        let source = std::fs::read_to_string(&path).expect("a test file");
        let report = script::check_surface_file(&path, &source);
        assert!(report.failures.is_empty(), "{name}: {:?}", report.failures);
        if let Some((_, clause, part)) = REFUSALS.iter().find(|(file, ..)| file == name) {
            assert_eq!(report.rejected.as_deref(), Some(*clause), "{name}");
            let error = surface::elaborate_file(&path)
                .map(|elaborated| elaborated.program)
                .map_err(|error| error.to_string())
                .and_then(|tree| {
                    resolve::resolve(&tree)
                        .map(|_| ())
                        .map_err(|e| e.to_string())
                })
                .expect_err("a refused file");
            assert!(error.contains(part), "{name}: {error}");
        } else {
            let (_, runs) = RUNS.iter().find(|(file, _)| file == name).expect("listed");
            assert_eq!(report.runs, *runs, "{name}");
            assert_eq!(report.compared, *runs, "{name}");
            // Every file that runs is accepted by the checker as well.
            let program = villanelle_v2::load_surface_file(&path).expect("it reads");
            let checked = check::check(&program);
            assert!(checked.is_ok(), "{name}: {}", checked.err().unwrap());
        }
    }
}

/// A reader of the files `files` for `elaborate_with_files`.
fn read_from<'a>(
    files: &'a [(&'a str, String)],
) -> impl FnMut(&str) -> Result<String, String> + 'a {
    move |path: &str| {
        files
            .iter()
            .find(|(name, _)| *name == path)
            .map(|(_, text)| text.clone())
            .ok_or_else(|| format!("no file `{path}`"))
    }
}

#[test]
fn a_program_has_at_most_256_files_and_8_mib_of_text_u21() {
    // A chain of imports: file k imports file k + 1.
    let chain = |files: usize| -> Vec<(String, String)> {
        (0..files)
            .map(|k| {
                let import = if k + 1 < files {
                    format!("import \"f{}.rails\" as next\n\n", k + 1)
                } else {
                    String::new()
                };
                (
                    format!("f{k}.rails"),
                    format!("{import}pub control c{k}() ■ done\n│ ■ done\n╵\n"),
                )
            })
            .collect()
    };
    for (files, refused) in [(256, false), (257, true)] {
        let owned = chain(files);
        let named: Vec<(&str, String)> =
            owned.iter().map(|(n, t)| (n.as_str(), t.clone())).collect();
        let result = surface::elaborate_with_files("f0.rails", &mut read_from(&named));
        match result {
            Ok(elaborated) => {
                assert!(!refused, "{files} files were read");
                assert_eq!(elaborated.program.declarations.len(), files);
            }
            Err(error) => {
                assert!(refused, "{files} files: {error}");
                assert_eq!(error.clause, "U21");
                assert!(error.message.contains("more than 256 files"), "{error}");
            }
        }
    }
    let big = format!(
        "{}pub control c() ■ done\n│ ■ done\n╵\n",
        "\n".repeat(8 << 20)
    );
    let files = [
        (
            "main.rails",
            "import \"big.rails\" as big\n\ncontrol main() ■ done\n│ ■ done\n╵\n".to_string(),
        ),
        ("big.rails", big),
    ];
    let error =
        surface::elaborate_with_files("main.rails", &mut read_from(&files)).expect_err("too big");
    assert_eq!(error.clause, "U21");
    assert!(error.message.contains("bytes of text"), "{error}");
}

#[test]
fn one_file_imported_by_two_paths_is_one_module_u21() {
    let program = villanelle_v2::load_surface_file(&format!("{DIR}/app.rails")).expect("app reads");
    let spans = program
        .controls
        .iter()
        .filter(|control| control.name.ends_with("__span"))
        .count();
    assert_eq!(spans, 1, "the file of shapes is read once");
    assert!(Path::new(&format!("{DIR}/lib/shapes.rails")).exists());
}

/// The entry may be an unsaved editor buffer, and every path, including
/// the entry itself, has one reading for the complete format operation.
#[test]
fn formatting_a_module_uses_the_entry_that_was_elaborated_u21() {
    let entry =
        "import \"lib.rails\" as lib\n\ncontrol display() ■ done\n│ forward lib.finish()\n╵\n";
    let lib = "pub control finish() ■ done\n│ ■ done\n╵\n";
    let mut reads = Vec::new();
    let formatted = surface::format_with_files("work/main.rails", &mut |path| {
        assert!(
            !reads.iter().any(|prior| prior == path),
            "read {path} twice"
        );
        reads.push(path.to_string());
        match path {
            "work/main.rails" => Ok(entry.replace("display()", "display( )")),
            "work/lib.rails" => Ok(lib.to_string()),
            _ => Err(format!("unexpected path {path}")),
        }
    })
    .expect("format with unsaved imports");
    assert_eq!(reads, ["work/main.rails", "work/lib.rails"]);
    assert_eq!(formatted, entry);

    let error = surface::format_with_files("work/main.rails", &mut |path| {
        if path == "work/main.rails" {
            Ok(entry.to_string())
        } else {
            Err("missing buffer".into())
        }
    })
    .expect_err("the entry needs its import");
    assert_eq!(error.clause, "U21");
    assert!(error.message.contains("missing buffer"), "{error}");
}

/// The entry passed to check_surface_entry supplies both the directives and
/// the program they describe, even when the file on disk is different.
#[test]
fn script_directives_run_the_supplied_entry_text_u21() {
    let path = "tests/modules/app.rails";
    let source = "import \"lib/numbers.rails\" as numbers\n\n\
        control buffered() ■ value {n: u32}\n│ ■ value {numbers.double(8)}\n╵\n\n\
        //! check\n//! run buffered() => done value {16}\n";
    let run = script::check_surface_entry(path, source);
    assert!(run.failures.is_empty(), "{:?}", run.failures);
    assert_eq!(run.runs, 1);
    assert_eq!(run.compared, 1);

    // The disk fixture doubles its input. If it supplies the program for
    // these directives, this deliberately wrong expectation appears to pass.
    let stale = "control doubled(x: u32) ■ value {n: u32}\n│ ■ value {0}\n╵\n\n\
        //! run doubled(21) => done value {42}\n";
    let mismatch = script::check_surface_entry(path, stale);
    assert_eq!(mismatch.runs, 1);
    assert_eq!(mismatch.failures.len(), 1, "{:?}", mismatch.failures);
    let refused = include_str!("modules/reject_u22_no_such.rails");
    let rejection = script::check_surface_entry(path, refused);
    assert!(rejection.failures.is_empty(), "{:?}", rejection.failures);
    assert_eq!(rejection.rejected.as_deref(), Some("U22"));
}

/// A caller with a copy of the entry uses that copy for formatting and
/// qualification, including access to names in imported files.
#[test]
fn formatting_a_supplied_file_checks_its_own_imports_u21() {
    let path = "tests/modules/app.rails";
    let source = "import \"lib/numbers.rails\" as numbers\n\ncontrol buffered( ) ■ value {n: u32}\n│ ■ value {numbers.double(8)}\n╵\n";
    assert_eq!(
        surface::format_file_source(path, source).unwrap(),
        source.replace("( )", "()")
    );
    let missing = source.replace("numbers.double", "numbers.missing");
    assert_eq!(
        surface::format_file_source(path, &missing)
            .unwrap_err()
            .clause,
        "U22"
    );
}

fn check_import_layout(path: &str, alias: &str, head: &str, expected: &str) {
    fn buffers<'a>(
        entry: &'a str,
        library: &'a str,
    ) -> impl FnMut(&str) -> Result<String, String> + Send + 'a {
        move |path| match path {
            "entry.rails" => Ok(entry.to_owned()),
            p if p == library => Ok("pub control finish() ■ done\n│ ■ done\n╵\n".to_owned()),
            _ => Err(format!("unknown module {path}")),
        }
    }

    let source = format!("{head}\n\ncontrol gather() ■ done\n│ forward {alias}.finish()\n╵\n");
    let printed = surface::format_with_files("entry.rails", &mut buffers(&source, path)).unwrap();
    assert!(printed.starts_with(&format!("{expected}\n\n")), "{printed}");
    assert_eq!(
        surface::format_with_files("entry.rails", &mut buffers(&printed, path)).unwrap(),
        printed
    );
    let elaborate = |text: &str| {
        surface::elaborate_with_files("entry.rails", &mut buffers(text, path))
            .unwrap()
            .closed_program()
            .unwrap()
            .print()
    };
    let core = elaborate(&source);
    assert_eq!(elaborate(&printed), core);
    let report = script::check(&format!(
        "{core}\n//! check\n//! run gather() => done done\n"
    ));
    assert_eq!(report.runs, 1);
    assert!(report.failures.is_empty(), "{:?}", report.failures);
    let invalid = source.replacen("as ", "by ", 1);
    assert_ne!(source, invalid);
    let error =
        surface::format_with_files("entry.rails", &mut buffers(&invalid, path)).unwrap_err();
    assert_eq!(error.clause, "U21");
}

#[test]
fn decl_import_aliases_and_paths_wrap_separately() {
    let path = format!("{}.rails", "p".repeat(54));
    let alias = "a".repeat(46);
    let head = format!("import \"{path}\" as {alias}");
    check_import_layout(
        &path,
        &alias,
        &head,
        &format!("import \"{path}\"\n    as {alias}"),
    );
    let long_alias = "a".repeat(95);
    let head = format!("import \"lib.rails\" as {long_alias}");
    check_import_layout(
        "lib.rails",
        &long_alias,
        &head,
        &format!("import \"lib.rails\" as\n    {long_alias}"),
    );
    let path = format!("{}.rails", "p".repeat(88));
    let head = format!("import \"{path}\" as lib");
    check_import_layout(
        &path,
        "lib",
        &head,
        &format!("import\n    \"{path}\"\n    as lib"),
    );
}

#[test]
fn decl_import_breaks_keep_the_comments_of_the_path_and_alias() {
    let source =
        "import // module\n    \"lib.rails\" // relative path\n    as // local name\n    lib";
    let expected =
        "import ┄ module\n    \"lib.rails\" ┄ relative path\n    as ┄ local name\n    lib";
    check_import_layout("lib.rails", "lib", source, expected);
    check_import_layout(
        "lib.rails",
        "lib",
        "import \"lib.rails\"\n    as lib",
        "import \"lib.rails\"\n    as lib",
    );
}

#[test]
fn decl_five_declaration_forms_at_the_width_boundary() {
    let traits = include_str!("generics/traits.rails");
    let resources = include_str!("slice2_surface/boundaries_and_faults.rails")
        .replace("open_conn", "acquire")
        .replace("close_conn", "close");
    for width in [99, 100, 101] {
        let resource = "r".repeat(width - "extern resource  on fault release".len());
        let public_trait = "t".repeat(width - "pub trait ".len());
        let implemented = "t".repeat(40);
        let target = "a".repeat(width - format!("implement {implemented} for ").len());
        let associated = "a".repeat(width - "│ type  := u8".chars().count());
        let cases = [
            (
                resources.replace("conn", &resource),
                format!("extern resource {resource} on fault release"),
                format!("extern resource {resource}\n    on fault release"),
                3,
            ),
            (
                traits
                    .replace("trait measure\n", "pub trait measure\n")
                    .replace("measure", &public_trait),
                format!("pub trait {public_trait}"),
                format!("pub trait\n    {public_trait}"),
                10,
            ),
            (
                traits
                    .replace("measure", &implemented)
                    .replace("up_to", &target),
                format!("implement {implemented} for {target}"),
                format!("implement {implemented}\n    for {target}"),
                10,
            ),
            (
                traits.replace("item", &associated),
                format!("│ type {associated} := u8"),
                format!("│ type {associated} :=\n│     u8"),
                10,
            ),
        ];
        for (original, one, split, runs) in cases {
            assert_eq!(one.chars().count(), width);
            for written in [false, true] {
                let source = if written {
                    original.replacen(&one, &split, 1)
                } else {
                    original.clone()
                };
                let expected = if written || width > 100 { &split } else { &one };
                let printed = surface::format(&source).unwrap();
                assert!(printed.contains(&format!("\n{expected}\n")), "{printed}");
                assert!(expected.lines().all(|l| l.chars().count() <= 100));
                assert_eq!(surface::format(&printed).unwrap(), printed);
                assert_eq!(
                    surface::elaborate(&source).unwrap().print(),
                    surface::elaborate(&printed).unwrap().print()
                );
                for text in [&source, &printed] {
                    let report = script::check_surface(text);
                    assert_eq!(report.runs, runs);
                    assert!(report.failures.is_empty(), "{:?}", report.failures);
                }
            }
        }
        let path = format!("{}.rails", "p".repeat(40));
        let alias = "a".repeat(width - format!("import \"{path}\" as ").len());
        let one = format!("import \"{path}\" as {alias}");
        let split = format!("import \"{path}\"\n    as {alias}");
        check_import_layout(&path, &alias, &one, if width > 100 { &split } else { &one });
        check_import_layout(&path, &alias, &split, &split);
    }
}

const QUALIFIED_ENTRY: &str = include_str!("modules/qualified_layout/entry.rails");
const QUALIFIED_LIBRARY: &str = include_str!("modules/qualified_layout/lib.rails");

/// Format and execute both revisions of the same two-buffer workspace.
fn check_qualified_layout(
    source: &str,
    library: &str,
    expected: &str,
    invalid: &str,
    clause: &str,
) -> String {
    fn buffers<'a>(
        entry: &'a str,
        library: &'a str,
    ) -> impl FnMut(&str) -> Result<String, String> + Send + 'a {
        move |path| match path {
            "entry.rails" => Ok(entry.to_owned()),
            "lib.rails" => Ok(library.to_owned()),
            _ => Err(format!("unknown module {path}")),
        }
    }
    let format =
        |text: &str| surface::format_with_files("entry.rails", &mut buffers(text, library));
    let printed = format(source).unwrap();
    assert!(
        printed.contains(expected),
        "expected {expected:?} in\n{printed}"
    );
    assert_eq!(format(&printed).unwrap(), printed);
    let elaborate = |text: &str| {
        surface::elaborate_with_files("entry.rails", &mut buffers(text, library))
            .unwrap()
            .closed_program()
            .unwrap()
            .print()
    };
    assert_eq!(elaborate(source), elaborate(&printed));
    for text in [source, &printed] {
        let report =
            script::check_surface_with_files("entry.rails", text, &mut buffers(text, library));
        assert_eq!((report.runs, report.compared), (4, 4));
        assert!(report.failures.is_empty(), "{:?}", report.failures);
    }
    assert_eq!(format(invalid).unwrap_err().clause, clause);
    printed
}

#[test]
fn qualified_layout_named_outcome() {
    let head = "control named() ■ lib. ┄ Result.\n    response";
    let source = QUALIFIED_ENTRY.replace("control named() ■ lib.response", head);
    check_qualified_layout(
        &source,
        QUALIFIED_LIBRARY,
        head,
        &source.replace("    response", "    absent_member"),
        "U22",
    );
}

#[test]
fn qualified_layout_outcome_group() {
    for name in [
        "…lib ┄ Qualifier.\n    .response",
        "… ┄ Group.\n    lib. ┄ Outcomes.\n    response",
    ] {
        let source = QUALIFIED_ENTRY.replace("…lib.response", name);
        check_qualified_layout(
            &source,
            QUALIFIED_LIBRARY,
            name,
            &source.replace(name, "…lib.missing"),
            "U22",
        );
    }
}

#[test]
fn qualified_layout_implementation_trait() {
    let head = "implement lib ┄ Library.\n    . ┄ Interface.\n    measure for point";
    let source = QUALIFIED_ENTRY.replace("implement lib.measure for point", head);
    check_qualified_layout(
        &source,
        QUALIFIED_LIBRARY,
        head,
        &source.replace("    measure for point", "    absent for point"),
        "U22",
    );
}

#[test]
fn qualified_layout_generic_bound() {
    let head = "control measure_value<t: lib. ┄ Interface.\n    measure>(value: &t)";
    let source = QUALIFIED_ENTRY.replace("control measure_value<t: lib.measure>(value: &t)", head);
    check_qualified_layout(
        &source,
        QUALIFIED_LIBRARY,
        head,
        &source.replace("    measure>(", "    missing>("),
        "U22",
    );
}

#[test]
fn qualified_layout_implementation_target() {
    let head = "implement reader for lib. ┄ Target.\n    unit";
    let source = QUALIFIED_ENTRY.replace("implement reader for lib.unit", head);
    check_qualified_layout(
        &source,
        QUALIFIED_LIBRARY,
        head,
        &source.replace("    unit\n", "    absent\n"),
        "U22",
    );
}

#[test]
fn qualified_layout_associated_type() {
    let head = "│ type item := lib ┄ Type.\n│     .unit";
    let source = QUALIFIED_ENTRY.replace("│ type item := lib.unit", head);
    check_qualified_layout(
        &source,
        QUALIFIED_LIBRARY,
        head,
        &source.replace(head, "│ type item := lib.missing"),
        "U22",
    );
    let head = "│ type item := [lib. ┄ Element.\n│     unit]";
    let vector = QUALIFIED_ENTRY
        .replace("│ type item := lib.unit", head)
        .replace("value: &lib.unit)", "value: &[lib.unit])")
        .replace("│ │ ■ ok {value.x}", "│ │ ■ ok {target.x}")
        .replace(
            "│ forward read_value(&value, &value)",
            "│ items := [lib.unit {3}]\n│ forward read_value(&value, &items)",
        );
    check_qualified_layout(
        &vector,
        QUALIFIED_LIBRARY,
        head,
        &vector.replace("    unit]", "    missing]"),
        "U22",
    );
}

#[test]
fn qualified_layout_bound_delimiter() {
    let member = "m".repeat(96);
    let library = QUALIFIED_LIBRARY.replace("trait measure", &format!("trait {member}"));
    let entry = QUALIFIED_ENTRY.replace("lib.measure", &format!("lib.{member}"));
    let head = format!("control measure_value<t: lib. ┄ Bound.\n    {member}");
    let source = entry.replace(&format!("control measure_value<t: lib.{member}"), &head);
    let expected = format!("{head}\n    >(");
    check_qualified_layout(
        &source,
        &library,
        &expected,
        &source.replace(&head, "control measure_value<t: lib.missing"),
        "U22",
    );
}

#[test]
fn qualified_layout_width_boundaries() {
    for (kind, alias, old, header, wrapped, indent, clause) in [
        (
            "effect",
            "net",
            "read",
            "control named() ■ lib.response uses @",
            "control named()\n    ■ lib.response uses @",
            "        ",
            "G8",
        ),
        (
            "named",
            "lib",
            "response",
            "control named() ■ @",
            "control named()\n    ■ @",
            "    ",
            "U22",
        ),
        (
            "group",
            "lib",
            "response",
            "control grouped() ■ unused │ …@",
            "control grouped()\n    ■ unused\n    ■ …@",
            "    ",
            "U22",
        ),
        (
            "trait",
            "lib",
            "measure",
            "implement @ for point",
            "implement @\n    for point",
            "    ",
            "U22",
        ),
        (
            "bound",
            "lib",
            "measure",
            "control measure_value<t: @>(",
            "control measure_value<\n    t: @>(",
            "    ",
            "U22",
        ),
        (
            "target",
            "lib",
            "unit",
            "implement reader for @",
            "implement reader\n    for @",
            "    ",
            "U22",
        ),
        (
            "associated",
            "lib",
            "unit",
            "│ type item := @",
            "│ type item :=\n│     @",
            "│     ",
            "U22",
        ),
    ] {
        let template = if kind == "effect" {
            QUALIFIED_ENTRY.replace(
                "control named() ■ lib.response",
                &header.replace('@', "net.read"),
            )
        } else {
            QUALIFIED_ENTRY.to_owned()
        };
        for width in [99, 100, 101] {
            let member =
                "n".repeat(width - header.replace('@', &format!("{alias}.")).chars().count());
            let path = format!("{alias}.{member}");
            let entry = template.replace(&format!("{alias}.{old}"), &path);
            let library = if kind == "effect" {
                QUALIFIED_LIBRARY.to_owned()
            } else {
                QUALIFIED_LIBRARY.replace(old, &member)
            };
            let flat = header.replace('@', &path);
            assert_eq!(flat.chars().count(), width);
            for (written, expected_header) in [
                (path.clone(), if width > 100 { wrapped } else { header }),
                (format!("{alias} ┄ Name.\n{indent}.{member}"), header),
                (format!("{alias}. ┄ Name.\n{indent}{member}"), header),
            ] {
                let shown = expected_header.replace('@', &written);
                let spelling = header.replace('@', &written);
                let source = entry.replace(&flat, &spelling);
                let invalid_member = if kind == "effect" { "7" } else { "missing" };
                let invalid =
                    source.replacen(&spelling, &spelling.replace(&member, invalid_member), 1);
                let printed = check_qualified_layout(&source, &library, &shown, &invalid, clause);
                let (_, after) = printed
                    .split_once(&shown)
                    .expect("the declaration was checked");
                for line in format!("{shown}{after}")
                    .lines()
                    .take(shown.lines().count())
                {
                    assert!(line.chars().count() <= 100, "{line}");
                }
            }
        }
    }
}

/// RS18: a bind `x := ω(ā)` decides the control `ω` ([U6]), which in a file
/// that another imports is the control of that file, and `a.ω` the control
/// of the file imported as `a`. Before, the reader renamed such a name only
/// as a function: the bind of an imported file decided the entry file's
/// control of the same name (the run below ended `result {10}`), and a bind
/// of `util.outer` was refused by [U22].
#[test]
fn a_bind_of_an_operation_decides_the_control_of_its_own_file_rs18() {
    const UTIL: &str = "\
control inner(x: u32) ■ result {value: u32} ⇐ value = x
│ ■ result {x}
╵

pub control outer(x: u32) ■ result {value: u32} ⇐ value = x
│ v := inner(x)
│ ■ result {v}
╵
";
    const ENTRY: &str = "\
import \"util.rails\" as util

control inner(x: u32) ⊢ x < 100 ■ result {value: u32} ⇐ value = x + 1
│ ■ result {x + 1}
╵

pub control main(x: u32) ⊢ x < 100 ■ result {value: u32} ⇐ value = x + x + 1
│ v := util.outer(x)
│ w := inner(x)
│ ■ result {v + w}
╵

//! check
//! run main(4) => done result {9}
";
    let files = [
        ("entry.rails", ENTRY.to_string()),
        ("util.rails", UTIL.to_string()),
    ];
    let report =
        script::check_surface_with_files("entry.rails", ENTRY, &mut read_from_send(&files));
    assert!(report.failures.is_empty(), "{:?}", report.failures);
    assert_eq!((report.runs, report.compared), (1, 1));
    let printed = surface::elaborate_with_files("entry.rails", &mut read_from_send(&files))
        .unwrap_or_else(|error| panic!("{error}"))
        .closed_program()
        .unwrap_or_else(|error| panic!("{error}"))
        .print();
    assert!(printed.contains("Δ util__inner(x)"), "{printed}");
    assert!(printed.contains("Δ util__outer(x)"), "{printed}");
}

/// [`read_from`] for the readers that run on a stack of their own.
fn read_from_send<'a>(
    files: &'a [(&'a str, String)],
) -> impl FnMut(&str) -> Result<String, String> + Send + 'a {
    move |path: &str| {
        files
            .iter()
            .find(|(name, _)| *name == path)
            .map(|(_, text)| text.clone())
            .ok_or_else(|| format!("no file `{path}`"))
    }
}

const UNPACK: &str = include_str!("modules/unpack.rails");
const LETTERS: &str = include_str!("modules/lib/letters.rails");

fn unpack_files(entry: &str) -> [(&'static str, String); 2] {
    [
        ("entry.rails", entry.to_string()),
        ("lib/letters.rails", LETTERS.to_string()),
    ]
}

#[test]
fn qualified_unpacking_uses_the_imported_struct_u22() {
    // The local pair takes one field, the imported pair takes two.
    let loose = UNPACK
        .replace("row.pair {id, sender}", "row . pair { id,sender }")
        .replace(
            "row.point {first, second}",
            "row.\n│     point {first, second}",
        );
    let files = unpack_files(&loose);
    let canonical = surface::format_with_files("entry.rails", &mut read_from_send(&files))
        .expect("format supplied buffers");
    assert_eq!(canonical, UNPACK);
    let files = unpack_files(&canonical);
    let second = surface::format_with_files("entry.rails", &mut read_from_send(&files)).unwrap();
    assert_eq!(second, canonical);
    let report =
        script::check_surface_with_files("entry.rails", &canonical, &mut read_from_send(&files));
    assert!(report.failures.is_empty(), "{:?}", report.failures);
    assert_eq!((report.runs, report.compared), (4, 4));
    let elaborated =
        surface::elaborate_with_files("entry.rails", &mut read_from_send(&files)).unwrap();
    let program = elaborated.resolve().unwrap();
    check::check(&program)
        .unwrap_or_else(|e| panic!("{e}"))
        .revalidate()
        .unwrap();
}

#[test]
fn qualified_unpacking_checks_visibility_kind_and_binders_u22() {
    let pattern = "row.pair {id, sender}";
    for (replacement, clause, detail) in [
        ("row.hidden {id, sender}", "U22", "`hidden` is not `pub`"),
        ("row.absent {id, sender}", "U22", "no declaration `absent`"),
        (
            "row.choice {id, sender}",
            "U22",
            "a variant, where a struct is expected",
        ),
        (
            "row.pair {row, sender}",
            "U21",
            "`row` names an import and cannot name a value",
        ),
    ] {
        let files = unpack_files(&UNPACK.replace(pattern, replacement));
        let error = surface::elaborate_with_files("entry.rails", &mut read_from_send(&files))
            .expect_err("invalid unpacking accepted");
        assert_eq!(error.clause, clause, "{replacement}: {error}");
        assert!(error.message.contains(detail), "{replacement}: {error}");
    }
}

#[test]
fn qualified_unpacking_checks_the_imported_field_count_u22() {
    for (binders, count) in [("first", 1), ("first, second, extra", 3)] {
        let entry = UNPACK.replace(
            "row.point {first, second}",
            &format!("row.point {{{binders}}}"),
        );
        let files = unpack_files(&entry);
        let reason = surface::elaborate_with_files("entry.rails", &mut read_from_send(&files))
            .map_err(|error| error.to_string())
            .and_then(|module| module.resolve().map_err(|error| error.to_string()))
            .expect_err("wrong number of binders accepted");
        assert!(
            reason.contains("[C1]") && reason.contains(&format!("has 2 fields, and {count} names")),
            "{reason}"
        );
    }
}

#[test]
fn qualified_unpacking_moves_the_whole_owner_u22() {
    fn stuck_and_rejected(body: &str, state: &str, clause: &str, detail: &str) {
        let entry = format!(
            "import \"lib/letters.rails\" as row\n\n\
            pub async control main() ■ done\n\
            │ Δ promise(): made {{g: promise<u64>, f}}\n\
            │ p := row.pair {{17, ▾g}}\n\
            │ row.pair {{id, sender}} := ▾p\n\
            {body}│ ■ done\n╵\n\n//! run main() => stuck {state}\n"
        );
        let files = unpack_files(&entry);
        let report =
            script::check_surface_with_files("entry.rails", &entry, &mut read_from_send(&files));
        assert!(report.failures.is_empty(), "{:?}", report.failures);
        assert_eq!(report.runs, 1);
        assert_eq!(
            report.stuck.iter().map(String::as_str).collect::<Vec<_>>(),
            [state]
        );
        let elaborated =
            surface::elaborate_with_files("entry.rails", &mut read_from_send(&files)).unwrap();
        let program = elaborated.resolve().unwrap();
        let error = check::check(&program).expect_err("broken ownership accepted");
        assert_eq!(error.clause, clause, "{error}");
        assert!(error.message.contains(detail), "{error}");
    }
    stuck_and_rejected(
        "",
        "X5 E-Scope",
        "O5",
        "`sender` holds an unconsumed obligation",
    );
    stuck_and_rejected(
        "│ abandon(▾sender)\n│ row.pair {next_id, other} := ▾p\n│ abandon(▾other)\n",
        "X2 E-Var",
        "O2",
        "`p` may not be available",
    );
}

const PARENT: &str = include_str!("modules/parent.rails");

#[test]
fn disk_imports_can_return_through_the_parent_directory_u21() {
    let path = "tests/modules/parent.rails";
    let parent_first = PARENT
        .replace(
            "lib/letters.rails\" as direct",
            "../../../v2/tests/modules/lib/letters.rails\" as direct",
        )
        .replace(
            "../../../v2/tests/modules/lib/letters.rails\" as back",
            "lib/letters.rails\" as back",
        );
    assert_ne!(PARENT, parent_first);
    for text in [PARENT, &parent_first] {
        let report = script::check_surface_file(path, text);
        assert!(report.failures.is_empty(), "{:?}", report.failures);
        assert_eq!((report.runs, report.compared), (2, 2));
        let formatted = surface::format_file_source(path, text).unwrap();
        assert_eq!(formatted, text);
    }
    assert_eq!(surface::format_file(path).unwrap(), PARENT);
    let module = surface::elaborate_file(path).unwrap();
    check::check(&module.resolve().unwrap())
        .unwrap()
        .revalidate()
        .unwrap();
}

#[test]
fn disk_cycles_are_reported_before_rereading_the_entry_u21() {
    let entry = "tests/modules/parent.rails";
    let text = "import \"../../../v2/tests/modules/parent.rails\" as self_ref\n";
    let error = surface::format_file_source(entry, text).expect_err("cycle to unsaved entry");
    assert_eq!(error.clause, "U21");
    assert_eq!(
        error.message,
        "the imports form a cycle: tests/modules/parent.rails → ../v2/tests/modules/parent.rails"
    );
}

#[test]
fn virtual_imports_have_no_disk_working_directory_u21() {
    let entry = "tests/modules/parent.rails";
    let mut reads = Vec::new();
    let result = surface::elaborate_with_files(entry, &mut |path| {
        reads.push(path.to_string());
        match path {
            "tests/modules/parent.rails" => Ok(PARENT.to_string()),
            "tests/modules/lib/letters.rails" | "../v2/tests/modules/lib/letters.rails" => {
                Ok(LETTERS.to_string())
            }
            _ => Err(format!("unknown {path}")),
        }
    });
    let error = result
        .unwrap()
        .resolve()
        .expect_err("two distinct nominal types");
    assert_eq!(error.clause, "C1");
    assert_eq!(
        reads,
        [
            entry,
            "tests/modules/lib/letters.rails",
            "../v2/tests/modules/lib/letters.rails"
        ]
    );
}

#[test]
fn the_virtual_entry_keeps_its_spelling_and_has_one_read_u21() {
    let mut reads = Vec::new();
    let error = surface::elaborate_with_files("scripts/./try.rails", &mut |name| {
        reads.push(name.to_string());
        Ok("import \"try.rails\" as back\n".to_string())
    })
    .expect_err("normalised entry cycle");
    assert_eq!(error.clause, "U21");
    assert_eq!(
        error.message,
        "the imports form a cycle: scripts/./try.rails → scripts/try.rails"
    );
    assert_eq!(reads, ["scripts/./try.rails"]);
}

#[test]
fn fieldless_constructors_and_limits_are_values_rs27() {
    fn done_and_accepted(entry: &str) -> String {
        let files = [
            ("entry.rails", entry.to_owned()),
            (
                "lib/post.rails",
                include_str!("modules/lib/post.rails").to_owned(),
            ),
        ];
        let report =
            script::check_surface_with_files("entry.rails", entry, &mut read_from_send(&files));
        assert!(report.failures.is_empty(), "{:?}", report.failures);
        assert_eq!((report.runs, report.compared), (8, 8));
        let elaborated =
            surface::elaborate_with_files("entry.rails", &mut read_from_send(&files)).unwrap();
        let program = elaborated.resolve().unwrap();
        check::check(&program).unwrap().revalidate().unwrap();
        surface::format_with_files("entry.rails", &mut read_from_send(&files)).unwrap()
    }

    let text = include_str!("modules/fieldless.rails");
    let printed = done_and_accepted(text);
    assert_eq!(printed, text);
    let explicit = text
        .replace("slot.empty", "slot.empty {}")
        .replace("mail.side.left", "mail.side.left {}")
        .replace("mail.side.right", "mail.side.right {}")
        .replace("Δ flag.on\n", "Δ flag.on {}\n");
    let second = done_and_accepted(&explicit);
    assert_eq!(done_and_accepted(&second), second);

    for (from, to, detail) in [
        ("slot.empty", "slot.full", "has 1 fields, and 0 are given"),
        (
            "mail.side.left",
            "mail.side.missing",
            "has no constructor `missing`",
        ),
    ] {
        let entry = format!(
            "//! reject C1\n{}",
            text.split("//! run").next().unwrap().replacen(from, to, 1)
        );
        let files = [
            ("entry.rails", entry.clone()),
            (
                "lib/post.rails",
                include_str!("modules/lib/post.rails").to_owned(),
            ),
        ];
        let report =
            script::check_surface_with_files("entry.rails", &entry, &mut read_from_send(&files));
        assert!(report.failures.is_empty(), "{:?}", report.failures);
        assert_eq!(report.rejected.as_deref(), Some("C1"));
        let elaborated =
            surface::elaborate_with_files("entry.rails", &mut read_from_send(&files)).unwrap();
        let error = elaborated.resolve().expect_err("bad constructor accepted");
        assert!(error.to_string().contains(detail), "{error}");
    }
}

#[test]
fn a_value_hiding_the_variant_name_still_has_fields_rs27() {
    fn stuck_and_rejected(source: &str, state: &str, clause: &str) {
        let report = script::check_surface(source);
        assert!(report.failures.is_empty(), "{:?}", report.failures);
        assert_eq!(report.runs, 1);
        assert_eq!(
            report.stuck.iter().map(String::as_str).collect::<Vec<_>>(),
            [state]
        );
        let program = villanelle_v2::load_surface(source).unwrap();
        let error = check::check(&program).expect_err("broken ownership accepted");
        assert_eq!(error.clause, clause, "{error}");
    }

    let partial = "variant slot: empty │ waiting {send: promise<u64>}

struct holder {empty: slot}

control relay(slot: holder) ■ made {item: slot}
│ ■ made {▾slot.empty}
╵

pub control trial() ■ done │ wrong
│ Δ relay(holder {slot.empty}): made {item}
│ Δ ▾item: empty → ■ done │ waiting {send}
│ abandon(▾send)
│ ■ wrong
╵

//! run trial() => stuck X2 E-Field
";
    let unmarked = partial.replace("▾slot.empty", "slot.empty");
    let error = villanelle_v2::load_surface(&unmarked).expect_err("unmarked field move");
    assert!(error.contains("[U11]"), "{error}");
    stuck_and_rejected(partial, "X2 E-Field", "O3");

    let twice = "variant slot: empty │ waiting {send: promise<u64>}

control make() ■ made {item: slot}
│ ■ made {slot.empty}
╵

pub control trial() ■ done │ wrong
│ Δ make(): made {item}
│ Δ ▾item: empty │ waiting {g} → abandon(▾g)
│ Δ ▾item: empty → ■ done │ waiting {send}
│ abandon(▾send)
│ ■ wrong
╵

//! run trial() => stuck X2 E-Var
";
    stuck_and_rejected(twice, "X2 E-Var", "O2");
}

#[test]
fn the_same_field_survives_an_import_rs28() {
    let source = include_str!("modules/lib/lamps.rails");
    let entry = include_str!("modules/shadow.rails");
    let local = format!(
        "{source}\n{}",
        entry.split_once('\n').unwrap().1.replace("mail.", "")
    );
    for text in [local.as_str(), entry] {
        let files = [
            ("entry.rails", text.to_owned()),
            ("lib/lamps.rails", source.to_owned()),
        ];
        let report =
            script::check_surface_with_files("entry.rails", text, &mut read_from_send(&files));
        assert!(report.failures.is_empty(), "{:?}", report.failures);
        assert_eq!((report.runs, report.compared), (20, 20));
        let elaborated =
            surface::elaborate_with_files("entry.rails", &mut read_from_send(&files)).unwrap();
        let program = elaborated.resolve().unwrap();
        check::check(&program).unwrap().revalidate().unwrap();
    }
}

#[test]
fn a_missing_field_cannot_turn_into_a_constructor_rs28() {
    let entry = "//! reject C1\nimport \"lib/lamps.rails\" as mail\n";
    let library = "copy variant lamp: on │ off

copy struct bits {lit: lamp}

control read(lamp: bits) ■ on │ off
│ value: lamp := lamp.on
│ Δ value: on → ■ on │ off → ■ off
╵

pub control bound(set: bool) ■ on │ off
│ forward read(bits {? set → lamp.on │ lamp.off})
╵
";
    let files = [
        ("entry.rails", entry.to_owned()),
        ("lib/lamps.rails", library.to_owned()),
    ];
    let report =
        script::check_surface_with_files("entry.rails", entry, &mut read_from_send(&files));
    assert!(report.failures.is_empty(), "{:?}", report.failures);
    assert_eq!(report.rejected.as_deref(), Some("C1"));
    let elaborated =
        surface::elaborate_with_files("entry.rails", &mut read_from_send(&files)).unwrap();
    let error = elaborated.resolve().expect_err("unbound field accepted");
    assert!(error.to_string().contains("has no field `on`"), "{error}");
}

// The file containing the script imports the library. Only the library
// imports the third file. No name goes backwards across either edge.
fn module_pair_rs29(entry: &str, library: &str, directive: &str) -> [(&'static str, String); 3] {
    [
        (
            "entry.rails",
            format!("import \"lib/unit.rails\" as unit\n\n{entry}\n\n{directive}\n"),
        ),
        ("lib/unit.rails", library.to_owned()),
        (
            "lib/rows.rails",
            "pub copy struct details {value: u32}\n".to_owned(),
        ),
    ]
}

fn done_and_accepted_rs29(entry: &str, library: &str) {
    let files = module_pair_rs29(entry, library, "//! run sample() => done answer {7}");
    let report =
        script::check_surface_with_files("entry.rails", &files[0].1, &mut read_from_send(&files));
    assert!(
        report.failures.is_empty(),
        "{library}: {:?}",
        report.failures
    );
    assert_eq!((report.runs, report.compared), (1, 1));
    let elaborated =
        surface::elaborate_with_files("entry.rails", &mut read_from_send(&files)).unwrap();
    let program = elaborated.resolve().unwrap();
    check::check(&program).unwrap().revalidate().unwrap();

    // A name shared by a declared outcome and a control must
    // survive both the merge and the reading of its printed core.
    let core = elaborated.closed_program().unwrap().print();
    let replay = script::check(&format!(
        "{core}\n//! check\n//! run sample() => done answer {{7}}\n"
    ));
    assert!(replay.failures.is_empty(), "{core}: {:?}", replay.failures);
    assert_eq!((replay.runs, replay.compared), (1, 1));
}

fn refused_rs29(entry: &str, library: &str, clause: &str, part: &str) {
    let files = module_pair_rs29(entry, library, &format!("//! reject {clause}"));
    let report =
        script::check_surface_with_files("entry.rails", &files[0].1, &mut read_from_send(&files));
    assert!(
        report.failures.is_empty(),
        "{library}: {:?}",
        report.failures
    );
    assert_eq!(report.rejected.as_deref(), Some(clause));
    let message = surface::elaborate_with_files("entry.rails", &mut read_from_send(&files))
        .map_err(|error| error.to_string())
        .and_then(|elab| elab.resolve().map_err(|error| error.to_string()))
        .expect_err("used a declaration of the caller");
    assert!(message.contains(part), "{library}: {message}");
}

fn caller_rs29(decl: &str) -> String {
    format!("{decl}\n\npub control sample() ■ answer {{n: u32}}\n│ forward unit.bound()\n╵")
}

fn library_rs29(body: &str) -> String {
    format!("pub control bound() ■ answer {{n: u32}}\n{body}\n╵\n")
}

#[test]
fn constructors_and_types_are_local_to_their_module_rs29() {
    let lamp = caller_rs29("copy variant lamp: green │ blue");
    let bare = library_rs29("│ value := lamp.green\n│ ■ answer {7}");
    for entry in [&lamp, &lamp.replace("copy variant", "pub copy variant")] {
        for library in [&bare, &bare.replace("lamp.green", "lamp.green {}")] {
            refused_rs29(
                entry,
                library,
                "U22",
                "`lamp` names a variant in the entry file",
            );
        }
    }
    let different = format!("copy variant lamp: on │ off\n\n{bare}");
    refused_rs29(&lamp, &different, "C1", "has no constructor `green`");
    let other_kind = format!("copy struct lamp {{value: u32}}\n\n{bare}");
    refused_rs29(
        &lamp,
        &other_kind,
        "U22",
        "`lamp` names a variant in the entry file",
    );

    let details = caller_rs29("copy struct details {value: u32}");
    let construction = library_rs29("│ row := details {7}\n│ ■ answer {row.value}");
    for library in [
        construction.as_str(),
        &library_rs29("│ ~rows: [details] := []\n│ ■ answer {7}"),
        &library_rs29("│ details {n} := details {7}\n│ ■ answer {n}"),
    ] {
        refused_rs29(
            &details,
            library,
            "U22",
            "`details` names a struct in the entry file",
        );
    }
    refused_rs29(
        &caller_rs29("struct details<t> {value: t}"),
        &library_rs29("│ ~rows: [details<u32>] := []\n│ ■ answer {7}"),
        "U22",
        "`details` names a struct in the entry file",
    );

    done_and_accepted_rs29(
        &details,
        &format!("copy struct details {{value: u32}}\n\n{construction}"),
    );
    done_and_accepted_rs29(
        &details,
        &format!(
            "import \"rows.rails\" as rows\n\n{}",
            construction.replace("details", "rows.details")
        ),
    );
    done_and_accepted_rs29(
        &lamp,
        "copy struct bits {green: u32}

control read(lamp: bits) ■ answer {n: u32}
│ ■ answer {lamp.green}
╵

pub control bound() ■ answer {n: u32}
│ forward read(bits {7})
╵
",
    );
    done_and_accepted_rs29(
        &lamp,
        "copy variant lamp: on │ off

pub control bound() ■ answer {n: u32}
│ f := lamp.off
│ Δ f: off → ■ answer {7} │ on → ■ answer {8}
╵
",
    );
}

#[test]
fn a_library_cannot_call_the_entry_file_rs29() {
    let entry = caller_rs29("control helper() ■ answer {n: u32}\n│ ■ answer {7}\n╵");
    for head in [entry.as_str(), &format!("pub {entry}")] {
        for body in [
            "│ forward helper()",
            "│ Δ helper(): answer {n}\n│ ■ answer {n}",
            "│ x := helper()\n│ ■ answer {x}",
            "│ value := capture helper()\n│ Δ ▾value: answer {n}\n│ ■ answer {n}",
        ] {
            refused_rs29(
                head,
                &library_rs29(body),
                "U22",
                "`helper` names a control in the entry file",
            );
        }
    }
    refused_rs29(
        &caller_rs29("function helper(): u32 := 7"),
        &library_rs29("│ ■ answer {helper()}"),
        "U22",
        "`helper` names a function in the entry file",
    );
    refused_rs29(
        &caller_rs29("function helper(n: u32): u32 := n"),
        "control apply(f: u32 → u32) ■ answer {n: u32}
│ ■ answer {f(7)}
╵

pub control bound() ■ answer {n: u32}
│ forward apply(helper)
╵
",
        "U22",
        "`helper` names a function in the entry file",
    );
    refused_rs29(
        &caller_rs29("control ping() ■ ok\n│ ■ ok\n╵"),
        &library_rs29("│ ping()\n│ ■ answer {7}"),
        "U22",
        "`ping` names a control in the entry file",
    );
    refused_rs29(
        &caller_rs29("boundary work()\n│ terminate\n╵\ncontingency(m: string)\n│ terminate\n╵"),
        &library_rs29("│ supervise work()\n│ ■ answer {7}"),
        "U22",
        "`work` names a boundary in the entry file",
    );
    refused_rs29(
        "async control helper() ■ answer {n: u32}\n│ ■ answer {7}\n╵",
        "pub async control bound() ■ answer {n: u32}
│ ~s: tasks<helper> := tasks()
│ spawn helper() into s
│ Δ await next s: answer {n} │ empty → ⊥
│ Δ await next s: empty │ answer → ⊥
│ ■ answer {n}
╵",
        "U22",
        "`helper` names a control in the entry file",
    );
    let local = "control helper() ■ answer {n: u32}\n│ ■ answer {7}\n╵";
    done_and_accepted_rs29(
        &entry.replace("{7}", "{19}"),
        &format!("{local}\n\n{}", library_rs29("│ forward helper()")),
    );
}

#[test]
fn a_callable_parameter_hides_the_declaration_in_its_own_file_rs29() {
    for (decl, use_parameter) in [
        (
            "function f(x: u32): u32 := 19",
            "control indirect(f: u32 → u32) ■ answer {n: u32}
│ ■ answer {f(7)}
╵

pub control bound() ■ answer {n: u32}
│ forward indirect(x ↦ x)
╵",
        ),
        (
            "control f(n: u32) ■ answer {x: u32}
│ ■ answer {19}
╵",
            "control indirect(f: (u32) ■ answer {n: u32}) ■ answer {n: u32}
│ Δ f(7): answer {n}
│ ■ answer {n}
╵

control echo(k: u32) ■ answer {n: u32}
│ ■ answer {k}
╵

pub control bound() ■ answer {n: u32}
│ forward indirect(echo)
╵",
        ),
    ] {
        let local = format!("{decl}\n\n{use_parameter}\n");
        let entry = caller_rs29(decl);
        done_and_accepted_rs29(&entry, &local);
        done_and_accepted_rs29(&entry, use_parameter);
    }
}

#[test]
fn the_result_of_a_callable_parameter_names_a_type_of_its_own_file_rs29() {
    let library = "copy struct row {n: u32}

control ask(make: (u32) ■ made {v: row} │ none) ■ answer {n: u32}
│ Δ make(7): made {v} │ none → ■ answer {0}
│ ■ answer {v.n}
╵

control build(n: u32) ■ made {v: row} │ none
│ ? n = 0 → ■ none
│ ■ made {row {n}}
╵

pub control bound() ■ answer {n: u32}
│ forward ask(build)
╵";
    for other in [
        "",
        "copy struct row {b: bool}",
        "copy variant row: up │ down",
    ] {
        done_and_accepted_rs29(&caller_rs29(other), library);
    }
    let missing = library.replace("made {v: row} │ none) ■", "made {v: line} │ none) ■");
    refused_rs29(&caller_rs29(""), &missing, "C1", "is not a declared type");
    let other = caller_rs29("copy struct line {n: u32}");
    refused_rs29(&other, &missing, "U22", "outside this file");
}

#[test]
fn the_trait_names_its_controls_even_when_the_entry_has_one_rs29() {
    let entry = caller_rs29("control peek() ■ ok\n│ ■ ok\n╵");
    for visibility in ["", "pub "] {
        let library = format!(
            "{visibility}trait watcher
│ control peek(with: &self) ■ seen
╵

copy struct eye {{x: u32}}

implement watcher for eye
│ control peek(with: &self) ■ seen
│ │ ■ seen
│ ╵
╵

{}",
            library_rs29("│ ■ answer {7}")
        );
        done_and_accepted_rs29(&entry, &library);
        let call = library.replace("│ │ ■ seen", "│ │ peek()\n│ │ ■ seen");
        refused_rs29(
            &entry,
            &call,
            "U22",
            "`peek` names a control in the entry file",
        );
    }
}

// [U6] uses the contract of a control parameter at a short binding.
// [U26] needs the same lookup to exclude operations from a value arm.
fn indirect_rs29(callable: &str, value: &str, argument: &str) -> String {
    format!(
        "control indirect(f: {callable}) ■ answer {{n: u32}}
│ x := {value}
│ ■ answer {{x}}
╵

control echo(k: u32) ■ answer {{n: u32}}
│ ■ answer {{k}}
╵

pub control bound() ■ answer {{n: u32}}
│ forward indirect({argument})
╵
"
    )
}

#[test]
fn the_parameter_decides_the_kind_of_a_short_binding_rs29() {
    for decl in [
        "",
        "function f(x: u32): u32 := 19",
        "control f(n: u32) ■ answer {x: u32}\n│ ■ answer {19}\n╵",
    ] {
        let entry = caller_rs29(decl);
        for (ty, arg) in [("u32 → u32", "x ↦ x"), ("(u32) ■ answer {n: u32}", "echo")] {
            let library = indirect_rs29(ty, "f(7)", arg);
            done_and_accepted_rs29(&entry, &library);
            done_and_accepted_rs29(&entry, &format!("{decl}\n\n{library}"));
        }
    }

    for (contract, reason) in [
        ("answer {n: u32} │ absent", "has 2 alternatives"),
        ("answer {n: u32, other: u32}", "has 2 fields"),
        ("answer", "has 0 fields"),
    ] {
        let library = format!(
            "control indirect(f: (u32) ■ {contract}) ■ answer {{n: u32}}
│ x := f(7)
│ ■ answer {{x}}
╵

pub control bound() ■ answer {{n: u32}}
│ ■ answer {{7}}
╵
"
        );
        refused_rs29(&caller_rs29(""), &library, "U6", reason);
    }
}

#[test]
fn a_value_arm_accepts_only_the_function_parameter_rs29() {
    let arm = "Δ true: true → f(7) │ false → 0";
    let function = indirect_rs29("u32 → u32", arm, "x ↦ x");
    let operation = indirect_rs29("(u32) ■ answer {n: u32}", arm, "echo");
    for decl in [
        "control f(n: u32) ■ answer {x: u32}\n│ ■ answer {19}\n╵",
        "function f(x: u32): u32 := 19",
        "",
    ] {
        let entry = caller_rs29(decl);
        done_and_accepted_rs29(&entry, &function);
        refused_rs29(&entry, &operation, "U26", "`f(…)` is an operation");
    }
}

#[test]
fn the_file_of_a_contract_decides_whether_one_name_is_an_outcome_rs29() {
    let entry = caller_rs29("outcome answer_set: answer {n: u32}");
    let missing = "pub control bound() ■ answer_set\n│ ■ answer {7}\n╵";
    // Without a visible group this contract lists one alternative,
    // answer_set. It has no alternative called answer.
    refused_rs29(&entry, missing, "U15", "`answer` is not an alternative");
    for library in [
        missing.replace("■ answer_set", "■ …answer_set"),
        format!(
            "struct held {{value: outcome<answer_set>}}\n\n{}",
            library_rs29("│ ■ answer {7}")
        ),
        format!(
            "control probe() ■ answer {{n: u32}}\n│ ■ answer {{7}}\n╵\n\n{}",
            library_rs29("│ Δ probe(): …answer_set → ■ answer {7}")
        ),
    ] {
        refused_rs29(
            &entry,
            &library,
            "U22",
            "`answer_set` names an outcome in the entry file",
        );
    }
    let entry = "outcome answer: done

pub control sample() ■ answer {n: u32}
│ Δ unit.bound(): answer → ■ answer {7}
╵";
    for library in [
        "pub control bound() ■ answer\n│ ■ answer\n╵",
        "outcome answer: other\n\npub control bound()\n    ■ answer ⇐ true\n│ ■ answer\n╵",
    ] {
        done_and_accepted_rs29(entry, library);
    }
}

#[test]
fn a_named_contract_keeps_its_forwarding_rule_rs29() {
    let outcome = "pub outcome answer_set: answer {n: u32}";
    let entry = "pub control sample() ■ unit.answer_set\n│ forward unit.bound()\n╵";
    let library = format!("pub control bound() ■ answer_set\n│ ■ answer {{7}}\n╵\n\n{outcome}");
    done_and_accepted_rs29(entry, &library);
    done_and_accepted_rs29(
        &entry.replace("unit.answer_set", "…unit.answer_set"),
        &library.replace("■ answer_set", "■ …answer_set"),
    );
    refused_rs29(
        entry,
        &library.replace("pub outcome", "outcome"),
        "U22",
        "which is not `pub`",
    );
    let caller = format!(
        "{outcome}\n\n{}",
        entry.replace("unit.answer_set", "answer_set")
    );
    let plain = library_rs29("│ ■ answer {7}");
    done_and_accepted_rs29(&caller, &plain);
    refused_rs29(
        &caller.replace("■ answer_set", "■ …answer_set"),
        &plain,
        "U14",
        "to be an own entry",
    );
}

#[test]
fn the_trait_reads_the_payload_of_a_named_outcome_rs30() {
    for contract in ["seen", "…seen"] {
        let library = format!(
            "outcome seen
├ zero {{k: [u32]}}
└ other

trait watcher
│ control peek(with: &self) ■ {contract}
╵

{}",
            library_rs29("│ ■ answer {7}")
        );
        let entry = caller_rs29("");
        done_and_accepted_rs29(&entry, &library);
        for (ty, clause) in [("cell", "W16"), ("future", "W17"), ("promise", "W17")] {
            let bad = library.replace("[u32]", &format!("[{ty}<u32>]"));
            refused_rs29(&entry, &bad, clause, "the payload field `k`");
        }
    }
}

#[test]
fn the_use_selects_the_declaration_with_that_spelling_rs29() {
    let data = "pub copy struct mark {value: u32}";
    let group = "pub outcome mark: answer {n: u32}";
    let operation = "pub control mark(n: u32) ■ answer {n: u32}\n│ ■ answer {n}\n╵";
    let entry = "pub control sample() ■ unit.mark
│ row := unit.mark {7}
│ forward unit.mark(row.value)
╵";
    for declarations in [
        [data, group, operation],
        [data, operation, group],
        [group, data, operation],
        [group, operation, data],
        [operation, data, group],
        [operation, group, data],
    ] {
        let library = declarations.join("\n\n");
        done_and_accepted_rs29(entry, &library);
        for private in [data, group, operation] {
            let hidden = library.replace(private, &private[4..]);
            refused_rs29(entry, &hidden, "U22", "`mark` is not `pub`");
        }
    }

    let function = "pub function mark(x: u32): u32 := x";
    let call = "pub control sample() ■ answer {n: u32}
│ row := unit.mark {7}
│ ■ answer {unit.mark(row.value)}
╵";
    for declarations in [[data, function], [function, data]] {
        done_and_accepted_rs29(call, &declarations.join("\n\n"));
    }
}

#[test]
fn the_second_declaration_keeps_its_module_name_rs29() {
    let entry = "pub control sample() ■ answer {n: u32}\n│ ■ answer {7}\n╵";
    let data = "pub copy struct mark {value: u32}";
    let operation = "pub control mark(n: u32) ■ answer {n: u32}\n│ ■ answer {n}\n╵";
    let library = format!("{data}\n\n{operation}");
    refused_rs29(
        &entry.replace("■ answer {7}", "forward mark(7)"),
        &library,
        "C1",
        "`mark` is not a control",
    );
    refused_rs29(
        &entry.replace("■ answer {7}", "a := mark {7}\n│ ■ answer {a.value}"),
        &format!("{operation}\n\n{data}"),
        "C1",
        "`mark` is not a struct type",
    );
    let application = format!(
        "{library}\n\n{}",
        library_rs29("│ row := mark {7}\n│ forward mark(row.value)")
    );
    done_and_accepted_rs29(
        &caller_rs29(&operation.replace("■ answer {n}", "■ answer {19}")),
        &application,
    );
    for invalid in [
        format!("pub function mark(x: u32): u32 := x\n\n{operation}"),
        format!("{data}\n\npub copy variant mark: first"),
    ] {
        refused_rs29(entry, &invalid, "C1", "is declared twice");
    }
}

#[test]
fn the_control_and_its_matching_outcome_keep_one_spelling_rs29() {
    let entry = "pub control sample() ■ answer {n: u32}
│ x := capture unit.signal(7)
│ forward unit.unpack(▾x)
╵";
    let library = "pub outcome signal: answer {n: u32}

pub control signal(n: u32) ■ signal
│ ■ answer {n}
╵

pub control unpack(inbox: outcome<signal>) ■ answer {n: u32}
│ Δ ▾inbox: answer {n}
│ ■ answer {n}
╵";
    done_and_accepted_rs29(entry, library);
    let renamed = library.replace("control signal(", "control different(");
    let caller = entry.replace("capture unit.signal(", "capture unit.different(");
    refused_rs29(&caller, &renamed, "C1", "has the type outcome");
    let changed = library.replace("■ signal\n│ ■ answer", "■ ready {n: u32}\n│ ■ ready");
    refused_rs29(entry, &changed, "C4", "would name two contracts");
}

#[test]
fn an_unused_trait_still_checks_the_arguments_of_each_type_rs31() {
    let entry = caller_rs29("");
    for declaration in ["struct sack<t> {v: t}", "variant sack<t>: one {v: t}"] {
        for signature in [
            "control peek(with: &self, ticket: &sack<item>) ■ ok",
            "control peek(with: &self) ■ ok {v: [sack<item>]}",
        ] {
            let library = format!(
                "trait watcher
│ {signature}
│ type item
╵

{declaration}

{}",
                library_rs29("│ ■ answer {7}")
            );
            done_and_accepted_rs29(&entry, &library);
            for (bad, message) in [
                ("sack", "is generic"),
                ("sack<item, u32>", "takes 1 types, and 2 are given"),
                ("sack<sack>", "is generic"),
                ("sack<missing<u32>>", "is no generic struct or variant"),
            ] {
                refused_rs29(&entry, &library.replace("sack<item>", bad), "U24", message);
            }
        }
    }
}

#[test]
fn the_trait_does_not_instantiate_its_open_types_rs31() {
    // The local name shadows the entry template. Asking for an
    // instance now would also ask the core to resolve `item`.
    let entry = caller_rs29("struct item<t> {v: t}");
    let library = format!(
        "struct sack<t> {{v: t}}

trait watcher
│ control peek(with: &self, ticket: &sack<item>) ■ ok {{v: item}}
│ type item
╵

{}",
        library_rs29("│ ■ answer {7}")
    );
    done_and_accepted_rs29(&entry, &library);
    refused_rs29(
        &entry,
        &library.replace("sack<item>", "sack<item, u32>"),
        "U24",
        "takes 1 types",
    );
}

#[test]
fn the_trait_check_keeps_type_arguments_inside_data_declarations_rs30() {
    let entry = caller_rs29("");
    for declaration in [
        "struct bag {value: envelope<u32>}",
        "variant bag: empty │ full {value: envelope<u32>}",
        "struct bag {value: box<envelope<u32>>}",
        "struct bag {other: envelope<bool>, value: envelope<u32>}",
    ] {
        for (use_bag, message) in [
            (
                "trait watcher
│ control peek(with: &self, ticket: &bag) ■ good
╵",
                "the parameter `ticket`",
            ),
            (
                "trait watcher
│ control peek(with: &self) ■ good
╵

implement watcher for bag
│ control peek(with: &self) ■ good
│ │ ■ good
│ ╵
╵",
                "is implemented for",
            ),
        ] {
            let library = format!(
                "struct envelope<t> {{item: t}}\n\n{declaration}\n\n{use_bag}\n\n{}",
                library_rs29("│ ■ answer {7}")
            );
            done_and_accepted_rs29(&entry, &library);
            for (ty, clause) in [("cell", "W16"), ("future", "W17"), ("promise", "W17")] {
                let bad = library.replace("envelope<u32>", &format!("envelope<{ty}<u32>>"));
                refused_rs29(&entry, &bad, clause, message);
            }
        }
    }
}

#[test]
fn the_trait_check_reads_each_field_in_its_own_scope_rs29() {
    for (ty, clause) in [("cell", "W16"), ("future", "W17"), ("promise", "W17")] {
        let data = format!("struct bag {{v: {ty}<u32>}}");
        let entry = caller_rs29(&data);
        for (decl, arg) in [
            ("struct sack<bag> {v: bag}", "sack<u32>"),
            ("variant sack<bag>: item {v: bag}", "sack<u32>"),
        ] {
            let library = format!(
                "{decl}

trait watcher
│ control peek(with: &self, ticket: &{arg}) ■ good
╵

{}",
                library_rs29("│ ■ answer {7}")
            );
            done_and_accepted_rs29(&entry, &library);
        }

        let local = format!(
            "trait watcher
│ type bag
│ control peek(with: &self, ticket: &bag) ■ good {{k: bag}}
╵

{}",
            library_rs29("│ ■ answer {7}")
        );
        done_and_accepted_rs29(&entry, &local);
        let indirect = format!(
            "{data}\n\nstruct wrapper {{v: bag}}\n\n{}",
            local.replace("ticket: &bag", "ticket: &wrapper")
        );
        refused_rs29(&entry, &indirect, clause, "the parameter `ticket`");

        let group = format!(
            "{data}\n\noutcome seen: good {{k: bag}}\n\n{}",
            local.replace("■ good {k: bag}", "■ seen")
        );
        refused_rs29(&entry, &group, clause, "the payload field `k`");
    }
}

#[test]
fn the_trait_check_follows_only_arguments_stored_in_fields_rs30() {
    let entry = caller_rs29("");
    for (definition, used) in [
        ("struct pair<a, b> {v: b}", "right"),
        (
            "struct pair<a, b> {v: tag<b, a>}\n\nstruct tag<x, y> {v: x}",
            "right",
        ),
        ("variant pair<a, b>: empty │ one {v: b}", "right"),
        (
            "struct pair<a, b> {children: [side<b, a>]}\n\nstruct side<x, y> {v: x, more: [pair<y, x>]}",
            "right",
        ),
        ("struct pair<a, b> {v: b, children: [pair<b, a>]}", "both"),
        ("struct pair<a, b> {v: u32}", "neither"),
    ] {
        for signature in [
            "trait watcher
│ control peek(with: &self, ticket: &pair<left, right>) ■ ok
╵",
            "outcome seen: ok {v: pair<left, right>}

trait watcher
│ control peek(with: &self) ■ seen
╵",
        ] {
            let library = format!(
                "{definition}\n\n{signature}\n\n{}",
                library_rs29("│ ■ answer {7}")
            );
            let plain = library.replace("left", "u32").replace("right", "u32");
            done_and_accepted_rs29(&entry, &plain);
            for (ty, clause) in [("cell", "W16"), ("future", "W17"), ("promise", "W17")] {
                for (slot, other) in [("left", "right"), ("right", "left")] {
                    let source = library
                        .replace(slot, &format!("{ty}<u32>"))
                        .replace(other, "u32");
                    if used == "both" || used == slot {
                        refused_rs29(&entry, &source, clause, "of the control `peek`");
                    } else {
                        done_and_accepted_rs29(&entry, &source);
                    }
                }
            }
        }
    }
}

#[test]
fn the_trait_reads_an_outcomes_fields_through_a_capture_rs30() {
    let entry = caller_rs29("");
    for declaration in [
        "outcome seen: zero {k: [elem]} │ other",
        "control seen() ■ zero {k: [elem]} │ other\n│ ■ other\n╵",
        "outcome seen: zero {k: [outcome<seen>]} │ other {v: elem}",
        "struct seen {v: elem}\n\noutcome seen: zero {k: seen}",
        "struct sack<t> {v:t}\n\noutcome seen: zero {k: sack<elem>}",
        "control reply() ■ named {v: elem} │ absent\n│ ■ absent\n╵\n\nstruct wrapper {v: outcome<reply>}\n\noutcome seen: zero {k: wrapper}",
    ] {
        for (signature, message) in [
            (
                "control peek(with: &self, ticket: &outcome<seen>) ■ ok",
                "the parameter `ticket`",
            ),
            (
                "control peek(with: &self) ■ ok {v: outcome<seen>}",
                "the payload field `v`",
            ),
        ] {
            let library = format!(
                "{declaration}\n\ntrait watcher\n│ {signature}\n╵\n\n{}",
                library_rs29("│ ■ answer {7}")
            );
            done_and_accepted_rs29(&entry, &library.replace("elem", "u32"));
            for (ty, clause) in [("cell", "W16"), ("future", "W17"), ("promise", "W17")] {
                let bad = library.replace("elem", &format!("{ty}<u32>"));
                refused_rs29(&entry, &bad, clause, message);
            }
        }
    }
}

#[test]
fn an_inferred_result_is_checked_once_the_contract_is_known_rs30() {
    let entry = caller_rs29("");
    let signature = "trait watcher
│ control peek(with: &self, ticket: &outcome<seen>) ■ good
╵";
    let library = format!(
        "{signature}

control seen() ■ auto
│ forward source()
╵

control source() ■ auto
│ a: [u32] := []
│ ■ zero {{a}}
╵

{}",
        library_rs29("│ ■ answer {7}")
    );
    done_and_accepted_rs29(&entry, &library);
    let unknown = library.replace("outcome<seen>", "outcome<unknown>");
    refused_rs29(
        &entry,
        &unknown,
        "C1",
        "is not a declared outcome or control",
    );
    for (ty, clause) in [("cell", "W16"), ("future", "W17"), ("promise", "W17")] {
        let mut bad = library.replace("[u32]", &format!("[{ty}<u32>]"));
        if ty == "promise" {
            bad = bad.replace("zero {a}", "zero {▾a}");
        }
        refused_rs29(&entry, &bad, clause, "the parameter `ticket`");
        // An outcome of that name with another contract is refused (RS64).
        let pair = format!("{bad}\n\noutcome seen: success");
        refused_rs29(&entry, &pair, "C4", "would name two contracts");
        let actual = format!("outcome seen: ok {{k: {ty}<u32>}}\n\n{library}");
        refused_rs29(&entry, &actual, clause, "the parameter `ticket`");
    }
}

#[test]
fn a_capture_is_checked_on_both_sides_of_an_implementation_rs30() {
    let entry = caller_rs29("");
    for (field, item, message) in [
        ("outcome<seen>", "u32", "is implemented for"),
        ("u32", "outcome<seen>", "the associated type `item`"),
    ] {
        let library = format!(
            "outcome seen: zero {{v: elem}}

struct eye {{v: {field}}}

trait watcher
│ type item
│ control peek(with: &self) ■ good
╵

implement watcher for eye
│ type item := {item}
│ control peek(with: &self) ■ good
│ │ ■ good
│ ╵
╵

{}",
            library_rs29("│ ■ answer {7}")
        );
        done_and_accepted_rs29(&entry, &library.replace("elem", "u32"));
        for (ty, clause) in [("cell", "W16"), ("future", "W17"), ("promise", "W17")] {
            let bad = library.replace("elem", &format!("{ty}<u32>"));
            refused_rs29(&entry, &bad, clause, message);
        }
    }
}

#[test]
fn the_types_of_unused_traits_must_be_declared_rs31() {
    let entry = caller_rs29("");
    for signature in [
        "control peek(with: &self, ticket: &tag<present>) ■ ok",
        "control peek(with: &self) ■ ok {v: [present]}",
    ] {
        for definition in [
            "copy struct present {n: u32}",
            "copy variant present: one",
            "extern resource present",
        ] {
            let library = format!(
                "struct tag<t> {{v: u32}}

trait watcher
│ {signature}
╵

{definition}

{}",
                library_rs29("│ ■ answer {7}")
            );
            done_and_accepted_rs29(&entry, &library);
            refused_rs29(
                &entry,
                &library.replace(definition, ""),
                "C1",
                "is not a declared type",
            );
            let local = library
                .replace(definition, "")
                .replace("trait watcher", "trait watcher\n│ type present");
            done_and_accepted_rs29(&entry, &local);
        }
    }
}

#[test]
fn a_trait_checks_groups_captures_and_task_sets_at_their_use_rs31() {
    let entry = caller_rs29("");
    // The argument of tag need not reach any field to need a name.
    let library = format!(
        "struct tag<t> {{v: u32}}

trait watcher
│ control peek(with: &self, ticket: &tag<outcome<seen>>) ■ …batch
╵

outcome batch: yes

control seen() ■ ok
│ ■ ok
╵

{}",
        library_rs29("│ ■ answer {7}")
    );
    done_and_accepted_rs29(&entry, &library);
    done_and_accepted_rs29(&entry, &library.replace("outcome<seen>", "outcome<batch>"));
    for (before, after, clause, message) in [
        (
            "outcome<seen>",
            "outcome<missing>",
            "C1",
            "is not a declared outcome or control",
        ),
        (
            "outcome<seen>",
            "tasks<seen>",
            "W11",
            "only allowed as the type of a mutable local",
        ),
        ("…batch", "…missing", "G2", "is not a declared outcome"),
        ("…batch", "…seen", "G2", "is not a declared outcome"),
    ] {
        refused_rs29(&entry, &library.replace(before, after), clause, message);
    }
}

#[test]
fn the_core_cannot_see_a_duplicate_that_is_generic_rs32() {
    let entry = "pub control sample() ■ answer {n: u32}\n│ ■ answer {7}\n╵";
    let data = [
        "pub struct mark<t> {v:t}",
        "pub variant mark<t>: one {v:t}",
        "pub copy struct mark {value: u32}",
        "pub copy variant mark: first",
    ];
    let calls = [
        "pub function mark<t>(x:&t): u32 := 7",
        "pub control mark<t>(x:&t) ■ answer {n:u32}\n│ ■ answer {7}\n╵",
        "pub control mark(x:u32) ■ answer {n:u32}\n│ ■ answer {x}\n╵",
        "pub function mark(x:u32): u32 := x",
    ];
    for first in data.into_iter().chain(calls) {
        for second in data.into_iter().chain(calls) {
            let library = format!("{first}\n\n{second}");
            if data.contains(&first) == data.contains(&second) {
                refused_rs29(entry, &library, "C1", "is declared twice");
            } else {
                done_and_accepted_rs29(entry, &library);
            }
        }
    }
}

#[test]
fn a_later_template_must_not_erase_a_faulty_body_rs32() {
    let entry = "pub control sample() ■ answer {n: u32}
│ x := 5
│ ■ answer {unit.mark(x)}
╵";
    let valid = "pub function mark<t>(x:&t): u32 := 7";
    let invalid = valid.replace(":= 7", ":= false");
    done_and_accepted_rs29(entry, valid);
    refused_rs29(entry, &invalid, "C1", "a bool stands where u32 is expected");
    for pair in [
        format!("{invalid}\n\n{valid}"),
        format!("{valid}\n\n{invalid}"),
    ] {
        refused_rs29(entry, &pair, "C1", "is declared twice");
    }
}

#[test]
fn a_trait_cannot_capture_a_control_that_lends_a_result_rs31() {
    let entry = caller_rs29("");
    for signature in [
        "control peek(with: &self, ticket: &outcome<present>) ■ good",
        "control peek(with: &self, ticket: &tag<outcome<present>>) ■ good",
        "control peek(with: &self) ■ good {x: [outcome<present>]}",
    ] {
        let library = format!(
            "struct tag<t> {{v: u32}}

trait watcher
│ {signature}
╵

{}",
            library_rs29("│ ■ answer {7}")
        );
        let plain = "control present(n: u32) ■ yes {v: u32}\n│ ■ yes {n}\n╵";
        done_and_accepted_rs29(&entry, &format!("{library}\n\n{plain}"));
        for declaration in [
            "control present(n: &u32) ■ yes {v: &u32 ∈ n}\n│ ■ yes {n}\n╵",
            "control present(n: &~u32) ■ yes {v: &~u32 ∈ n}\n│ ■ yes {~n}\n╵",
            "view struct window<t> {a: &t}\n\ncontrol present(n: &u32) ■ yes {v: window<u32> ∈ n}\n│ ■ yes {window {n}}\n╵",
            "control present(n: &u32) ■ yes {v:u32} │ other {v: &u32 ∈ n}\n│ ■ yes {8}\n╵",
        ] {
            let bad = format!("{library}\n\n{declaration}");
            refused_rs29(&entry, &bad, "T6", "holds a borrow or a view");
            // An outcome of that name cannot stand in for the control's
            // contract, which lends (RS64).
            let pair = format!("{bad}\n\noutcome present: yes {{v: u32}}");
            refused_rs29(&entry, &pair, "C4", "would name two contracts");
        }
    }
}

#[test]
fn a_captured_associated_type_has_to_exist_without_uses_rs31() {
    let entry = caller_rs29("");
    let library = format!(
        "struct eye {{x: u32}}

struct tag<t> {{v: u32}}

trait watcher
│ type bag
│ control peek(with: &self) ■ good
╵

implement watcher for eye
│ type bag := tag<outcome<present>>
│ control peek(with: &self) ■ good
│ │ ■ good
│ ╵
╵

{}",
        library_rs29("│ ■ answer {7}")
    );
    for ty in ["outcome<present>", "tag<outcome<present>>"] {
        let base = library.replace("tag<outcome<present>>", ty);
        let valid = format!("{base}\n\ncontrol present(n: u32) ■ yes {{v: u32}}\n│ ■ yes {{n}}\n╵");
        done_and_accepted_rs29(&entry, &valid);
        let bad =
            format!("{base}\n\ncontrol present(n: &u32) ■ yes {{v: &u32 ∈ n}}\n│ ■ yes {{n}}\n╵");
        refused_rs29(&entry, &bad, "T6", "holds a borrow or a view");
        refused_rs29(&entry, &base, "C1", "is not a declared outcome or control");
    }
}

fn mixed_names_rs32(data: &str, callable: &str, data_type: &str, build: &str, call: &str) {
    for library in [
        format!("{data}\n\n{callable}"),
        format!("{callable}\n\n{data}"),
    ] {
        let entry = format!(
            "pub control sample() ■ answer {{n: u32}}
│ x := 5
│ y: unit.{data_type} := unit.{build}
│ {call}
╵"
        );
        done_and_accepted_rs29(&entry, &library);
        let wrong = entry.replace("{x}", "{false}");
        assert_ne!(entry, wrong);
        refused_rs29(
            &wrong,
            &library,
            "C1",
            "a bool stands where u32 is expected",
        );
    }
}

#[test]
fn a_constructor_and_a_call_are_separate_uses_of_a_name_rs32() {
    for (data, op, ty) in [
        (
            "pub struct mark<t> {v:t}",
            "pub function mark(x: &u32): u32 := 7",
            "mark<u32>",
        ),
        (
            "pub struct mark {v:u32}",
            "pub function mark<t>(x: &t): u32 := 7",
            "mark",
        ),
    ] {
        mixed_names_rs32(data, op, ty, "mark {x}", "■ answer {unit.mark(y.v)}");
    }
}

#[test]
fn a_variant_and_a_control_are_separate_uses_of_a_name_rs32() {
    for (data, op, ty) in [
        (
            "pub variant mark<t>: one {v:t} │ empty",
            "pub control mark(x: &u32) ■ answer {n:u32}",
            "mark<u32>",
        ),
        (
            "pub variant mark: one {v:u32} │ empty",
            "pub control mark<t>(x: &t) ■ answer {n:u32}",
            "mark",
        ),
    ] {
        let operation = format!("{op}\n│ ■ answer {{7}}\n╵");
        mixed_names_rs32(data, &operation, ty, "mark.one {x}", "forward unit.mark(x)");
        let library = format!("{data}\n\n{operation}");
        let entry = format!(
            "pub control sample() ■ answer {{n:u32}}
│ x := 5
│ y: unit.{ty} := unit.mark.empty
│ forward unit.mark(x)
╵"
        );
        done_and_accepted_rs29(&entry, &library);
    }
}

#[test]
fn the_same_arguments_can_name_two_instances_rs32() {
    mixed_names_rs32(
        "pub struct mark<t> {v:t}",
        "pub function mark<t>(x: &t): u32 := 7",
        "mark<u32>",
        "mark {x}",
        "■ answer {unit.mark(y.v)}",
    );
    let variant = "pub variant mark<t>: one {v:t} │ empty";
    let operation = "pub control mark<t>(x: &t) ■ answer {n:u32}\n│ ■ answer {7}\n╵";
    mixed_names_rs32(
        variant,
        operation,
        "mark<u32>",
        "mark.one {x}",
        "forward unit.mark(x)",
    );
    let entry = "pub control sample() ■ answer {n:u32}
│ x: u32 := 5
│ y: unit.mark<u32> := unit.mark.empty
│ forward unit.mark(x)
╵";
    for library in [
        format!("{variant}\n\n{operation}"),
        format!("{operation}\n\n{variant}"),
    ] {
        done_and_accepted_rs29(entry, &library);
        let files = module_pair_rs29(entry, &library, "");
        let elab =
            surface::elaborate_with_files("entry.rails", &mut read_from_send(&files)).unwrap();
        let program = elab.resolve().unwrap();
        assert!(
            program
                .variants
                .iter()
                .any(|v| v.name == "unit__mark_variant⟨u32⟩")
        );
        assert!(program.controls.iter().any(|c| c.name == "unit__mark⟨u32⟩"));
        let bad = library.replace("■ answer {7}", "■ answer {false}");
        refused_rs29(entry, &bad, "C1", "a bool stands where u32 is expected");
    }
}

#[test]
fn a_data_instance_keeps_its_arguments_when_a_call_has_its_name_rs32() {
    let entry = "pub control sample() ■ answer {n:u32}
│ x: u32 := 5
│ a := unit.mark(x)
│ y: unit.mark<u32> := unit.mark {a}
│ ■ answer {unit.read(y)}
╵";
    let data = "pub struct mark<t> {v:t}";
    let function = "pub function mark<t>(x: &t): u32 := 7";
    for declarations in [
        format!("{data}\n\n{function}"),
        format!("{function}\n\n{data}"),
    ] {
        let library = format!("{declarations}\n\npub function read<t>(x: &mark<t>): u32 := 7");
        done_and_accepted_rs29(entry, &library);
        let bad = library.replace("read<t>", "read<t, other>");
        refused_rs29(
            entry,
            &bad,
            "U20",
            "is not given by the types of its arguments",
        );
    }
    // The limit counts declarations, even when two closed
    // names are alike. Of these 256 instances two are abstract,
    // 252 hold different records and two use u32.
    let mut pins = String::new();
    for i in 0..252 {
        pins.push_str(&format!(
            "struct pin{i} {{n:u32}}\nstruct keep{i} {{v: unit.mark<pin{i}>}}\n\n"
        ));
    }
    let library = format!("{data}\n\n{function}");
    let sample = "pub control sample() ■ answer {n:u32}
│ x: u32 := 5
│ y: unit.mark<u32> := unit.mark {x}
│ ■ answer {unit.mark(y.v)}
╵";
    done_and_accepted_rs29(&format!("{pins}{sample}"), &library);
    pins.push_str("struct extra {slot: unit.mark<u64>}\n");
    refused_rs29(
        &format!("{pins}{sample}"),
        &library,
        "U24",
        "more than 256 instances",
    );
}

fn associated_self_rs33(data: &str, target: &str, given: &str, actual: &str) -> String {
    format!(
        "trait watcher
│ type bag
│ control peek(with: &self, ticket: &bag) ■ good
╵

struct tag<t> {{v:t}}

{data}

implement watcher for {target}
│ type bag := {given}
│ control peek(with: &self, ticket: &{actual}) ■ good
│ │ ■ good
│ ╵
╵

{}",
        library_rs29("│ ■ answer {7}")
    )
}

#[test]
fn self_names_the_target_in_an_associated_type_rs33() {
    let entry = caller_rs29("");
    for (definition, target) in [
        ("struct eye {x:u32}", "eye"),
        ("struct eye<t> {x:t}", "eye<u32>"),
        ("variant eye: vacant │ got {x:u32}", "eye"),
        ("", "u32"),
    ] {
        for given in ["self", "[self]", "tag<self>", "tag<[self]>", "u32 ⇀ self"] {
            let use_type = |name: &str| associated_self_rs33(definition, target, given, name);
            done_and_accepted_rs29(&entry, &use_type("bag"));
            done_and_accepted_rs29(&entry, &use_type(&given.replace("self", target)));
            refused_rs29(
                &entry,
                &use_type("bool"),
                "U25",
                "the parameters of `peek` have the types",
            );
        }
    }
}

#[test]
fn self_inside_a_box_still_obeys_the_borrow_rule_rs33() {
    let entry = caller_rs29("");
    for ty in ["eye", "self"] {
        let good = format!("[box<{ty}>]");
        let bad = format!("box<{ty}>");
        let use_type = |name: &str| associated_self_rs33("struct eye {x:u32}", "eye", name, "bag");
        done_and_accepted_rs29(&entry, &use_type(&good));
        refused_rs29(
            &entry,
            &use_type(&bad),
            "W13",
            "a borrow may not refer to a box",
        );
    }
}

fn assigned_rs33(first: &str, second: &str) -> String {
    format!(
        "trait watcher
│ type bag
│ type seed
│ control peek(with: &self) ■ good
╵

struct eye {{n:u32}}

struct tag<t> {{v:u32}}

implement watcher for eye
│ type bag := {first}
│ type seed := {second}
│ control peek(with: &self) ■ good
│ │ ■ good
│ ╵
╵

{}",
        library_rs29("│ ■ answer {7}")
    )
}

#[test]
fn an_associated_name_is_local_even_when_the_caller_has_that_type_rs33() {
    for declaration in ["", "struct bag {n:u32}\n\nstruct seed {n:u32}"] {
        let entry = caller_rs29(declaration);
        done_and_accepted_rs29(&entry, &assigned_rs33("u32", "[bag]"));
        for ty in ["bag", "[bag]", "u32 ⇀ bag", "tag<bag>"] {
            let library = assigned_rs33(ty, "u32");
            refused_rs29(
                &entry,
                &library,
                "U25",
                "the associated type `bag` depends on itself",
            );
        }
    }
}

#[test]
fn cycles_are_refused_even_when_no_control_names_the_type_rs33() {
    let entry = caller_rs29("");
    for good in [
        assigned_rs33("seed ⇀ seed", "u32"),
        assigned_rs33("u32", "bag ⇀ bag"),
    ] {
        done_and_accepted_rs29(&entry, &good);
    }
    for bad in [
        assigned_rs33("u32", "seed"),
        assigned_rs33("seed", "bag"),
        assigned_rs33("[seed]", "box<bag>"),
        assigned_rs33("tag<seed>", "bag"),
    ] {
        refused_rs29(&entry, &bad, "U25", "depends on itself");
        let mut lines = bad.lines().collect::<Vec<_>>();
        let pos = lines
            .iter()
            .position(|line| line.starts_with("│ type bag :="))
            .unwrap();
        lines.swap(pos, pos + 1);
        refused_rs29(&entry, &lines.join("\n"), "U25", "depends on itself");
    }
}

#[test]
fn an_associated_name_means_the_same_in_either_order_rs33() {
    for local in ["", "struct seed {n:u32}\n\nstruct bag {n:u32}"] {
        let entry = caller_rs29(local);
        for (given, actual) in [
            ("[seed]", "[eye]"),
            ("tag<seed>", "tag<eye>"),
            ("u32 ⇀ seed", "u32 ⇀ eye"),
        ] {
            let library = assigned_rs33(given, "self");
            let lines = format!("│ type bag := {given}\n│ type seed := self");
            let other = library.replace(
                &lines,
                &format!("│ type seed := self\n│ type bag := {given}"),
            );
            assert_ne!(library, other);
            for source in [library, other] {
                let template = source.replacen("with: &self", "with: &self, ticket: &bag", 1);
                let use_type = |name: &str| {
                    template.replace("with: &self)", &format!("with: &self, ticket: &{name})"))
                };
                done_and_accepted_rs29(&entry, &use_type(actual));
                done_and_accepted_rs29(&entry, &use_type("bag"));
                refused_rs29(
                    &entry,
                    &use_type("bool"),
                    "U25",
                    "the parameters of `peek` have the types",
                );
            }
        }
    }
}

fn own_rs33(declarations: &str, bag: &str, seed: &str, row: &str) -> String {
    format!(
        "trait watcher
│ type bag
│ type seed
│ control peek(with: &self, row: &bag, rest: &seed) ■ good {{n:u32}}
╵

struct eye {{n:u32}}

{declarations}

implement watcher for eye
│ type bag := {bag}
│ type seed := {seed}
│ control peek(with: &self, row: &bag, rest: &seed) ■ good {{n:u32}}
│ │ ■ good {{7}}
│ ╵
╵

control ask<p: watcher>(by: &p, row: &p.bag, rest: &p.seed) ■ answer {{n:u32}}
│ Δ by.peek(row, rest)
│ └ good {{n}} → ■ answer {{n}}
╵

pub control bound() ■ answer {{n:u32}}
│ by := eye {{3}}
{row}
│ forward ask(by, row, rest)
╵
"
    )
}

// The same program as the only file, and as a library whose
// caller has another type of each of its names.
fn own_name_rs33(library: &str) {
    let alone = library.replace("pub control bound", "pub control sample");
    done_and_accepted_rs29(&alone, "pub struct spare {x:u32}");
    for caller in ["", "struct bag {other:bool}\n\nstruct seed {other:bool}"] {
        done_and_accepted_rs29(&caller_rs29(caller), library);
    }
}

#[test]
fn an_associated_type_is_given_by_the_files_type_of_its_name_rs33() {
    let data = "struct bag {n:u32}\n\nstruct tag<t> {v:u32}";
    let one = "│ row := bag {7}";
    for (bag, row) in [
        ("bag", one),
        ("[bag]", "│ row: [bag] := [bag {7}]"),
        ("tag<bag>", "│ row: tag<bag> := tag {7}"),
        ("u32 ⇀ bag", "│ row: u32 ⇀ bag := ∅"),
    ] {
        // A name beside it is still the type given, in either order.
        for (seed, rest) in [
            ("u32", "│ rest: u32 := 1"),
            ("[bag]", "│ rest: [REST] := []"),
        ] {
            let rest = rest.replace("REST", bag);
            let library = own_rs33(data, bag, seed, &format!("{row}\n{rest}"));
            own_name_rs33(&library);
            let given = format!("│ type bag := {bag}\n│ type seed := {seed}\n");
            let swapped = format!("│ type seed := {seed}\n│ type bag := {bag}\n");
            assert!(library.contains(&given));
            own_name_rs33(&library.replace(&given, &swapped));
        }
    }
    // The body reads the field, so the type is the one of this file.
    let read = own_rs33(data, "bag", "u32", &format!("{one}\n│ rest: u32 := 1"))
        .replace("■ good {7}", "other := bag {row.n}\n│ │ ■ good {other.n}");
    own_name_rs33(&read);
    own_name_rs33(&own_rs33(
        "variant bag: vacant │ one {n:u32}",
        "bag",
        "u32",
        "│ row: bag := bag.vacant\n│ rest: u32 := 1",
    ));
    // Every file can name a resource, whichever declares it.
    let tag = "struct tag<t> {v:u32}";
    let host = "extern resource bag";
    let rows = "│ row: tag<bag> := tag {7}\n│ rest: u32 := 1";
    let declared = own_rs33(&format!("{host}\n\n{tag}"), "tag<bag>", "u32", rows);
    done_and_accepted_rs29(&caller_rs29(""), &declared);
    let named = own_rs33(tag, "tag<bag>", "u32", rows);
    done_and_accepted_rs29(&caller_rs29(host), &named);
}

#[test]
fn an_associated_type_given_by_its_own_name_keeps_the_rules_of_that_type_rs33() {
    let entry = caller_rs29("struct bag {n:u32}");
    let row = "│ row: u32 := 7\n│ rest: u32 := 1";
    for (declarations, bag, seed, clause, part) in [
        (
            "",
            "bag",
            "u32",
            "U25",
            "the associated type `bag` depends on itself",
        ),
        (
            "",
            "[bag]",
            "u32",
            "U25",
            "the associated type `bag` depends on itself",
        ),
        (
            "outcome bag: one {n:u32} │ two",
            "bag",
            "u32",
            "U25",
            "depends on itself",
        ),
        // Through another associated type it is a cycle even here.
        (
            "struct bag {n:u32}",
            "seed",
            "bag",
            "U25",
            "depends on itself",
        ),
        (
            "struct bag {n:u32}",
            "[bag]",
            "tag<seed>",
            "U25",
            "`seed` depends on itself",
        ),
        (
            "struct bag<t> {n:t}",
            "bag",
            "u32",
            "U24",
            "is generic, and a type names it with its types",
        ),
        (
            "view struct bag {n:&u32}",
            "bag",
            "u32",
            "W6",
            "is a borrow or view",
        ),
        ("struct bag {n:cell<u32>}", "bag", "u32", "W16", "cell"),
    ] {
        let library = own_rs33(
            &format!("{declarations}\n\nstruct tag<t> {{v:u32}}"),
            bag,
            seed,
            row,
        );
        refused_rs29(&entry, &library, clause, part);
    }
    // A type that callers can see names only what they can see.
    let shown = own_rs33(
        "struct bag {n:u32}",
        "bag",
        "u32",
        "│ row := bag {7}\n│ rest: u32 := 1",
    )
    .replace("trait watcher", "pub trait watcher")
    .replace("struct eye", "pub struct eye");
    refused_rs29(&entry, &shown, "U25", "names `bag`, which is not `pub`");
    done_and_accepted_rs29(&entry, &shown.replace("struct bag", "pub struct bag"));
}

#[test]
fn an_iterator_gives_the_files_type_item_as_its_item_rs33() {
    let library = "struct item {n:u32}

view struct cursor {rows:&[item], at:usize}

implement iterator for cursor
│ type item := item
│ control next(it: &~cursor) ■ found {value: &item ∈ it.*} │ finished
│ │ ? it.at ≥ len(it.rows) → ■ finished
│ │ value: &item := it.rows[it.at]
│ │ it.at ← it.at + 1
│ │ ■ found {value}
│ ╵
╵

control scan<p: iterator>(source: p) ■ answer {n:u32}
│ ∀ x ∈ source
│ ║ ■ answer {7}
│ ■ answer {0}
╵

pub control bound() ■ answer {n:u32}
│ rows := [item {5}]
│ forward scan(cursor {rows, 0})
╵
";
    own_name_rs33(library);
    refused_rs29(
        &caller_rs29("struct item {n:u32}"),
        &library
            .replace("struct item", "struct entry")
            .replace("[item", "[entry"),
        "U25",
        "the associated type `item` depends on itself",
    );
}

fn chain_rs33(definitions: &[(String, String)], extra: &str) -> String {
    let names = definitions
        .iter()
        .map(|(name, _)| format!("│ type {name}\n"))
        .collect::<String>();
    let given = definitions
        .iter()
        .rev()
        .map(|(name, value)| format!("│ type {name} := {value}\n"))
        .collect::<String>();
    let mut source = assigned_rs33("u32", "u32");
    source = source.replace("│ type bag\n│ type seed\n", &names);
    source = source.replace("│ type bag := u32\n│ type seed := u32\n", &given);
    format!("{extra}\n\n{source}")
}

#[test]
fn expanding_an_associated_type_has_a_depth_and_size_budget_rs33() {
    let entry = caller_rs29("");
    let mut defs = vec![("v0".to_string(), "u32".to_string())];
    for i in 1..=64 {
        defs.push((format!("v{i}"), format!("v{}", i - 1)));
    }
    done_and_accepted_rs29(&entry, &chain_rs33(&defs, ""));
    defs.push(("past".to_string(), "v64".to_string()));
    refused_rs29(&entry, &chain_rs33(&defs, ""), "U25", "more than 64 levels");

    // In the core box⟨[bool]⟩ takes 15 bytes. Each level
    // doubles its argument and adds 17 for unit__duo⟨, ⟩.
    // After nine levels adding 17 gives exactly 16,384.
    let mut tree = vec![("v0".to_string(), "box<[bool]>".to_string())];
    for i in 1..=9 {
        let prev = i - 1;
        tree.push((format!("v{i}"), format!("duo<v{prev},v{prev}>")));
    }
    let size = |name: &str| {
        let mut values = tree.clone();
        values.push(("result".to_string(), format!("{name}<v9>")));
        chain_rs33(
            &values,
            &format!("struct duo<a,b> {{n:u32}}\n\nstruct {name}<a> {{v:u32}}"),
        )
    };
    done_and_accepted_rs29(&entry, &size("group"));
    refused_rs29(&entry, &size("groups"), "U25", "more than 16384 bytes");
}

#[test]
fn the_printed_core_keeps_a_field_of_a_local_value_rs34() {
    for data in [
        "variant mark<t>: vacant │ one {n:t}",
        "struct mark<t> {v:t}",
    ] {
        let entry = format!(
            "{data}

struct row {{vacant:u32}}

pub control sample() ■ answer {{n:u32}}
│ mark := row {{7}}
│ value := mark.vacant
│ ■ answer {{value}}
╵"
        );
        let dependency = "pub struct spare {x:u32}";
        done_and_accepted_rs29(&entry, dependency);
        refused_rs29(
            &entry.replace("mark.vacant", "mark.missing"),
            dependency,
            "C1",
            "struct `row` has no field `missing`",
        );
    }
}

#[test]
fn the_constructor_and_a_parameter_keep_different_names_in_the_core_rs34() {
    let entry = "variant mark<t>: vacant │ one {n:t}

struct row {vacant:u32}

control read(mark: &row) ■ answer {n:u32}
│ ■ answer {mark.vacant}
╵

pub control sample() ■ answer {n:u32}
│ tag: mark<u32> := mark.vacant
│ x := row {7}
│ forward read(x)
╵";
    let library = "pub struct spare {x:u32}";
    done_and_accepted_rs29(entry, library);
    let files = module_pair_rs29(entry, library, "");
    let elab = surface::elaborate_with_files("entry.rails", &mut read_from_send(&files)).unwrap();
    let core = elab.closed_program().unwrap().print();
    assert!(core.contains("mark⟨u32⟩.vacant"), "{core}");
    assert!(core.contains("mark.vacant"), "{core}");
    refused_rs29(
        &entry.replacen("mark.vacant", "mark.missing", 1),
        library,
        "C1",
        "struct `row` has no field `missing`",
    );
}

#[test]
fn the_caller_supplies_the_operation_even_beside_a_generic_control_rs35() {
    let dependency = "pub struct spare {x:u32}";
    for call in [
        "value := f(n)\n│ ■ answer {value}",
        "Δ f(n): answer {value}\n│ ■ answer {value}",
        "forward f(n)",
    ] {
        let source = format!(
            "control f<t>(x: t) ■ answer {{n:t}}
│ ■ answer {{x}}
╵

control indirect(f: (u32) ■ answer {{n:u32}}) ■ answer {{n:u32}}
│ n := 19
│ {call}
╵

control seven(x: u32) ■ answer {{n:u32}}
│ ■ answer {{7}}
╵

pub control sample() ■ answer {{n:u32}}
│ forward indirect(seven)
╵"
        );
        done_and_accepted_rs29(&source, dependency);
        done_and_accepted_rs29(&source.replace("f(n)", "f(19)"), dependency);
        refused_rs29(
            &source.replace("f(n)", "f(true)"),
            dependency,
            "C1",
            "a bool stands where u32 is expected",
        );
        let captured = source.replace(call, "result := capture f(n)\n│ ■ answer {7}");
        refused_rs29(&captured, dependency, "W14", "decided and not captured");
    }
}

#[test]
fn the_printer_keeps_a_function_supplied_by_the_caller_rs35() {
    let dependency = "pub struct spare {x:u32}";
    for declaration in [
        "function f<t>(x: &t):u32 := 19",
        "control f<t>(x: &t) ■ answer {n:u32}\n│ ■ answer {19}\n╵",
    ] {
        let source = format!(
            "{declaration}

control indirect(f: u32 → u32) ■ answer {{n:u32}}
│ n := 7
│ value := f(n)
│ ■ answer {{value}}
╵

pub control sample() ■ answer {{n:u32}}
│ forward indirect(x ↦ x)
╵"
        );
        done_and_accepted_rs29(&source, dependency);
        let print = module_pair_rs29(&source, dependency, "");
        let elab =
            surface::elaborate_with_files("entry.rails", &mut read_from_send(&print)).unwrap();
        let core = elab.closed_program().unwrap().print();
        assert!(core.contains("f(n)"), "{core}");
        refused_rs29(
            &source.replace("f(n)", "f(true)"),
            dependency,
            "C1",
            "a bool stands where u32 is expected",
        );
    }
}

fn next_set_rs34(declaration: &str) -> String {
    let body = "async control voice(x:u32) ■ done {v: u32}
│ ■ done {x}
╵

async control chorus() ■ answer {n:u32}
│ ~pool: tasks<voice> := tasks()
│ spawn voice(7) into pool
│ ~total: u32 := 0
│ ↻ drain
│ ║ Δ await next pool: done {v} → total ← total +% v │ empty → □
│ ║ ↑ drain
│ ■ answer {total}
╵

pub control sample() ■ answer {n:u32}
│ forward run chorus()
╵";
    format!("{declaration}\n\n{body}")
}

#[test]
fn await_next_names_a_task_set_even_beside_a_template_rs34() {
    let extra = "pub struct spare {x:u32}";
    for declaration in [
        "function pool<t>(x: &t):u32 := 19",
        "control pool<t>(x:t) ■ answer {n:t}\n│ ■ answer {x}\n╵",
    ] {
        let source = next_set_rs34(declaration);
        done_and_accepted_rs29(&source, extra);
        let twice = source.replace(
            "spawn voice(7) into pool",
            "spawn voice(3) into pool\n│ spawn voice(4) into pool",
        );
        done_and_accepted_rs29(&twice, extra);
        for bad in ["total", "ghost"] {
            refused_rs29(
                &source.replace("next pool", &format!("next {bad}")),
                extra,
                "U19",
                "is not a task set",
            );
        }
    }
}

#[test]
fn a_task_set_and_a_call_are_separate_uses_in_the_core_rs34() {
    let extra = "pub struct spare {x:u32}";
    let source = next_set_rs34("function pool<t>(x: &t):u32 := 19").replace(
        "│ forward run chorus()",
        "│ n: u32 := 7\n│ extra := pool(n)\n│ ? extra ≠ 19 → ■ answer {99}\n│ forward run chorus()",
    );
    done_and_accepted_rs29(&source, extra);
    let files = module_pair_rs29(&source, extra, "");
    let elab = surface::elaborate_with_files("entry.rails", &mut read_from_send(&files)).unwrap();
    let core = elab.closed_program().unwrap().print();
    assert!(core.contains("pool⟨u32⟩(n)"), "{core}");
    assert!(core.contains("await next(pool)"), "{core}");
    refused_rs29(
        &source.replace("next pool", "next ghost"),
        extra,
        "U19",
        "is not a task set",
    );
}

#[test]
fn the_type_name_is_checked_before_import_or_instantiation_rs37() {
    let entry = "pub control sample() ■ answer {n:u32}\n│ ■ answer {7}\n╵";
    let extra = "pub struct spare {x:u32}";
    for template in [
        "pub struct T {n:u32}",
        "pub variant T: piece {n:u32}",
        "pub view struct T {n:&u32}",
        "pub struct T<a> {n:a}",
        "pub variant T<a>: piece {n:a}",
        "pub view struct T<a> {n:&a}",
    ] {
        let good = template.replace('T', "number");
        done_and_accepted_rs29(entry, &good);
        done_and_accepted_rs29(&format!("{good}\n\n{entry}"), extra);
        let bad = template.replace('T', "u32");
        refused_rs29(entry, &bad, "C1", "type `u32` is declared twice");
        refused_rs29(
            &format!("{bad}\n\n{entry}"),
            extra,
            "C1",
            "type `u32` is declared twice",
        );
    }

    let use_type = "pub control sample() ■ answer {n:u32}
│ value: unit.number<u32> := unit.number {7}
│ ■ answer {value.n}
╵";
    let data = "pub struct number<t> {n:t}";
    done_and_accepted_rs29(use_type, data);
    refused_rs29(
        &use_type.replace("number", "u32"),
        &data.replace("number", "u32"),
        "C1",
        "declared twice",
    );
}

#[test]
fn the_type_namespace_includes_associated_types_but_not_operations_rs37() {
    let entry = "pub control sample() ■ answer {n:u32}\n│ ■ answer {7}\n╵";
    let member = "trait source\n│ type T\n│ control read(value:&self) ■ done\n╵";
    done_and_accepted_rs29(entry, &member.replace('T', "number"));
    for name in [
        "bool", "string", "u8", "u16", "u32", "u64", "i8", "i16", "i32", "i64", "usize", "f32",
        "f64",
    ] {
        refused_rs29(
            entry,
            &member.replace('T', name),
            "G11",
            "cannot be an associated type",
        );
        refused_rs29(
            entry,
            &format!("struct {name} {{n:u32}}"),
            "C1",
            "declared twice",
        );
        let control = format!("pub control {name}(x:u32) ■ good {{n:u32}}\n│ ■ good {{x}}\n╵");
        done_and_accepted_rs29(entry, &control);
        let function = format!("pub function {name}(x:u32):u32 := x");
        done_and_accepted_rs29(entry, &function);
    }
}

#[test]
fn the_variant_decision_and_the_control_take_different_paths_rs36() {
    let extra = "pub struct spare {x:u32}";
    let source = "pub variant route: one {v: u32} │ empty

pub control route(x: &route) ■ one {v: u32} │ empty
│ ■ empty
╵

struct route_variant {x:u32}

pub struct wrap<t> {v:t}

pub control accept(x: &wrap<route>, table: &u32 ⇀ route) ■ ok
│ ■ ok
╵

pub control sample() ■ answer {n:u32}
│ n: u32 := 7
│ event: route := route.one {n}
│ Δ route(event)
│ ├ one {unused} → ■ answer {98}
│ └ empty
│ Δ event
│ ├ one {v} → ■ answer {v}
│ └ empty → ■ answer {19}
╵";
    done_and_accepted_rs29(source, extra);
    refused_rs29(
        &source.replace("one {n}", "one {false}"),
        extra,
        "C1",
        "a bool stands where u32 is expected",
    );
    let files = module_pair_rs29(source, extra, "");
    let elab = surface::elaborate_with_files("entry.rails", &mut read_from_send(&files)).unwrap();
    let core = elab.closed_program().unwrap().print();
    assert!(core.contains("Δ route(&event)"), "{core}");
    assert!(core.contains("Δ route_variant_2(&event)"), "{core}");
    let program = elab.resolve().unwrap();
    let header = villanelle_v2::codegen::emit_c_header(&program, 64);
    for text in [
        "vn2_call_route(const struct vn2_variant_route * x",
        "#define VN2_ROUTE_EMPTY 1",
        "vn2_struct_wrap_27e8_route_27e9_",
        "vn2_map_u32_route_entry_at(",
    ] {
        assert!(header.contains(text), "{text} missing in {header}");
    }
    assert!(!header.contains("vn2_variant_route_variant_2"));
}

#[test]
fn the_order_of_a_variant_and_a_control_does_not_change_dispatch_rs36() {
    let variant = "pub variant route<t>: one {v: t} │ empty";
    let operation = "pub control route<t>(x: &route<t>) ■ one {v: t} │ empty
│ ■ empty
╵";
    let entry = "pub control sample() ■ answer {n:u32}
│ n: u32 := 7
│ event: unit.route<u32> := unit.route.one {n}
│ Δ unit.route(event)
│ ├ one {unused} → ■ answer {98}
│ └ empty
│ Δ event
│ ├ one {v} → ■ answer {v}
│ └ empty → ■ answer {19}
╵";
    for library in [
        format!("{variant}\n\n{operation}"),
        format!("{operation}\n\n{variant}"),
    ] {
        done_and_accepted_rs29(entry, &library);
        let two = library.replace(") ■", ", n:u32) ■");
        done_and_accepted_rs29(
            &entry.replace("unit.route(event)", "unit.route(event, n)"),
            &two,
        );
        let duplicate = format!("{library}\n\npub struct route {{n:u32}}");
        refused_rs29(entry, &duplicate, "C1", "is declared twice");
        let private = library.replace("pub control", "control");
        refused_rs29(entry, &private, "U22", "is not `pub`");
    }
}

#[test]
fn the_parameter_and_the_decision_on_a_variant_are_separate_rs36() {
    let extra = "pub struct unused {v:u32}";
    for source in [
        "pub variant route: one {v:u32} │ empty

pub control call(x:&route) ■ one {v:u32} │ empty
│ ■ empty
╵

control pick(route: (&route) ■ one {v:u32} │ empty) ■ answer {n:u32}
│ n: u32 := 7
│ event: route := route.one {n}
│ Δ route(event)
│ ├ one {unused} → ■ answer {98}
│ └ empty
│ Δ event
│ ├ one {v} → ■ answer {v}
│ └ empty → ■ answer {19}
╵

pub control sample() ■ answer {n:u32}
│ forward pick(call)
╵",
        "pub variant route: one {v:u32} │ empty

pub function call(x:&route):u32 := 19

control pick(route: (&route) → u32) ■ answer {n:u32}
│ n: u32 := 7
│ event: route := route.one {n}
│ ? route(event) ≠ 19 → ■ answer {98}
│ Δ event
│ ├ one {v} → ■ answer {v}
│ └ empty → ■ answer {19}
╵

pub control sample() ■ answer {n:u32}
│ forward pick(call)
╵",
    ] {
        done_and_accepted_rs29(source, extra);
        refused_rs29(
            &source.replace(".one {n}", ".one {false}"),
            extra,
            "C1",
            "a bool stands where u32 is expected",
        );
    }
}

#[test]
fn a_variant_cannot_take_a_method_call_rs36() {
    let extra = "pub struct unused {v:u32}";
    for (name, action) in [
        ("push", "q.push(7)\n│ ? len(q) ≠ 1 → ■ answer {98}"),
        ("pop", "Δ q.pop(): item {got} → ■ answer {98} │ empty"),
        (
            "take",
            "Δ q.take(): item {got, tail} → ■ answer {98} │ empty",
        ),
        (
            "swap",
            "Δ q.swap(9, 9): swapped → ■ answer {98} │ out_of_bounds",
        ),
        (
            "checked_add",
            "x: u32 := 7\n│ Δ x.checked_add(0): sum {got} │ overflow → ■ answer {98}",
        ),
        (
            "append",
            "values: [u32] := [7]\n│ q.append(values)\n│ ? len(q) ≠ 1 → ■ answer {98}",
        ),
    ] {
        let source = format!(
            "pub variant {name}: one {{v: u32}} │ empty

pub control sample() ■ answer {{n:u32}}
│ ~q: [u32] := []
│ {action}
│ n: u32 := 7
│ event: {name} := {name}.one {{n}}
│ Δ event
│ ├ one {{v}} → ■ answer {{v}}
│ └ empty → ■ answer {{19}}
╵"
        );
        done_and_accepted_rs29(&source, extra);
        refused_rs29(
            &source.replace(".one {n}", ".one {false}"),
            extra,
            "C1",
            "a bool stands where u32 is expected",
        );
    }
}

#[test]
fn the_method_and_the_callable_parameter_both_keep_their_meaning_rs36() {
    let extra = "pub struct unused {v:u32}";
    let source = "control indirect(push: (u32) ■ answer {n:u32}) ■ answer {n:u32}
│ ~q: [u32] := []
│ q.push(7)
│ ? len(q) ≠ 1 → ■ answer {98}
│ forward through(push)
╵

control through(push: (u32) ■ answer {n:u32}) ■ answer {n:u32}
│ n := 19
│ forward push(n)
╵

control echo(x:u32) ■ answer {n:u32}
│ ■ answer {7}
╵

pub control sample() ■ answer {n:u32}
│ forward indirect(echo)
╵";
    done_and_accepted_rs29(source, extra);
    refused_rs29(
        &source.replace("through(push)", "through(7)"),
        extra,
        "W14",
        "the operand for a parameter",
    );
    refused_rs29(
        &source
            .replace("indirect(push:", "indirect(push:u32, push:")
            .replace("indirect(echo)", "indirect(7, echo)"),
        extra,
        "W4",
        "is named twice",
    );

    let named = "control indirect(push: (u32) ■ answer {n:u32}) ■ answer {n:u32}
│ ~q: [u32] := []
│ q.push(7)
│ ? len(q) ≠ 1 → ■ answer {98}
│ n := 19
│ Δ push(n)
│ └ answer {value}
╞═ push.answer: ■ answer {value}
╵

control echo(x:u32) ■ answer {n:u32}
│ ■ answer {7}
╵

pub control sample() ■ answer {n:u32}
│ forward indirect(echo)
╵";
    done_and_accepted_rs29(named, extra);
    refused_rs29(
        &named.replace("push.answer", "other.answer"),
        extra,
        "U3",
        "no site",
    );

    // A parameter local to the lambda may have the same spelling.
    let nested = "control invoke(g:u32 → u32) ■ result {number:u32}
│ ■ result {g(7)}
╵

control indirect(push: (u32) ■ answer {n:u32}) ■ answer {n:u32}
│ ~q: [u32] := []
│ q.push(7)
│ ? len(q) ≠ 1 → ■ answer {98}
│ b := invoke(push ↦ push)
│ ? b ≠ 7 → ■ answer {99}
│ n := 19
│ value := push(n)
│ ■ answer {value}
╵

control echo(x:u32) ■ answer {n:u32}
│ ■ answer {7}
╵

pub control sample() ■ answer {n:u32}
│ forward indirect(echo)
╵";
    done_and_accepted_rs29(nested, extra);
    refused_rs29(
        &nested.replace("push(n)", "push(true)"),
        extra,
        "C1",
        "a bool stands where u32 is expected",
    );
}

#[test]
fn a_method_also_works_beside_a_parameter_of_function_type_rs36() {
    let extra = "pub struct unused {v:u32}";
    let source = "control indirect(pop: u32 → u32) ■ answer {n:u32}
│ ~q: [u32] := []
│ Δ q.pop(): item {got} → ■ answer {98} │ empty
│ ? len(q) ≠ 0 → ■ answer {98}
│ n := 7
│ value := pop(n)
│ ■ answer {value}
╵

control echo(x:u32) ■ answer {n:u32}
│ ■ answer {x}
╵

pub control sample() ■ answer {n:u32}
│ forward indirect(x ↦ x)
╵";
    done_and_accepted_rs29(source, extra);
    refused_rs29(
        &source.replace("pop(n)", "pop(true)"),
        extra,
        "C1",
        "a bool stands where u32 is expected",
    );

    let decision = "control indirect(checked_add: (u32) ■ answer {n:u32}) ■ answer {n:u32}
│ ~q: [u32] := []
│ base: u32 := 7
│ Δ base.checked_add(0): sum {got} │ overflow → ■ answer {98}
│ ? len(q) ≠ 0 → ■ answer {98}
│ n := 19
│ Δ checked_add(n): answer {value}
│ ■ answer {value}
╵

control echo(x:u32) ■ answer {n:u32}
│ ■ answer {7}
╵

pub control sample() ■ answer {n:u32}
│ forward indirect(echo)
╵";
    done_and_accepted_rs29(decision, extra);
    refused_rs29(
        &decision.replace("checked_add(n)", "checked_add(true)"),
        extra,
        "C1",
        "a bool stands where u32 is expected",
    );
}

#[test]
fn the_type_of_a_captured_result_names_the_contract_explicitly_rs38() {
    let extra = "pub struct spare {x:u32}";
    let caller = "pub control sample() ■ answer {n: u32}
│ x := capture unit.signal(7)
│ forward unit.unpack(▾x)
╵";
    for library in [
        "pub outcome signal: answer {n: u32}

pub control signal(n: u32) ■ signal
│ ■ answer {n}
╵

pub control unpack(inbox: outcome<signal>) ■ answer {n: u32}
│ Δ ▾inbox: answer {n}
│ ■ answer {n}
╵",
        "pub control signal(n: u32) ■ answer {n:u32}
│ ■ answer {n}
╵

pub control unpack(inbox: outcome<signal>) ■ answer {n: u32}
│ Δ ▾inbox: answer {n}
│ ■ answer {n}
╵",
    ] {
        done_and_accepted_rs29(caller, library);
        let one = format!("{library}\n\n{}", caller.replace("unit.", ""));
        done_and_accepted_rs29(&one, extra);
        refused_rs29(
            caller,
            &library.replace("outcome<signal>", "signal"),
            "C1",
            "Write `outcome<signal>`",
        );
        refused_rs29(
            &one.replace("outcome<signal>", "signal"),
            extra,
            "C1",
            "Write `outcome<signal>`",
        );

        let entry = format!(
            "{}\n\n{}",
            library.split("\n\npub control unpack").next().unwrap(),
            "pub control sample() ■ answer {n:u32}\n│ ■ answer {7}\n╵"
        );
        refused_rs29(
            &entry
                .replace("pub outcome signal", "outcome signal")
                .replace("pub control signal", "control signal"),
            "pub struct packet {inbox: signal}",
            "C1",
            "is not a declared type",
        );
        let positive = format!("pub struct packet {{inbox: outcome<signal>}}\n\n{entry}");
        done_and_accepted_rs29(&positive, extra);
        let core = surface::elaborate(&positive).unwrap().print();
        let bare = core.replace("outcome⟨signal⟩", "signal");
        assert_ne!(core, bare);
        let result = script::check(&format!("{bare}\n//! reject C1\n"));
        assert!(result.failures.is_empty(), "{bare}: {:?}", result.failures);
        assert_eq!(result.rejected.as_deref(), Some("C1"));
    }
}

#[test]
fn data_of_the_same_name_keeps_its_own_move_rule_rs38() {
    for (library, entry) in [
        (
            "pub outcome signal: answer {n:u32}

pub copy struct signal {n:u32}

pub control show(pair: signal) ■ answer {n:u32}
│ ■ answer {pair.n}
╵",
            "pub control sample() ■ answer {n:u32}
│ pair := unit.signal {7}
│ forward unit.show(pair)
╵",
        ),
        (
            "pub outcome signal: answer {n:u32}

pub variant signal: number {n:u32} │ other

pub control show(pair: signal) ■ answer {n:u32}
│ Δ pair
│ ├ number {v} → ■ answer {v}
│ └ other → ■ answer {99}
╵",
            "pub control sample() ■ answer {n:u32}
│ n:u32 := 7
│ pair := unit.signal.number {n}
│ forward unit.show(pair)
╵",
        ),
    ] {
        done_and_accepted_rs29(entry, library);
        refused_rs29(
            &entry.replace("show(pair)", "show(▾pair)"),
            library,
            "U11",
            "only written when moving",
        );
        let extra = "pub struct spare {x:u32}";
        let one = format!("{library}\n\n{}", entry.replace("unit.", ""));
        done_and_accepted_rs29(&one, extra);
        refused_rs29(
            &one.replace("show(pair)", "show(▾pair)"),
            extra,
            "U11",
            "only written when moving",
        );
    }
}

#[test]
fn an_argument_still_names_a_type_when_no_field_uses_it_rs38() {
    let entry = "pub control sample() ■ answer {n:u32}\n│ ■ answer {7}\n╵";
    let blank = "pub struct spare {x:u32}";
    for template in [
        "pub struct tag<t> {v:u32}",
        "pub variant tag<t>: none │ yes {v:u32}",
    ] {
        let library = format!(
            "pub struct row {{n:u32}}\n\n{template}\n\npub struct packet {{field:tag<row>}}"
        );
        for ty in [
            "row",
            "box<row>",
            "[row]",
            "row ⇀ u32",
            "u32 ⇀ row",
            "cell<row>",
            "tag<row>",
            "promise<row>",
            "future<row>",
        ] {
            let code = library.replace("field:tag<row>", &format!("field:tag<{ty}>"));
            let missing = code.replace("struct row", "struct other");
            done_and_accepted_rs29(entry, &code);
            refused_rs29(entry, &missing, "C1", "is not a declared type");
            done_and_accepted_rs29(&format!("{code}\n\n{entry}"), blank);
            refused_rs29(
                &format!("{missing}\n\n{entry}"),
                blank,
                "C1",
                "is not a declared type",
            );
        }
    }
}

#[test]
fn an_unused_argument_cannot_take_a_type_from_the_callers_contract_rs38() {
    let entry = "outcome signal: answer {n:u32}\n\npub control sample() ■ answer {n:u32}\n│ ■ answer {7}\n╵";
    let library = "pub struct tag<t> {v:u32}\n\npub struct packet {field:tag<signal>}";
    refused_rs29(entry, library, "C1", "is not a declared type");
    let explicit = library.replace("<signal>", "<outcome<signal>>");
    for record in [
        "pub outcome signal: answer {n:u32}",
        "pub control signal(n:u32) ■ answer {n:u32}\n│ ■ answer {n}\n╵",
    ] {
        let good = format!("{record}\n\n{explicit}");
        done_and_accepted_rs29(entry, &good);
        refused_rs29(
            entry,
            &good.replace("outcome<signal>", "outcome<missing>"),
            "C1",
            "is not a declared outcome or control",
        );
    }
    let use_parameter = "pub struct tag<t> {v:u32}\n\npub struct spare<signal> {v:tag<signal>}\n\npub struct packet {field:spare<u32>}";
    done_and_accepted_rs29(entry, use_parameter);
    let qualified = entry.replace(
        "outcome signal: answer {n:u32}",
        "struct packet {field:unit.tag<unit.signal>}",
    );
    let other = "pub struct tag<t> {v:u32}\n\npub struct signal {n:u32}";
    done_and_accepted_rs29(&qualified, other);
    refused_rs29(
        &qualified,
        &other.replace("pub struct signal", "struct signal"),
        "U22",
        "is not `pub`",
    );
}

fn separate_function_rs40(name: &str, body: &str) {
    let library = format!("pub control bound() ■ answer {{n:u32}}\n{body}\n╵");
    let function = format!("function {name}(n:u32):u32 := 99");
    let start = "pub control sample() ■ answer {n:u32}";
    let own = format!("│ supplied: u32 := {name}(7)\n│ ? supplied ≠ 99 → ■ answer {{97}}");
    let entry = format!("{function}\n\n{start}\n{own}\n│ forward unit.bound()\n╵");
    done_and_accepted_rs29(&entry, &library);
    refused_rs29(
        &entry.replace(&format!("{name}(7)"), &format!("{name}(false)")),
        &library,
        "C1",
        "a bool stands where u32 is expected",
    );
    let call = own.replace(&format!("{name}(7)"), &format!("unit.{name}(7)"));
    let other = format!("{start}\n{call}\n{body}\n╵");
    done_and_accepted_rs29(&other, &format!("pub {function}"));
    refused_rs29(&other, &function, "U22", "is not `pub`");
}

#[test]
fn a_numeric_conversion_does_not_call_the_entry_function_rs40() {
    for name in [
        "i8", "i16", "i32", "i64", "u8", "u16", "u32", "u64", "usize", "f32", "f64",
    ] {
        let literal = if name.starts_with('f') { "7.0" } else { "7" };
        let body = format!(
            "│ value := {name}(7)\n│ ? value ≠ {literal} → ■ answer {{98}}\n│ ■ answer {{7}}"
        );
        separate_function_rs40(name, &body);
    }
}

#[test]
fn a_text_or_cell_expression_looks_in_its_own_file_rs40() {
    for (name, body) in [
        ("cell", "│ cx := cell(u32(7))\n│ ■ answer {contents(cx)}"),
        (
            "contents",
            "│ cx := cell(u32(7))\n│ ■ answer {contents(cx)}",
        ),
        (
            "open",
            "│ cx := cell(u32(7))\n│ x: &~u32 := ~open(cx)\n│ ■ answer {x}",
        ),
        (
            "bytes",
            "│ s: string := \"abc\"\n│ view_bytes: &[u8] := bytes(s)\n│ ? len(view_bytes) ≠ 3 → ■ answer {98}\n│ ■ answer {7}",
        ),
        (
            "trim",
            "│ value := trim(\"  x  \")\n│ ? value ≠ \"x\" → ■ answer {98}\n│ ■ answer {7}",
        ),
        (
            "is_scalar_boundary",
            "│ ? is_scalar_boundary(\"fox\", 0) → ■ answer {7}\n│ ■ answer {98}",
        ),
    ] {
        separate_function_rs40(name, body);
    }
}

/// A control `bytes` hides the bare view in its own file and in
/// no other. With `&` the view is meant in every file.
#[test]
fn a_control_named_bytes_hides_the_bare_view_in_its_own_file_rs40() {
    let total = "control total(xs: &[u8]) ■ sum {n: usize}\n│ ■ sum {len(xs)}\n╵";
    let control = "control bytes(s: &string) ■ made {v: [u8]}\n│ ■ made {[1, 2, 3, 4, 5]}\n╵";
    let caller = "pub control sample() ■ answer {n: u32}\n│ forward unit.bound()\n╵";
    let library = |declared: &str, argument: &str| {
        format!(
            "{total}\n\n{declared}\n\npub control bound() ■ answer {{n: u32}}\n\
             │ s: string := \"abc\"\n│ Δ total({argument}): sum {{n}}\n\
             │ ? n ≠ 3 → ■ answer {{98}}\n│ ■ answer {{7}}\n╵\n"
        )
    };
    let refusal = "stand only in a byte view `&bytes(p)`";
    for entry in [caller.to_string(), format!("{control}\n\n{caller}")] {
        for argument in ["bytes(s)", "&bytes(s)"] {
            done_and_accepted_rs29(&entry, &library("", argument));
        }
        done_and_accepted_rs29(&entry, &library(control, "&bytes(s)"));
        refused_rs29(&entry, &library(control, "bytes(s)"), "C1", refusal);
    }
    // A host control has its name in every file.
    let host = "extern control bytes(n: u32) ■ made";
    let entry = format!("{host}\n\n{caller}");
    done_and_accepted_rs29(&entry, &library("", "&bytes(s)"));
    refused_rs29(&entry, &library("", "bytes(s)"), "C1", refusal);
}

#[test]
fn the_entry_control_cannot_take_a_library_binding_or_decision_rs40() {
    for (library, entry) in [
        (
            "pub control bound() ■ answer {n:u32}
│ cx := cell(u32(7))
│ ■ answer {contents(cx)}
╵",
            "pub control cell(n:u32) ■ value {v:cell<u32>}
│ ■ value {cell(u32(99))}
╵

pub control sample() ■ answer {n:u32}
│ n:u32 := 7
│ current := cell(n)
│ ? contents(current) ≠ 99 → ■ answer {98}
│ forward unit.bound()
╵",
        ),
        (
            "pub control bound() ■ answer {n:u32}
│ cx := cell(u32(7))
│ result := contents(cx)
│ ■ answer {result}
╵",
            "pub control contents(n:cell<u32>) ■ good {v:u32}
│ ■ good {99}
╵

pub control sample() ■ answer {n:u32}
│ forward unit.bound()
╵",
        ),
        (
            "pub control bound() ■ answer {n:u32}
│ f:f64 := 1.0
│ Δ total_order(f, f): before → ■ answer {98} │ equal → ■ answer {7} │ after → ■ answer {99}
╵",
            "pub control total_order(x:f64, y:f64) ■ before │ equal │ after
│ ■ after
╵

pub control sample() ■ answer {n:u32}
│ forward unit.bound()
╵",
        ),
    ] {
        done_and_accepted_rs29(entry, library);
        let private = library.replace("pub control bound", "control bound");
        refused_rs29(entry, &private, "U22", "is not `pub`");
    }
}

#[test]
fn a_control_and_the_outcome_it_captures_keep_the_c_names_rs40() {
    let source = "pub outcome cell: chosen {v:u32}

pub control cell(n:u32) ■ cell
│ ■ chosen {99}
╵

pub control read(data:outcome<cell>) ■ chosen {v:u32}
│ Δ ▾data: chosen {k}
│ ■ chosen {k}
╵

pub control sample() ■ answer {n:u32}
│ n:u32 := 7
│ note := capture cell(n)
│ v := read(▾note)
│ ? v ≠ 99 → ■ answer {98}
│ forward unit.bound()
╵";
    let library = "pub control bound() ■ answer {n:u32}
│ cx := cell(u32(7))
│ ■ answer {contents(cx)}
╵";
    done_and_accepted_rs29(source, library);
    refused_rs29(
        &source.replace("capture cell(n)", "capture cell(false)"),
        library,
        "C1",
        "a bool stands where u32 is expected",
    );
    let files = module_pair_rs29(source, library, "");
    let elab = surface::elaborate_with_files("entry.rails", &mut read_from_send(&files)).unwrap();
    let core = elab.closed_program().unwrap().print();
    assert!(core.contains("capture entry__cell("), "{core}");
    let program = elab.resolve().unwrap();
    let header = villanelle_v2::codegen::emit_c_header(&program, 64);
    for text in [
        "vn2_call_cell(uint32_t n,",
        "#define VN2_CELL_CHOSEN 0",
        "vn2_call_read(const struct vn2_outcome_cell * data,",
    ] {
        assert!(header.contains(text), "{text} missing in {header}");
    }
    assert!(!header.contains("vn2_call_entry__cell"));
}

fn formatted_calls(entry: &str, library: &str) -> String {
    done_and_accepted_rs29(entry, library);
    let mut files = module_pair_rs29(entry, library, "//! run sample() => done answer {7}");
    let once = surface::format_with_files("entry.rails", &mut read_from_send(&files)).unwrap();
    files[0].1 = once.clone();
    let twice = surface::format_with_files("entry.rails", &mut read_from_send(&files)).unwrap();
    assert_eq!(once, twice);
    let report =
        script::check_surface_with_files("entry.rails", &files[0].1, &mut read_from_send(&files));
    assert!(report.failures.is_empty(), "{once}: {:?}", report.failures);
    assert_eq!((report.runs, report.compared), (1, 1));
    let elaborated =
        surface::elaborate_with_files("entry.rails", &mut read_from_send(&files)).unwrap();
    let program = elaborated.resolve().unwrap();
    let checked = villanelle_v2::check::check(&program).unwrap();
    checked.revalidate().unwrap();
    once
}

#[test]
fn the_text_method_and_a_local_function_survive_formatting_rs41() {
    let source = r#"function trim(t:&string):string := "theirs"

pub control sample() ■ answer {n:u32}
│ s := "  a  "
│ named := trim(s)
│ method := s.trim()
│ ? named ≠ "theirs" → ■ answer {98}
│ ? method ≠ "a" → ■ answer {99}
│ ■ answer {7}
╵"#;
    let library = "pub struct spare {x:u32}";
    let written = formatted_calls(source, library);
    assert!(written.contains("named := trim(s)"), "{written}");
    assert!(written.contains("method := s.trim()"), "{written}");
    refused_rs29(
        &source.replace("s.trim()", "false.trim()"),
        library,
        "C1",
        "string",
    );
    let other = r#"pub control sample() ■ answer {n:u32}
│ s := "  a  "
│ value := unit.trim()
│ ? value ≠ "theirs" → ■ answer {99}
│ ■ answer {7}
╵"#;
    for public in [
        r#"pub function trim():string := "theirs""#,
        r#"pub control trim() ■ chosen {v:string}
│ ■ chosen {"theirs"}
╵"#,
    ] {
        let written = formatted_calls(other, public);
        assert!(written.contains("unit.trim()"), "{written}");
        refused_rs29(
            other,
            public.strip_prefix("pub ").unwrap(),
            "U22",
            "is not `pub`",
        );
    }
}

#[test]
fn a_parameter_hides_the_bare_spelling_only_in_its_control_rs41() {
    let entry = r#"control read(trim: &string → string) ■ got {v:string}
│ s := "  a  "
│ ? s.trim() ≠ "a" → ■ got {"wrong"}
│ ■ got {trim(s)}
╵

pub control sample() ■ answer {n:u32}
│ s := "  a  "
│ ? trim(s) ≠ "a" → ■ answer {98}
│ value := read(x ↦ "theirs")
│ ? value ≠ "theirs" → ■ answer {99}
│ ■ answer {7}
╵"#;
    let spare = "pub struct spare {x:u32}";
    let written = formatted_calls(entry, spare);
    assert_eq!(written.matches("s.trim()").count(), 2, "{written}");
    assert_eq!(written.matches("trim(s)").count(), 1, "{written}");
    refused_rs29(
        &entry.replace("s.trim()", "false.trim()"),
        spare,
        "C1",
        "string",
    );
    let control = r#"control probe(trim: (&string) ■ chosen {v:string}) ■ answer {n:u32}
│ s := "  a  "
│ value := s.trim()
│ ? value ≠ "a" → ■ answer {99}
│ ■ answer {7}
╵

control alternative(t:&string) ■ chosen {v:string}
│ ■ chosen {"ours"}
╵

pub control sample() ■ answer {n:u32}
│ forward probe(alternative)
╵"#;
    let written = formatted_calls(control, spare);
    assert!(written.contains("s.trim()"), "{written}");
}

#[test]
fn a_reader_in_a_function_can_receive_the_functions_own_parameter_rs43() {
    let extra = "pub struct spare {x:u32}";
    for entry in [
        r#"function read(x:&string):string := x.trim()

function relay(s:&string):string := read(s)

pub control sample() ■ answer {n:u32}
│ s := "  a  "
│ value := relay(s)
│ ? value ≠ "a" → ■ answer {99}
│ ■ answer {7}
╵"#,
        r#"function read(x:&u32):u32 := x

function relay(s:u32):u32 := read(s)

pub control sample() ■ answer {n:u32}
│ s:u32 := 7
│ value := relay(s)
│ ? value ≠ 7 → ■ answer {99}
│ ■ answer {7}
╵"#,
        r#"struct row {text:string,n:u32}

function read(x:&string):string := x.trim()

function relay(s:&row):string := read(s.text)

pub control sample() ■ answer {n:u32}
│ s := row {"  a  ",7}
│ value := relay(s)
│ ? value ≠ "a" → ■ answer {99}
│ ■ answer {7}
╵"#,
        r#"function read(x:&u32):u32 := x

function relay(s:&[u32]) ⊢ len(s) > 0:u32 := read(s[0])

pub control sample() ■ answer {n:u32}
│ s:[u32] := [7,8]
│ value := relay(s)
│ ? value ≠ 7 → ■ answer {99}
│ ■ answer {7}
╵"#,
        r#"struct row {text:string,n:u32}

function read(x:&string):string := x.trim()

function relay(s:&[row]) ⊢ len(s) > 0:string := read(s[0].text)

pub control sample() ■ answer {n:u32}
│ s:[row] := [row {"  a  ",7}]
│ value := relay(s)
│ ? value ≠ "a" → ■ answer {99}
│ ■ answer {7}
╵"#,
    ] {
        done_and_accepted_rs29(entry, extra);
        let explicit = entry.replace(":= read(", ":= read(&");
        refused_rs29(&explicit, extra, "C1", "no borrow is written");
    }

    fn stuck_and_rejected(source: &str, state: &str, clause: &str) {
        let run = script::check_surface(source);
        assert!(run.failures.is_empty(), "{:?}", run.failures);
        assert_eq!(run.runs, 1);
        assert_eq!(
            run.stuck.iter().map(String::as_str).collect::<Vec<_>>(),
            [state]
        );
        let program = villanelle_v2::load_surface(source).unwrap();
        let err = check::check(&program).expect_err("unproved call accepted");
        assert_eq!(err.clause, clause, "{err}");
    }
    stuck_and_rejected(
        r#"function read(x:&u32):u32 := x

function relay(s:&[u32]):u32 := read(s[0])

pub control sample() ■ answer {n:u32}
│ s:[u32] := []
│ value := relay(s)
│ ? value ≠ 7 → ■ answer {99}
│ ■ answer {7}
╵

//! run sample() => stuck X7 E-Index
"#,
        "X7 E-Index",
        "P5",
    );
    stuck_and_rejected(
        r#"function read(x:&u32) ⊢ x > 0:u32 := x

function relay(s:u32):u32 := read(s)

pub control sample() ■ answer {n:u32}
│ s:u32 := 0
│ value := relay(s)
│ ? value ≠ 7 → ■ answer {99}
│ ■ answer {7}
╵

//! run sample() => stuck X7 E-Fn
"#,
        "X7 E-Fn",
        "P3",
    );
}

#[test]
fn a_reader_in_a_lambda_can_use_parameters_and_captures_rs43() {
    let extra = "pub struct spare {x:u32}";
    for entry in [
        r#"function read(x:&string):string := x.trim()

control forwarder(f:&string → string,s:&string) ■ got {v:string}
│ ■ got {f(s)}
╵

pub control sample() ■ answer {n:u32}
│ s := "  a  "
│ value := forwarder(t ↦ read(t),s)
│ ? value ≠ "a" → ■ answer {99}
│ ■ answer {7}
╵"#,
        r#"function read(x:&string):string := x.trim()

control forwarder(f:u32 → string) ■ got {v:string}
│ ■ got {f(0)}
╵

pub control sample() ■ answer {n:u32}
│ s := "  a  "
│ value := forwarder(t ↦ read(s))
│ ? value ≠ "a" → ■ answer {99}
│ ■ answer {7}
╵"#,
        r#"function read(x:&u32):u32 := x

control forwarder(f:u32 → u32,s:u32) ■ got {v:u32}
│ ■ got {f(s)}
╵

pub control sample() ■ answer {n:u32}
│ s:u32 := 7
│ value := forwarder(t ↦ read(t),s)
│ ? value ≠ 7 → ■ answer {99}
│ ■ answer {7}
╵"#,
        r#"struct row {text:string,n:u32}

function read(x:&u32):u32 := x

control forwarder(f:u32 → u32) ■ got {v:u32}
│ ■ got {f(0)}
╵

pub control sample() ■ answer {n:u32}
│ s := row {"  a  ",7}
│ value := forwarder(t ↦ read(s.n))
│ ? value ≠ 7 → ■ answer {99}
│ ■ answer {7}
╵"#,
    ] {
        done_and_accepted_rs29(entry, extra);
        let (prefix, call) = entry.split_once("↦ read(").unwrap();
        let (_, tail) = call.split_once(')').unwrap();
        let bad = format!("{prefix}↦ read(false){tail}");
        refused_rs29(&bad, extra, "C1", "is a place");
    }
}

#[test]
fn a_view_a_borrow_and_a_task_set_cannot_hide_in_an_unused_argument_rs39() {
    let entry = "pub control sample() ■ answer {n:u32}\n│ ■ answer {7}\n╵";
    let blank = "pub struct spare {x:u32}";
    let heads = "pub struct row {n:u32}

pub view struct partial {n:&u32}

pub view struct piece<t> {n:&t}

pub async control work() ■ ready
│ ■ ready
╵";
    for template in [
        "pub struct tag<t> {v:u32}",
        "pub struct tag<t> {v:t}",
        "pub variant tag<t>: none │ yes {v:u32}",
    ] {
        let good = format!("{heads}\n\n{template}\n\npub struct packet {{slot:tag<row>}}");
        done_and_accepted_rs29(entry, &good);
        done_and_accepted_rs29(&format!("{good}\n\n{entry}"), blank);
        for ty in [
            "&u32",
            "&~row",
            "partial",
            "piece<u32>",
            "[partial]",
            "u32 ⇀ piece<u32>",
            "box<partial>",
            "cell<partial>",
            "promise<partial>",
            "future<piece<u32>>",
            "tag<partial>",
            "tasks<work>",
            "[tasks<work>]",
            "tag<tasks<work>>",
        ] {
            let code = good.replace("slot:tag<row>", &format!("slot:tag<{ty}>"));
            let (clause, part) = if ty.contains("tasks") {
                ("W11", "only allowed as the type of a mutable local")
            } else {
                ("W6", "inside a type argument")
            };
            refused_rs29(entry, &code, clause, part);
            refused_rs29(&format!("{code}\n\n{entry}"), blank, clause, part);
        }
    }
    let lib = "pub view struct part {row:&u32}\n\npub struct tag<t> {v:u32}";
    let code = format!("struct key {{v:unit.tag<unit.part>}}\n\n{entry}");
    refused_rs29(&code, lib, "W6", "inside a type argument");
    done_and_accepted_rs29(&code.replace("unit.part", "u32"), lib);
    let shadow =
        format!("{lib}\n\nstruct read<part> {{k:tag<part>}}\n\nstruct packet {{m:read<u32>}}");
    done_and_accepted_rs29(entry, &shadow);
}

#[test]
fn a_walk_infers_its_view_and_only_its_item_can_be_stored_rs39() {
    let entry = caller_rs29("");
    let lib = "view struct cursor {values: &[u32], at: usize}

implement iterator for cursor
│ type item := u32
│ control next(it: &~cursor) ■ found {value: &u32 ∈ it.*} │ finished
│ │ ? it.at ≥ len(it.values) → ■ finished
│ │ value: &u32 := it.values[it.at]
│ │ it.at ← it.at + 1
│ │ ■ found {value}
│ ╵
╵

struct tag<t> {v:u32}

control scan<p: iterator>(source: p) ■ answer {n:u32}
│ ∀ x ∈ source
│ ║ ■ answer {7}
│ ■ answer {19}
╵

pub control bound() ■ answer {n:u32}
│ values: [u32] := [4,5]
│ c := cursor {&values, 0}
│ forward scan(c)
╵";
    done_and_accepted_rs29(&entry, lib);
    for decl in [
        "struct read<p: iterator> {mark:tag<p.item>}",
        "struct read<p: iterator> {mark:tag<u32>}",
    ] {
        let code = format!("{lib}\n\n{decl}");
        done_and_accepted_rs29(&entry, &code);
        for bad in ["p", "[p]"] {
            let wrong = code.replace(
                decl,
                &format!("struct read<p: iterator> {{mark:tag<{bad}>}}"),
            );
            refused_rs29(&entry, &wrong, "W6", "iterator state");
        }
    }
    let item = lib.replace("│ ∀", "│ phantom: tag<p.item> := tag {7}\n│ ∀");
    done_and_accepted_rs29(&entry, &item);
    refused_rs29(
        &entry,
        &item.replace("tag<p.item>", "tag<p>"),
        "W6",
        "iterator state",
    );
}

#[test]
fn an_implementation_needs_a_declared_receiver_even_without_methods_rs44() {
    let entry = caller_rs29("");
    let lib = "trait watcher
│ type bag
╵

struct row {id:u32}

struct tag<t> {v:u32}

async control work() ■ ready
│ ■ ready
╵

implement watcher for row
│ type bag := u32
╵

pub control bound() ■ answer {n:u32}
│ ■ answer {7}
╵";
    let receiver = |ty: &str| lib.replace("for row", &format!("for {ty}"));
    for ty in ["row", "u32", "tag<row>"] {
        done_and_accepted_rs29(&entry, &receiver(ty));
    }
    for ty in ["missing", "missing.item", "self", "bag"] {
        refused_rs29(&entry, &receiver(ty), "C1", "is not a declared type");
    }
    refused_rs29(
        &entry,
        &receiver("tasks<work>"),
        "W11",
        "only allowed as the type of a mutable local",
    );
}

#[test]
fn an_associated_name_is_checked_before_its_value_can_disappear_rs44() {
    let entry = caller_rs29("");
    let lib = "trait watcher
│ type bag
│ type peer
│ control peek(with: &self) ■ good
╵

struct row {id:u32}

struct tag<t> {v:u32}

async control work() ■ ready
│ ■ ready
╵

implement watcher for row
│ type bag := peer
│ type peer := u32
│ control peek(with: &self) ■ good
│ │ ■ good
│ ╵
╵

pub control bound() ■ answer {n:u32}
│ ■ answer {7}
╵";
    for code in [
        lib.to_owned(),
        lib.replace(
            "type bag := peer\n│ type peer := u32",
            "type peer := u32\n│ type bag := peer",
        ),
    ] {
        let value = |ty: &str| code.replace("peer := u32", &format!("peer := {ty}"));
        for ty in [
            "u32",
            "row",
            "self",
            "u32 ⇀ self",
            "tag<self>",
            "box<[row]>",
        ] {
            done_and_accepted_rs29(&entry, &value(ty));
        }
        for ty in [
            "missing",
            "[missing]",
            "box<missing>",
            "u32 ⇀ missing",
            "missing ⇀ u32",
            "missing.item",
        ] {
            refused_rs29(&entry, &value(ty), "C1", "is not a declared type");
        }
        refused_rs29(
            &entry,
            &value("[tasks<work>]"),
            "W11",
            "only allowed as the type of a mutable local",
        );
    }
}

#[test]
fn an_implementation_requires_owned_types_even_when_its_trait_has_no_method_rs45() {
    let entry = caller_rs29("");
    let lib = "trait stored
│ type item
│ type peer
╵

struct row {id:u32}

view struct lens {n:&u32}

view struct part<t> {v:&t}

implement stored for row
│ type item := peer
│ type peer := u32
╵

pub control bound() ■ answer {n:u32}
│ ■ answer {7}
╵";
    for ty in ["row", "u32", "box<row>", "[row]"] {
        done_and_accepted_rs29(&entry, &lib.replace("for row", &format!("for {ty}")));
        done_and_accepted_rs29(
            &entry,
            &lib.replace("peer := u32", &format!("peer := {ty}")),
        );
    }
    for ty in [
        "&u32",
        "&~row",
        "lens",
        "part<u32>",
        "[lens]",
        "box<part<u32>>",
        "lens ⇀ u32",
        "u32 ⇀ part<u32>",
    ] {
        for code in [
            lib.replace("for row", &format!("for {ty}")),
            lib.replace("peer := u32", &format!("peer := {ty}")),
        ] {
            refused_rs29(&entry, &code, "W6", "implementation needs an owned type");
        }
    }
    // A type of this trait can have the name of a view in its file.
    done_and_accepted_rs29(&entry, &lib.replace("lens", "item"));
}

#[test]
fn the_iterator_can_be_a_view_while_its_item_is_owned_rs45() {
    let entry = caller_rs29("");
    let lib = "view struct cursor<t> {values: &[t], at: usize}

implement iterator for cursor<u32>
│ type item := u32
│ control next(it: &~cursor<u32>) ■ found {value: &u32 ∈ it.*} │ finished
│ │ ? it.at ≥ len(it.values) → ■ finished
│ │ value: &u32 := it.values[it.at]
│ │ it.at ← it.at + 1
│ │ ■ found {value}
│ ╵
╵

struct tag<t> {v:u32}

control scan<p: iterator>(source: p) ■ answer {n:u32}
│ ∀ x ∈ source
│ ║ ■ answer {7}
│ ■ answer {19}
╵

pub control bound() ■ answer {n:u32}
│ values: [u32] := [4,5]
│ c: cursor<u32> := cursor {&values, 0}
│ forward scan(c)
╵";
    done_and_accepted_rs29(&entry, lib);
    for ty in ["self", "cursor<u32>", "&u32", "[cursor<u32>]"] {
        let wrong = lib.replace("type item := u32", &format!("type item := {ty}"));
        refused_rs29(&entry, &wrong, "W6", "implementation needs an owned type");
    }
}

fn concrete_rows_rs46(from: usize, to: usize, trait_name: &str) -> String {
    let mut defs = String::new();
    for i in from..to {
        defs.push_str(&format!("struct row{i} {{v:u32}}\n\nimplement {trait_name} for row{i}\n│ type item := u32\n╵\n\n"));
    }
    defs
}

#[test]
fn the_implementation_limit_counts_concrete_targets_but_not_abstract_witnesses_rs46() {
    let entry = caller_rs29("");
    let lib = format!(
        "pub trait key\n│ type item\n╵\n\n{}control unused<p: iterator>(source: p) ■ done\n│ ■ done\n╵\n\n{}",
        concrete_rows_rs46(0, 1024, "key"),
        library_rs29("│ ■ answer {7}")
    );
    done_and_accepted_rs29(&entry, &lib);
    let next = concrete_rows_rs46(1024, 1025, "key");
    refused_rs29(
        &entry,
        &format!("{lib}\n{next}"),
        "U25",
        "at most 1024 concrete trait implementations",
    );
}

#[test]
fn the_implementation_limit_is_shared_by_the_files_of_the_program_rs46() {
    let lib = format!(
        "pub trait key\n│ type item\n╵\n\n{}{}",
        concrete_rows_rs46(0, 512, "key"),
        library_rs29("│ ■ answer {7}")
    );
    let entry = caller_rs29(&concrete_rows_rs46(512, 1024, "unit.key"));
    done_and_accepted_rs29(&entry, &lib);
    let last = "trait extra\n│ type n\n╵\n\nimplement extra for row512\n│ type n := u32\n╵";
    refused_rs29(
        &format!("{entry}\n\n{last}"),
        &lib,
        "U25",
        "at most 1024 concrete trait implementations",
    );
}

// The result of the short call goes through one fresh binder. In the
// unqualified case calling the cell constructor would give 5 instead.
#[test]
fn the_assignment_calls_the_same_control_as_the_binding_rs42() {
    for name in ["choose", "cell"] {
        let control = format!(
            "pub control {name}(x:u32) ■ chosen {{k:cell<u32>}}
│ ■ chosen {{cell(x +% 2)}}
╵"
        );
        for callee in [name.to_owned(), format!("unit.{name}")] {
            for (prepare, place, finish) in [
                ("~current:cell<u32> := cell(u32(0))", "current", ""),
                (
                    "~row := holder {cell(u32(0))}",
                    "row.k",
                    "│ holder {current} := row\n",
                ),
            ] {
                let entry = format!(
                    "struct holder {{k:cell<u32>}}

pub control sample() ■ answer {{n:u32}}
│ _v0:u32 := 5
│ {prepare}
│ next := {callee}(_v0)
│ ? contents(next) ≠ 7 → ■ answer {{98}}
│ {place} ← {callee}(_v0)
{finish}│ ■ answer {{contents(current)}}
╵"
                );
                if callee == name {
                    done_and_accepted_rs29(
                        &format!("{control}\n\n{entry}"),
                        "pub struct item {x:u32}",
                    );
                } else {
                    done_and_accepted_rs29(&entry, &control);
                }
            }
        }
    }
}

#[test]
fn one_field_of_one_alternative_can_supply_an_indexed_place_rs42() {
    let entry = "struct row {items:[u32]}

pub control sample() ■ answer {n:u32}
│ ~r := row {[0, 3]}
│ r.items[0] ← unit.choose(r.items[1])
│ ■ answer {r.items[0]}
╵";
    let library = "pub control choose(x:u32) ■ found {v:u32}
│ ■ found {x +% 4}
╵";
    done_and_accepted_rs29(entry, library);
    for (contract, value, reason) in [
        ("found {v:u32} │ other", "found {x}", "has 2 alternatives"),
        ("found {v:u32, w:u32}", "found {x, x}", "has 2 fields"),
        ("found", "found", "has 0 fields"),
    ] {
        let library = format!("pub control choose(x:u32) ■ {contract}\n│ ■ {value}\n╵");
        refused_rs29(entry, &library, "U6", reason);
        let plain = "pub control sample() ■ answer {n:u32}
│ ~y:u32 := 0
│ y ← unit.choose(3)
│ ■ answer {y}
╵";
        refused_rs29(plain, &library, "U6", reason);
    }
}

#[test]
fn the_single_result_is_moved_once_after_the_call_rs42() {
    fn done_and_accepted(source: &str) {
        let run = script::check_surface(source);
        assert!(run.failures.is_empty(), "{:?}", run.failures);
        assert_eq!((run.runs, run.compared), (1, 1));
        let program = villanelle_v2::load_surface(source).unwrap();
        check::check(&program).unwrap().revalidate().unwrap();
    }
    fn stuck_and_rejected(source: &str, state: &str, clause: &str) {
        let run = script::check_surface(source);
        assert!(run.failures.is_empty(), "{:?}", run.failures);
        assert_eq!(run.runs, 1);
        assert_eq!(
            run.stuck.iter().map(String::as_str).collect::<Vec<_>>(),
            [state]
        );
        let program = villanelle_v2::load_surface(source).unwrap();
        let err = check::check(&program).expect_err("lost ticket");
        assert_eq!(err.clause, clause, "{err}");
    }
    let source = "extern resource ticket
extern control close(t:ticket) ■ closed

control pass<t>(v:t) ■ result {k:t}
│ ■ result {v}
╵

control replace(previous:ticket, v:ticket) ■ result {k:ticket}
│ close(▾previous)
│ ■ result {▾v}
╵

pub control sample(first:ticket, other:ticket) ■ answer {n:u32}
│ ~current:ticket := ▾first
│ current ← replace(▾current, ▾other)
│ close(▾current)
│ ■ answer {7}
╵";
    let success = "//! run sample(ticket#1, ticket#2) with [close -> closed; close -> closed] => done answer {7} trace [close(ticket#1) -> closed; close(ticket#2) -> closed]";
    done_and_accepted(&format!("{source}\n{success}\n"));
    let pass = source.replace("replace(▾current, ▾other)", "pass(▾other)");
    let moved = pass.replace("│ current ←", "│ close(▾current)\n│ current ←");
    done_and_accepted(&format!("{moved}\n{success}\n"));
    stuck_and_rejected(
        &format!("{pass}\n//! run sample(ticket#1, ticket#2) => stuck X5 E-Assign\n"),
        "X5 E-Assign",
        "O4",
    );
    let twice = source.replace("│ ■ answer", "│ close(▾current)\n│ ■ answer");
    stuck_and_rejected(
        &format!(
            "{twice}\n//! run sample(ticket#1, ticket#2) with [close -> closed; close -> closed] => stuck X2 E-Var\n"
        ),
        "X2 E-Var",
        "O2",
    );
    let leak = source.replace("│ close(▾current)\n", "");
    stuck_and_rejected(
        &format!(
            "{leak}\n//! run sample(ticket#1, ticket#2) with [close -> closed] => stuck X5 E-Scope\n"
        ),
        "X5 E-Scope",
        "O5",
    );
}

// The imported and generic names have already changed by the time
// the core sees them. Refuse the declaration even if no one calls it.
#[test]
fn the_three_special_forms_are_reserved_in_callable_signatures_rs47() {
    let entry = "pub control sample() ■ answer {n:u32}\n│ ■ answer {7}\n╵";
    let spare = "pub struct item {x:u32}";
    for name in ["old", "box", "tasks"] {
        let diagnostic = format!("`{name}` is reserved");
        for declaration in [
            format!("pub function {name}(x:u32):u32 := x"),
            format!("pub function {name}<a>(x:a):u32 := 1"),
            format!("pub control {name}() ■ done\n│ ■ done\n╵"),
            format!("extern control {name}() ■ done uses io"),
            format!("pub control relay({name}:u32 → u32) ■ done\n│ ■ done\n╵"),
            format!("trait read\n│ control {name}(with:&self) ■ done\n╵"),
        ] {
            refused_rs29(
                &format!("{declaration}\n\n{entry}"),
                spare,
                "C1",
                &diagnostic,
            );
            refused_rs29(entry, &declaration, "C1", &diagnostic);
        }
        let source = format!(
            "control pass({name}:u32) ■ ok {{n:u32}}\n│ ■ ok {{{name}}}\n╵\n\npub control sample() ■ answer {{n:u32}}\n│ {name}:u32 := 7\n│ k := pass({name})\n│ ■ answer {{k}}\n╵"
        );
        done_and_accepted_rs29(&source, spare);
    }
}

#[test]
fn a_direct_core_input_keeps_the_callable_name_rule_rs47() {
    let spare = "pub struct item {x:u32}";
    let entry = "pub control sample() ■ answer {n:u32}\n│ ■ answer {7}\n╵";
    for declaration in [
        "function keeper(x:u32):u32 := x",
        "control keeper() ■ done\n│ ■ done\n╵",
        "control read(keeper:u32 → u32) ■ done\n│ ■ done\n╵",
    ] {
        let source = format!("{declaration}\n\n{entry}");
        done_and_accepted_rs29(&source, spare);
        let text = surface::elaborate(&source).unwrap().print();
        for name in ["old", "box", "tasks"] {
            let conflict = text.replace("keeper", name);
            assert_ne!(conflict, text);
            let result = script::check(&format!("{conflict}\n//! reject C1\n"));
            assert!(
                result.failures.is_empty(),
                "{conflict}: {:?}",
                result.failures
            );
            assert_eq!(result.rejected.as_deref(), Some("C1"));
        }
    }
}

#[test]
fn the_bare_call_and_the_value_method_can_share_a_name_rs48() {
    let extra = "pub struct spare {x:u32}";
    for (name, ty, value) in [("len", "&string", r#""abc""#), ("clone", "u32", "u32(3)")] {
        let source = format!(
            "function {name}(n:{ty}):u32 := 7

pub control sample() ■ answer {{n:u32}}
│ t := {value}
│ named := {name}(t)
│ actual := t.{name}()
│ ? actual ≠ 3 → ■ answer {{99}}
│ ■ answer {{named}}
╵"
        );
        let written = formatted_calls(&source, extra);
        assert!(
            written.contains(&format!("actual := t.{name}()")),
            "{written}"
        );
        assert!(
            written.contains(&format!("named := {name}(t)")),
            "{written}"
        );
        refused_rs29(
            &source.replace(&format!("{name}(t)"), &format!("{name}()")),
            extra,
            "C1",
            "argument",
        );
    }
    let source = next_set_rs34("function count(x:u32):u32 := 7")
        .replace("voice(7)", "voice(count(u32(3)))")
        .replace(
            "~total: u32 := 0",
            "~total: u32 := 0\n│ ? pool.count() ≠ 1 → ⊥",
        );
    let written = formatted_calls(&source, extra);
    assert!(written.contains("pool.count()"), "{written}");
    assert!(written.contains("count(u32(3))"), "{written}");
    let other = next_set_rs34("function size(x:u32):u32 := 7").replace(
        "~total: u32 := 0",
        "~total: u32 := 0\n│ ? count(pool) ≠ 1 → ⊥",
    );
    let written = formatted_calls(&other, "pub function count(x:u32):u32 := 99");
    assert!(written.contains("pool.count()"), "{written}");
    refused_rs29(
        &other.replace("count(pool)", "count(u32(3))"),
        extra,
        "U19",
        "task set name",
    );
}

#[test]
fn an_import_can_qualify_a_zero_argument_value_call_rs48() {
    for name in ["len", "count", "clone"] {
        let source = format!(
            "pub control sample() ■ answer {{n:u32}}
│ value := unit.{name}()
│ ■ answer {{value}}
╵"
        );
        for public in [
            format!("pub function {name}():u32 := 7"),
            format!("pub control {name}() ■ hit {{n:u32}}\n│ ■ hit {{7}}\n╵"),
        ] {
            let written = formatted_calls(&source, &public);
            assert!(written.contains(&format!("unit.{name}()")), "{written}");
            refused_rs29(
                &source,
                public.strip_prefix("pub ").unwrap(),
                "U22",
                "is not `pub`",
            );
            refused_rs29(
                &source.replace(&format!("unit.{name}()"), &format!("{name}(unit)")),
                &public,
                "U21",
                "names an import",
            );
        }
    }
}

#[test]
fn a_control_or_callable_parameter_supplies_the_bare_value_rs48() {
    let spare = "pub struct spare {x:u32}";
    for name in ["len", "clone", "count"] {
        let source = format!(
            "control {name}(x:u32) ■ chosen {{n:u32}}
│ ■ chosen {{x +% 2}}
╵

pub control sample() ■ answer {{n:u32}}
│ ~a := {name}(u32(1))
│ a ← {name}(a)
│ Δ {name}(a): chosen {{last}}
│ ■ answer {{last}}
╵"
        );
        formatted_calls(&source, spare);
        let template = format!("control {name}<t>(x:&t) ■ answer {{n:u32}}\n│ ■ answer {{7}}\n╵");
        let body = format!(
            "pub control sample() ■ answer {{n:u32}}\n│ k:u32 := 3\n│ forward {name}(&k)\n╵"
        );
        let local = format!("{template}\n\n{body}");
        let library = format!("pub {template}");
        let qualified = body.replace("forward ", "forward unit.");
        let imported = format!("unit.{name}");
        for (entry, library, shown) in [
            (local.as_str(), spare, name),
            (qualified.as_str(), library.as_str(), imported.as_str()),
        ] {
            formatted_calls(entry, library);
            refused_rs29(
                &entry.replace("(&k)", "()"),
                library,
                "U20",
                &format!("`{shown}` takes 1"),
            );
            refused_rs29(
                &entry.replace("<t>", "<t,u>"),
                &library.replace("<t>", "<t,u>"),
                "U20",
                &format!("the type parameter `u` of `{shown}` is not given"),
            );
        }
    }
    let source = r#"control relay(len:&string → u32, clone:u32 → u32, count:u32 → u32) ■ answer {n:u32}
│ text := "abc"
│ x:u32 := 2
│ ? text.len() ≠ 3 ∨ x.clone() ≠ 2 → ■ answer {99}
│ ■ answer {len(text) +% clone(x) +% count(x)}
╵

pub control sample() ■ answer {n:u32}
│ text := "abc"
│ x:u32 := 2
│ ? text.len() ≠ 3 ∨ x.clone() ≠ 2 → ■ answer {98}
│ forward relay(t ↦ u32(2), n ↦ n, n ↦ n +% 1)
╵"#;
    let written = formatted_calls(source, spare);
    let (relay, sample) = written
        .split_once("pub control sample()")
        .expect("both controls");
    for form in [
        "text.len()",
        "x.clone()",
        "len(text)",
        "clone(x)",
        "count(x)",
    ] {
        assert_eq!(relay.matches(form).count(), 1, "{form} in {relay}");
    }
    assert!(relay.contains("text.len() ≠ 3 ∨ x.clone() ≠ 2"), "{relay}");
    assert!(
        relay.contains("len(text) +% clone(x) +% count(x)"),
        "{relay}"
    );
    for (form, n) in [
        ("text.len()", 0),
        ("x.clone()", 0),
        ("len(text)", 1),
        ("clone(x)", 1),
        ("count(x)", 0),
    ] {
        assert_eq!(sample.matches(form).count(), n, "{form} in {sample}");
    }
    assert!(sample.contains("len(text) ≠ 3 ∨ clone(x) ≠ 2"), "{sample}");
}

#[test]
fn an_import_used_as_an_argument_cannot_turn_into_a_call_rs49() {
    for name in ["trim", "count", "len", "clone"] {
        let library = format!("pub function {name}():u32 := 7");
        let entry = format!(
            "pub control sample() ■ answer {{n:u32}}
│ n := unit.{name}()
│ ■ answer {{n}}
╵"
        );
        let good = formatted_calls(&entry, &library);
        assert!(good.contains(&format!("unit.{name}()")), "{good}");
        for arg in ["unit", "(unit)"] {
            let bad = entry.replace(&format!("unit.{name}()"), &format!("{name}({arg})"));
            refused_rs29(&bad, &library, "U21", "names an import");
            let files = module_pair_rs29(&bad, &library, "//! reject U21");
            let failure = surface::format_with_files("entry.rails", &mut read_from_send(&files))
                .expect_err("invented a qualified call for an invalid argument");
            assert_eq!(failure.clause, "U21");
        }
    }
}

#[test]
fn only_a_member_of_an_import_can_be_a_callable_argument_rs49() {
    let library = "pub function add(x:u32):u32 := x +% 2";
    let good = "control pass(f:u32 → u32) ■ answer {n:u32}
│ ■ answer {f(5)}
╵

pub control sample() ■ answer {n:u32}
│ forward pass(unit.add)
╵";
    formatted_calls(good, library);
    refused_rs29(
        &good.replace("unit.add", "unit"),
        library,
        "U21",
        "names an import",
    );
}

#[test]
fn a_boolean_method_keeps_its_meaning_in_a_decision_rs50() {
    let extra = "pub struct spare {x:u32}";
    for before in [
        "",
        "function clone(x:bool):bool := ¬x",
        "control clone(x:bool) ■ chosen {v:bool}\n│ ■ chosen {¬x}\n╵",
    ] {
        for expression in ["flag.clone()", "(flag.clone())"] {
            let input = format!(
                "{before}\n\npub control sample() ■ answer {{n:u32}}
│ flag := true
│ Δ {expression}: true → ■ answer {{7}} │ false → ■ answer {{99}}
╵"
            );
            formatted_calls(&input, extra);
            refused_rs29(
                &input.replace("true →", "wrong →"),
                extra,
                "U7",
                "alternative of `bool`",
            );
        }
    }
    let input = "control relay(clone:bool → bool) ■ answer {n:u32}
│ flag := true
│ Δ (flag.clone()): true → ■ answer {7} │ false → ■ answer {98}
╵

pub control sample() ■ answer {n:u32}
│ forward relay(x ↦ ¬x)
╵";
    formatted_calls(input, extra);
    refused_rs29(
        &input.replace("(flag.clone())", "flag.clone(1)"),
        extra,
        "U12",
        "not a built-in method",
    );
}

#[test]
fn a_boolean_decision_cannot_see_a_callers_function_rs51() {
    let entry = "function flip(x:bool):bool := ¬x

pub control sample() ■ answer {n:u32}
│ forward unit.select()
╵";
    let library = "pub control select() ■ answer {n:u32}
│ flag := true
│ Δ flip(flag): true → ■ answer {7} │ false → ■ answer {98}
╵";
    let defined = format!("pub function flip(x:bool):bool := x\n\n{library}");
    formatted_calls(entry, &defined);
    formatted_calls(entry.split_once("\n\n").unwrap().1, &defined);
    refused_rs29(entry, library, "U22", "outside this file");
}

#[test]
fn a_qualified_boolean_call_can_be_the_entire_decision_rs51() {
    for name in [
        "flip",
        "clone",
        "len",
        "count",
        "trim",
        "cell",
        "is_scalar_boundary",
    ] {
        for (parameters, arguments, body) in [("", "", "true"), ("x:bool", "true", "x")] {
            let library = format!("pub function {name}({parameters}):bool := {body}");
            let entry = format!(
                "pub control sample() ■ answer {{n:u32}}
│ Δ unit.{name}({arguments}): true → ■ answer {{7}} │ false → ■ answer {{98}}
╵"
            );
            formatted_calls(&entry, &library);
            refused_rs29(
                &entry,
                library.strip_prefix("pub ").unwrap(),
                "U22",
                "is not `pub`",
            );
            let statement = format!(
                "pub control sample() ■ answer {{n:u32}}
│ unit.{name}({arguments})
│ ■ answer {{7}}
╵"
            );
            refused_rs29(&statement, &library, "U22", "where a control is expected");
        }
    }
    let entry = "pub control sample() ■ answer {n:u32}
│ Δ is_scalar_boundary(\"a\",0): true → ■ answer {7} │ false → ■ answer {98}
╵";
    let library = "pub struct spare {x:u32}";
    formatted_calls(entry, library);
    refused_rs29(
        &entry.replace("true →", "wrong →"),
        library,
        "U7",
        "alternative of `bool`",
    );
}

#[test]
fn grouping_a_qualified_call_keeps_its_contract_rs52() {
    for name in ["clone", "trim", "count", "len", "flip", "push"] {
        let control = format!("pub control {name}() ■ hit {{v:u32}}\n│ ■ hit {{7}}\n╵");
        let function = format!("pub function {name}():bool := true");
        for call in [
            format!("unit.{name}()"),
            format!("(unit.{name}())"),
            format!("((unit.{name}()))"),
            format!("(unit).{name}()"),
        ] {
            let site = format!(
                "pub control sample() ■ answer {{n:u32}}
│ Δ {call}: hit {{got}}
╞═ {name}.hit: ■ answer {{got}}
╵"
            );
            formatted_calls(&site, &control);
            refused_rs29(
                &site,
                control.strip_prefix("pub ").unwrap(),
                "U22",
                "is not `pub`",
            );
            let test = format!(
                "pub control sample() ■ answer {{n:u32}}
│ Δ {call}: true → selected │ false → ■ answer {{98}}
╞═ selected: ■ answer {{7}}
╵"
            );
            formatted_calls(&test, &function);
            refused_rs29(
                &test,
                function.strip_prefix("pub ").unwrap(),
                "U22",
                "is not `pub`",
            );
        }
    }
}

#[test]
fn the_contents_of_a_boolean_cell_can_be_a_decision_rs53() {
    for call in ["contents(c)", "(contents(c))", "contents(▾c)"] {
        let source = format!(
            "pub control sample() ■ answer {{n:u32}}
│ c: cell<bool> := cell(true)
│ Δ {call}: true → ■ answer {{7}} │ false → ■ answer {{99}}
╵"
        );
        let spare = "pub struct spare {x:u32}";
        formatted_calls(&source, spare);
        refused_rs29(
            &source.replace("true →", "wrong →"),
            spare,
            "U7",
            "alternative of `bool`",
        );
    }
}

#[test]
fn a_host_control_of_another_file_can_supply_the_whole_value_rs54() {
    for name in [
        "len",
        "clone",
        "count",
        "contents",
        "is_scalar_boundary",
        "trim",
        "u32",
        "f64",
    ] {
        let host = format!("extern control {name}(x:u32) ■ chosen {{n:u32}} uses io");
        let script = format!(
            "//! run sample() with [{name} -> chosen {{7}}] => done answer {{7}} trace [{name}(3) -> chosen {{7}}]"
        );
        for form in ["decide", "bind", "assign"] {
            let action = match form {
                "decide" => format!("Δ {name}(x): chosen {{n}}"),
                "bind" => format!("n:u32 := {name}(x)"),
                _ => format!("~n:u32 := 0\n│ n ← {name}(x)"),
            };
            let entry = format!(
                "pub control sample() ■ answer {{n:u32}} uses io
│ x:u32 := 3
│ {action}
│ ■ answer {{n}}
╵"
            );
            for local in [false, true] {
                let (site, unit) = if local {
                    (format!("{host}\n\n{entry}"), "pub struct spare {x:u32}")
                } else {
                    (entry.clone(), host.as_str())
                };
                let mut files = module_pair_rs29(&site, unit, &script);
                let mut written = None;
                for _ in 0..2 {
                    let result = script::check_surface_with_files(
                        "entry.rails",
                        &files[0].1,
                        &mut read_from_send(&files),
                    );
                    assert!(result.failures.is_empty(), "{site}: {:?}", result.failures);
                    assert_eq!((result.runs, result.compared), (1, 1));
                    let elab =
                        surface::elaborate_with_files("entry.rails", &mut read_from_send(&files))
                            .unwrap();
                    let program = elab.resolve().unwrap();
                    check::check(&program).unwrap().revalidate().unwrap();
                    let text =
                        surface::format_with_files("entry.rails", &mut read_from_send(&files))
                            .unwrap();
                    if let Some(ref first) = written {
                        assert_eq!(first, &text);
                    }
                    files[0].1 = text.clone();
                    written = Some(text);
                }
            }
            refused_rs29(
                &entry.replace(&format!("{name}(x)"), &format!("unit.{name}(x)")),
                &host,
                "U23",
                "host declaration",
            );
        }
    }
}

#[test]
fn imported_hosts_do_not_capture_methods_when_formatting_rs54() {
    let source = r#"pub control sample() ■ answer {n:u32}
│ a:u32 := 7
│ n := a.clone()
│ s := "abc"
│ width := s.len()
│ ? width ≠ 3 → ■ answer {98}
│ ■ answer {n}
╵"#;
    let host = "extern control clone(x:u32) ■ chosen {v:u32} uses io
extern control len(t:&string) ■ chosen {v:usize} uses io";
    let text = formatted_calls(source, host);
    assert!(
        text.contains("a.clone()") && text.contains("s.len()"),
        "{text}"
    );
    refused_rs29(
        &source.replace("a.clone()", "unit.clone(a)"),
        host,
        "U23",
        "host declaration",
    );
}

#[test]
fn float_conversion_still_has_two_arms_beside_a_boolean_function_rs53() {
    for name in [
        "i8", "i16", "i32", "i64", "u8", "u16", "u32", "u64", "usize",
    ] {
        let library = format!(
            "pub control whole(x:f64) ■ truncated {{value:{name}}} │ outside
│ ■ Δ {name}(x): truncated {{value}} → truncated {{value}} │ outside → outside
╵

pub control bound() ■ answer {{n:u32}}
│ Δ whole(7.5)
│ ├ truncated {{v}}
│ └ outside → ■ answer {{98}}
│ ? v ≠ 7 → ■ answer {{97}}
│ Δ {name}(1.0e200): truncated {{v2}} → ■ answer {{96}} │ outside → ■ answer {{7}}
╵"
        );
        let entry = format!(
            "function {name}(flag:bool):bool := ¬flag

pub control sample() ■ answer {{n:u32}}
│ Δ {name}(false): true → selected │ false → ■ answer {{99}}
╞═ selected: forward unit.bound()
╵"
        );
        formatted_calls(&entry, &library);
        let missing = entry
            .replace("true → selected │", "true │")
            .replace("╞═ selected: forward", "│ forward");
        refused_rs29(&missing, &library, "U6", "needs a target");
        let invalid = library.replace(": truncated {value}", ": wrong {value}");
        refused_rs29(
            &entry,
            &invalid,
            "U7",
            &format!("not an alternative of `{name}`"),
        );
    }
}

#[test]
fn a_boolean_function_parameter_wins_over_the_numeric_operation_rs55() {
    for name in [
        "i8",
        "i16",
        "i32",
        "i64",
        "u8",
        "u16",
        "u32",
        "u64",
        "usize",
        "total_order",
    ] {
        let control = format!(
            "pub control decide({name}:bool → bool) ■ answer {{n:u32}}
│ flag := true
│ n := {name}(flag)
│ ? n → ■ answer {{97}}
│ Δ {name}(flag): true → ■ answer {{98}} │ false → ■ answer {{7}}
╵"
        );
        let entry = "function invert(v:bool):bool := ¬v

pub control sample() ■ answer {n:u32}
│ forward unit.decide(invert)
╵";
        let local = format!("{control}\n\n{}", entry.replace("unit.", ""));
        let spare = "pub struct spare {x:u32}";
        formatted_calls(&local, spare);
        formatted_calls(entry, &control);
        refused_rs29(
            &local.replace("true →", "wrong →"),
            spare,
            "U7",
            "alternative of `bool`",
        );
        refused_rs29(
            entry,
            &control.replace("true →", "wrong →"),
            "U7",
            "alternative of `bool`",
        );
    }
}

// The core reader also accepts declarations written without the
// surface renamer. Check the original spelling, then print and reread it.
fn read_methods_rs56(source: &str, method: &str, wrong: &str) {
    use villanelle_v2::text;
    let printed = text::parse(source).unwrap().print();
    assert!(printed.contains(method), "{printed}");
    assert_eq!(printed, text::parse(&printed).unwrap().print());
    for program in [source, &printed] {
        let report = script::check(&format!(
            "{program}\n//! check\n//! run sample() => done answer {{7}}\n"
        ));
        assert!(
            report.failures.is_empty(),
            "{program}: {:?}",
            report.failures
        );
        assert_eq!((report.runs, report.compared), (1, 1));
    }
    assert_ne!(source, wrong);
    let refused = script::check(&format!("{wrong}\n//! reject C1\n"));
    assert!(
        refused.failures.is_empty(),
        "{wrong}: {:?}",
        refused.failures
    );
    assert_eq!(refused.rejected.as_deref(), Some("C1"));
}

#[test]
fn the_core_keeps_the_method_beside_a_declared_function_rs56() {
    for (name, test) in [
        ("clone", "flag.clone()"),
        ("len", "text.len() = 3"),
        ("trim", r#"text.trim() = "x""#),
    ] {
        let function = format!("function {name}(v : bool) : bool := ¬v");
        let sample = format!(
            "pub control sample() ■ {{ answer {{n : u32}} }}
⊤ ▷ flag := true
⊤ ▷ text := \" x \"
⊤ ▷ good : ? {test} ∧ ¬{name}(flag)
good.true ▷ ■ answer {{7}}
good.false ▷ ■ answer {{93}}"
        );
        for program in [
            format!("{function}\n{sample}"),
            format!("{sample}\n{function}"),
        ] {
            let wrong = program.replace(&format!("{name}(flag)"), &format!("{name}(flag, flag)"));
            read_methods_rs56(&program, &format!(".{name}()"), &wrong);
        }
    }
}

#[test]
fn the_core_keeps_the_method_in_the_scope_of_a_callable_parameter_rs56() {
    for (name, test) in [
        ("clone", "flag.clone()"),
        ("len", "text.len() = 3"),
        ("trim", r#"text.trim() = "x""#),
    ] {
        let program = format!(
            "function inv(v : bool) : bool := ¬v
control apply({name} : (bool) → bool) ■ {{ answer {{n : u32}} }}
⊤ ▷ flag := true
⊤ ▷ text := \" x \"
⊤ ▷ good : ? {test} ∧ ¬{name}(flag)
good.true ▷ ■ answer {{7}}
good.false ▷ ■ answer {{93}}
pub control sample() ■ {{ answer {{n : u32}} }}
⊤ ▷ ok : ? clone(true) ∧ len(trim(\" x \")) = 1
ok.false ▷ ■ answer {{99}}
ok.true ▷ run_it : Δ apply(inv) ▸ answer {{n}}
run_it.answer ▷ ■ answer {{n}}"
        );
        let wrong = program.replace(&format!("{name}(flag)"), &format!("{name}(flag, flag)"));
        read_methods_rs56(&program, &format!(".{name}()"), &wrong);
    }
}

#[test]
fn a_direct_core_input_can_count_tasks_beside_a_function_named_count_rs56() {
    let source = next_set_rs34("function item_count(v:u32):u32 := v")
        .replace("voice(7)", "voice(item_count(7))")
        .replace(
            "~total: u32 := 0",
            "~total: u32 := 0\n│ ? pool.count() ≠ 1 → ⊥",
        );
    let core = surface::elaborate(&source).unwrap().print();
    let both = core
        .replace("count(pool)", "pool.count()")
        .replace("item_count", "count");
    let wrong = both.replace("count(7)", "count(7, 7)");
    read_methods_rs56(&both, ".count()", &wrong);
}

#[test]
fn the_receiver_selects_its_own_bound_even_when_two_arguments_coincide_rs58() {
    let spare = "pub struct spare {x:u32}";
    let declarations = "trait type_a
│ control read(s:&self) ■ answer {n:u32}
╵

trait type_b
│ control read(s:&self) ■ answer {n:u32}
╵

struct key {x:u32}

implement type_a for key
│ control read(s:&self) ■ answer {n:u32}
│ │ ■ answer {11}
│ ╵
╵

implement type_b for key
│ control read(s:&self) ■ answer {n:u32}
│ │ ■ answer {22}
│ ╵
╵";
    for order in ["t:type_a,u:type_b", "u:type_b,t:type_a"] {
        for body in [
            "x:u32 := Δ k.read(): answer {v} → v\n│ ? x ≠ 11 → ■ answer {93}\n│ forward z.read()",
            "Δ z.read(): answer {x}\n│ ? x ≠ 22 → ■ answer {93}\n│ value:u32 := Δ k.read(): answer {y} → y\n│ ■ answer {value +% 11}",
            "result := capture z.read()\n│ Δ ▾result: answer {x}\n│ ■ answer {x}",
        ] {
            let source = format!(
                "{declarations}

control choose<{order}>(k:&t,z:&u) ■ answer {{n:u32}}
│ {body}
╵

pub control sample() ■ answer {{n:u32}}
│ k:= key {{7}}
│ z:= key {{4}}
│ Δ choose(k,z): answer {{v}}
│ ? v ≠ 22 → ■ answer {{99}}
│ ■ answer {{7}}
╵"
            );
            formatted_calls(&source, spare);
            refused_rs29(
                &source.replace("z.read()", "z.missing()"),
                spare,
                "U12",
                "missing",
            );
        }
    }
}

#[test]
fn an_imported_bound_can_select_a_method_on_an_indexed_receiver_rs58() {
    let library = "pub trait access
│ control read(s:&self) ■ answer {n:u32}
╵";
    let source = "trait other
│ control read(s:&self) ■ answer {n:u32}
╵

struct key {x:u32}

implement other for key
│ control read(s:&self) ■ answer {n:u32}
│ │ ■ answer {99}
│ ╵
╵

implement unit.access for key
│ control read(s:&self) ■ answer {n:u32}
│ │ ■ answer {s.x}
│ ╵
╵

control choose<t:other,u:unit.access>(k:&t,z:&[u]) ■ answer {n:u32}
│ ? z.len() = 0 → ■ answer {93}
│ forward z[0].read()
╵

pub control sample() ■ answer {n:u32}
│ k:= key {2}
│ z:[key] := [key {7}]
│ forward choose(k,z)
╵";
    formatted_calls(source, library);
    refused_rs29(
        &source.replace("z[0].read()", "z.read()"),
        library,
        "U12",
        "read",
    );
}

#[test]
fn the_ordinary_receiver_cannot_acquire_a_method_of_another_parameter_rs58() {
    let source = "trait access
│ control clone(s:&self) ■ answer {n:bool}
╵

implement access for bool
│ control clone(s:&self) ■ answer {n:bool}
│ │ ■ answer {false}
│ ╵
╵

control choose<t:access>(k:&t,z:bool) ■ answer {n:u32}
│ Δ z.clone(): true → selected │ false → ■ answer {99}
╞═ selected: ■ answer {7}
╵

pub control sample() ■ answer {n:u32}
│ k:= false
│ forward choose(k,true)
╵";
    let spare = "pub struct spare {}";
    formatted_calls(source, spare);
    refused_rs29(
        &source.replace("z.clone()", "z.missing()"),
        spare,
        "U12",
        "missing",
    );
}

#[test]
fn two_calls_on_one_line_write_through_different_bounds_rs58() {
    let library = "pub trait first
│ control paint(s:&~self) ■ painted
╵";
    let source = "trait second
│ control paint(s:&~self) ■ painted
╵

struct key {x:u32}

implement unit.first for key
│ control paint(s:&~self) ■ painted
│ │ s.x ← 11
│ │ ■ painted
│ ╵
╵

implement second for key
│ control paint(s:&~self) ■ painted
│ │ s.x ← 22
│ │ ■ painted
│ ╵
╵

control act<t:unit.first,u:second>(k:&~t,z:&~[u]) ⊢ len(z) = 1 ■ painted {
    k.paint(); z[0].paint(); ■ painted
}

pub control sample() ■ answer {n:u32}
│ ~k := key {3}
│ ~z:[key] := [key {7}]
│ act(~k,~z)
│ ? len(z) ≠ 1 → ■ answer {95}
│ ? k.x ≠ 11 → ■ answer {k.x}
│ ? z[0].x ≠ 22 → ■ answer {z[0].x}
│ ■ answer {7}
╵";
    let files = module_pair_rs29(source, library, "//! run sample() => done answer {7}");
    let unit = surface::elaborate_with_files("entry.rails", &mut read_from_send(&files)).unwrap();
    let (program, specs) = script::native_surface_runs(&unit, &files[0].1).unwrap();
    assert_eq!(specs.len(), 1);
    check::check(&program).unwrap().revalidate().unwrap();
    for width in [32, 64] {
        for level in [0, 2] {
            let runs =
                villanelle_v2::codegen::run_native_batch(&program, &specs, width, level).unwrap();
            assert_eq!(runs.len(), 1);
            let (end, trace) = &runs[0];
            assert_eq!(
                end.to_string(),
                "done answer {7}",
                "usize {width}, -O{level}"
            );
            assert!(trace.is_empty(), "{trace:?}");
        }
    }
    formatted_calls(source, library);
    refused_rs29(
        &source.replace("~z:[key]", "z:[key]"),
        library,
        "C1",
        "not a mutable place",
    );
}

#[test]
fn the_short_call_of_a_trait_keeps_the_method_on_the_bound_receiver_rs57() {
    let spare = "pub struct spare {x:u32}";
    for method in ["read", "clone", "len", "trim", "count", "push"] {
        let head = format!(
            "trait access
│ control {method}(s:&self) ■ answer {{n:u32}}
╵

struct key {{x:u32}}

implement access for key
│ control {method}(s:&self) ■ answer {{n:u32}}
│ │ ■ answer {{s.x}}
│ ╵
╵"
        );
        let caller = "pub control sample() ■ answer {n:u32}
│ k:= key {7}
│ forward read_key(k)
╵";
        for body in [
            format!("n:u32 := k.{method}()"),
            format!("~n:u32 := 1\n│ n ← k.{method}()"),
        ] {
            let src = format!(
                "{head}

control read_key<t:access>(k:&t) ■ answer {{n:u32}}
│ {body}
│ ■ answer {{n}}
╵

{caller}"
            );
            let formatted = formatted_calls(&src, spare);
            assert!(formatted.contains(&format!("k.{method}()")), "{formatted}");
            done_and_accepted_rs29(&src, spare);
            let wrong = src
                .replace(
                    "s:&self) ■ answer {n:u32}",
                    "s:&self) ■ answer {n:u32,m:u32}",
                )
                .replace("answer {s.x}", "answer {s.x,s.x}");
            refused_rs29(&wrong, spare, "U6", "has 2 fields");
        }
    }
}

#[test]
fn a_bound_method_supplies_a_field_and_an_indexed_place_rs57() {
    let library = "pub trait access
│ control read(s:&self) ■ answer {n:u32}
╵";
    let src = "struct key {x:u32}

implement unit.access for key
│ control read(s:&self) ■ answer {n:u32}
│ │ ■ answer {s.x}
│ ╵
╵

control read_key<t:unit.access>(k:&t) ■ answer {n:u32}
│ ~out:= key {0}
│ ~v:[u32] := [2]
│ out.x ← k.read()
│ v[0] ← k.read()
│ ? out.x ≠ 7 → ■ answer {93}
│ ■ answer {v[0]}
╵

pub control sample() ■ answer {n:u32}
│ k:= key {7}
│ forward read_key(k)
╵";
    formatted_calls(src, library);
    done_and_accepted_rs29(src, library);
    refused_rs29(
        &src.replace("k.read()", "k.missing()"),
        library,
        "U12",
        "missing",
    );
}

#[test]
fn grouping_the_receiver_or_the_control_preserves_the_method_rs57() {
    let spare = "pub struct spare {x:u32}";
    for method in ["apply", "clone"] {
        let input = "trait access
│ control apply(s:&~self, v:u32) ■ answer {n:u32}
╵

struct key {x:u32}

implement access for key
│ control apply(s:&~self, v:u32) ■ answer {n:u32}
│ │ s.x ← s.x +% v
│ │ ■ answer {s.x}
│ ╵
╵

control read_key<t:access>(k:&~[t]) ⊢ len(k) = 1 ■ answer {n:u32}
│ REPLACE
│ ■ answer {value}
╵

pub control sample() ■ answer {n:u32}
│ ~k:[key] := [key {4}]
│ forward read_key(~k)
╵"
        .replace("apply", method);
        for call in ["(k[0].apply(3))", "(k[0]).apply(3)", "(((k[0])).apply(3))"] {
            let call = call.replace("apply", method);
            for body in [
                format!("value:u32 := {call}"),
                format!("~value:u32 := 1\n│ value ← {call}"),
                format!("Δ {call}: answer {{value}}"),
                format!("value:u32 := Δ {call}: answer {{n}} → n"),
            ] {
                let src = input.replace("REPLACE", &body);
                let text = formatted_calls(&src, spare);
                assert!(text.contains(&format!("k[0].{method}(3)")), "{text}");
                done_and_accepted_rs29(&src, spare);
                refused_rs29(
                    &src.replace("~k:[key]", "k:[key]"),
                    spare,
                    "C1",
                    "not a mutable place",
                );
            }
        }
    }
}

#[test]
fn the_builtin_and_the_trait_still_differ_at_the_same_concrete_type_rs57() {
    let spare = "pub struct spare {}";
    let input = "trait access
│ control clone(s:&self) ■ answer {n:self}
╵

copy struct key {x:u32}

implement access for key
│ control clone(s:&self) ■ answer {n:self}
│ │ ■ answer {key {9}}
│ ╵
╵

control read_key<t:access>(k:&t,z:&key) ■ answer {n:key,m:t}
│ value:t := k.clone()
│ part:key := z.clone()
│ ■ answer {part,value}
╵

pub control sample() ■ answer {n:u32}
│ k:= key {4}
│ z:= key {7}
│ Δ read_key(k,z): answer {left,right}
│ ? right.x ≠ 9 → ■ answer {93}
│ ■ answer {left.x}
╵";
    for rhs in ["z.clone()", "(z.clone())", "(z).clone()", "clone(z)"] {
        let source = input.replace("z.clone()", rhs);
        formatted_calls(&source, spare);
        let missing = source.replace("k.clone()", "k.missing()");
        refused_rs29(&missing, spare, "U12", "missing");
    }

    // The short call is chosen after module renaming. It must
    // print the same core as a built-in in an expression.
    let bare = r#"pub control sample() ■ answer {n:u32}
│ text := "  ab "
│ ~v:string := trim(text)
│ v ← trim(text)
│ ~xs:[string] := ["x"]
│ xs[0] ← trim(text)
│ ? v ≠ "ab" ∨ xs[0] ≠ "ab" → ■ answer {98}
│ ■ answer {7}
╵"#;
    let method = bare.replace("trim(text)", "text.trim()");
    let baseline = surface::elaborate(bare).unwrap().print();
    for input in [bare, method.as_str()] {
        formatted_calls(input, spare);
        assert_eq!(surface::elaborate(input).unwrap().print(), baseline);
    }
}

// The missing binder is still a loan on the actual argument. A
// deliberately reversed call distinguishes the two origins.
#[test]
fn forwarding_a_loan_uses_the_arguments_of_the_call_rs61() {
    let extra = "pub struct spare {}";
    let entry = "struct key {x:u32}

control lend(a:&key,b:&key) ■ answer {value:&key ∈ a}
│ ■ answer {a}
╵

control observe(left:&key,right:&key) ■ auto
│ forward lend(right,left)
╵

pub control sample() ■ answer {n:u32}
│ left:=key {13}
│ right:=key {7}
│ Δ observe(left,right): answer {v}
│ ■ answer {v.x}
╵";
    for body in [
        "forward lend(right,left)",
        "■ Δ lend(right,left): answer",
        "Δ lend(right,left): answer → ■",
        "Δ lend(right,left): answer {v} → ■",
        "■ Δ lend(right,left): answer {v} → answer {v}",
        "v:=lend(right,left)\n│ ■ answer {v}",
    ] {
        let source = entry.replace("forward lend(right,left)", body);
        formatted_calls(&source, extra);
        let explicit = source.replace("■ auto", "■ answer {value:&key}");
        refused_rs29(&explicit, extra, "W9", "origin");
    }
    let hidden = entry
        .replace(
            "forward lend(right,left)",
            "v:=capture lend(right,left)\n│ ■ ▾v",
        )
        .replace("■ auto", "■ answer {value:&key ∈ right}");
    refused_rs29(&hidden, extra, "T6", "borrow");
}

#[test]
fn a_parameter_named_like_the_hidden_variant_receiver_keeps_its_position_rs61() {
    let spare = "pub struct spare {}";
    let entry = "struct key {x:u32}

control lend(a:&key,_self:&key) ■ answer {value:&key ∈ _self}
│ ■ answer {_self}
╵

control observe(left:&key,right:&key) ■ auto
│ Δ lend(right,left): answer {value}
│ ■ answer {value}
╵

pub control sample() ■ answer {n:u32}
│ left:=key {7}
│ right:=key {13}
│ Δ observe(left,right): answer {v}
│ ■ answer {v.x}
╵";
    formatted_calls(entry, spare);
    let pass = entry.replace(
        "Δ lend(right,left): answer {value}\n│ ■ answer {value}",
        "forward lend(right,left)",
    );
    formatted_calls(&pass, spare);
    refused_rs29(
        &pass.replace("∈ _self", "∈ missing"),
        spare,
        "T4",
        "missing",
    );
}

#[test]
fn auto_gives_the_view_parameter_itself_as_the_origin_of_an_item_rs61() {
    let spare = "pub struct spare {}";
    let entry = "view struct cursor {values:&[u32], at:usize}

control next(step:&~cursor) ■ found {value:&u32 ∈ step.*} │ finished
│ ? step.at ≥ len(step.values) → ■ finished
│ value:&u32 := step.values[step.at]
│ step.at ← step.at + 1
│ ■ found {value}
╵

control visit(it:&~cursor) ■ auto
│ forward next(~it)
╵

pub control sample() ■ answer {n:u32}
│ v:[u32]:=[7,12]
│ ~c:=cursor {&v,0}
│ Δ visit(~c): found {x} │ finished → ■ answer {93}
│ ■ answer {x}
╵";
    for body in [
        "Δ next(~it): found {x} → ■ found {x} │ finished → ■ finished",
        "forward next(~it)",
        "■ Δ next(~it): found │ finished",
        "Δ next(~it): found → ■ │ finished → ■",
    ] {
        let source = entry.replace("forward next(~it)", body);
        formatted_calls(&source, spare);
        let files = module_pair_rs29(&source, spare, "");
        let core = surface::elaborate_with_files("entry.rails", &mut read_from_send(&files))
            .unwrap()
            .closed_program()
            .unwrap()
            .print();
        let visit = core
            .lines()
            .find(|line| line.starts_with("control visit("))
            .unwrap();
        assert!(visit.contains("∈ it") && !visit.contains("it.*"), "{visit}");
        refused_rs29(&source.replace("step.*", "absent.*"), spare, "T4", "absent");
    }
}

#[test]
fn the_unchanged_arm_keeps_the_loan_of_a_mutable_view_binder_rs61() {
    let spare = "pub struct spare {}";
    let entry = "view struct lens {item:&key}

struct key {x:u32}

control lend(a:&key,b:&key) ■ answer {value:lens ∈ a}
│ ■ answer {lens {a}}
╵

control observe(left:&key,right:&key) ■ auto
│ Δ lend(right,left): answer {~v} → ■
╵

pub control sample() ■ answer {n:u32}
│ left:=key {13}
│ right:=key {7}
│ Δ observe(left,right): answer {v}
│ ■ answer {v.item.x}
╵";
    formatted_calls(entry, spare);
    let loan = entry
        .replace("value:lens", "value:&key")
        .replace("lens {a}", "a")
        .replace("v.item.x", "v.x");
    refused_rs29(&loan, spare, "W8", "cannot be declared mutable");
}

#[test]
fn infer_the_forwarded_method_against_each_bound_before_specializing_rs60() {
    let extra = "pub struct spare {}";
    let entry = "trait type_a
│ control read(s:&self) ■ answer {n:u32}
╵

trait type_b
│ control read(s:&self) ■ answer {n:u32}
╵

struct key {x:u32}

implement type_a for key
│ control read(s:&self) ■ answer {n:u32}
│ │ ■ answer {11}
│ ╵
╵

implement type_b for key
│ control read(s:&self) ■ answer {n:u32}
│ │ ■ answer {7}
│ ╵
╵

control alpha<a:type_a,b:type_b>(k:&a,z:&b) ■ auto
│ forward watch(k,z)
╵

control watch<t:type_a,u:type_b>(k:&t,z:&u) ■ auto
│ forward z.read()
╵

pub control sample() ■ answer {n:u32}
│ k:= key {7}
│ z:= key {4}
│ forward alpha(k,z)
╵";
    let cycle = entry.replace("forward z.read()", "forward alpha(k,z)");
    refused_rs29(&cycle, extra, "G3", "reaches itself");
    for order in ["t:type_a,u:type_b", "u:type_b,t:type_a"] {
        let source = entry.replace("t:type_a,u:type_b", order);
        for body in [
            "forward z.read()",
            "Δ z.read(): answer {v}\n│ ■ answer {v}",
            "v := z.read()\n│ ■ answer {v}",
        ] {
            let program = source.replace("forward z.read()", body);
            formatted_calls(&program, extra);
            refused_rs29(
                &program.replace("z.read()", "z.missing()"),
                extra,
                "U12",
                "missing",
            );
        }
    }
}

#[test]
fn an_inferred_field_reopens_each_data_instance_around_an_associated_type_rs60() {
    let extra = "pub struct spare {}";
    let entry = "struct wrap<t> {item:t}

trait access
│ type item
│ control read(s:&self) ■ answer {n:wrap<wrap<item>>}
╵

struct key {x:u32}

implement access for key
│ type item := u32
│ control read(s:&key) ■ answer {n:wrap<wrap<u32>>}
│ │ value: wrap<wrap<u32>> := wrap {wrap {s.x}}
│ │ ■ answer {value}
│ ╵
╵

control alpha<t:access>(k:&t) ■ answer {n:wrap<wrap<t.item>>}
│ forward k.read()
╵

control omega<u:access>(v:&u) ■ auto
│ forward alpha(v)
╵

pub control sample() ■ answer {n:u32}
│ k:= key {7}
│ Δ omega(k): answer {v}
│ ■ answer {v.item.item}
╵";
    for contract in ["answer {n:wrap<wrap<t.item>>}", "auto"] {
        let program = entry.replace("answer {n:wrap<wrap<t.item>>}", contract);
        formatted_calls(&program, extra);
        // Keep both instances when the caller uses the same names
        // for its trait, records and controls. The local value is
        // eleven and the one in the library is seven.
        let library = program.replace("read(", "clone(");
        let caller = library.replace("key {7}", "key {11}").replace(
            "■ answer {v.item.item}",
            "? v.item.item ≠ 11 → ■ answer {98}\n│ forward unit.sample()",
        );
        done_and_accepted_rs29(&caller, &library);
        formatted_calls(&caller, &library);
        refused_rs29(
            &caller,
            &library.replace("k.clone()", "k.absent()"),
            "U12",
            "absent",
        );
        refused_rs29(
            &program.replace("type item := u32", "type missing := u32"),
            extra,
            "U25",
            "missing",
        );
        refused_rs29(
            &program.replace("│ type item := u32\n", ""),
            extra,
            "U25",
            "item",
        );
    }
}

#[test]
fn generic_inference_keeps_the_forwarded_receiver_as_an_origin_rs60() {
    let extra = "pub struct spare {}";
    let entry = "trait access
│ type item
│ control read(s:&self) ■ answer {n:&self ∈ s}
╵

struct key {x:u32}

implement access for key
│ type item := u32
│ control read(s:&key) ■ answer {n:&key ∈ s}
│ │ ■ answer {s}
│ ╵
╵

control alpha<t:access>(k:&t) ■ auto
│ forward k.read()
╵

control omega<u:access>(v:&u) ■ auto
│ forward alpha(v)
╵

pub control sample() ■ answer {n:u32}
│ k:= key {7}
│ Δ omega(k): answer {v}
│ ■ answer {v.x}
╵";
    formatted_calls(entry, extra);
    let explicit = entry.replace(
        "■ auto\n│ forward alpha(v)",
        "■ answer {n:&u ∈ v}\n│ forward alpha(v)",
    );
    formatted_calls(&explicit, extra);
    refused_rs29(&explicit.replace("∈ v", "∈ wrong"), extra, "T4", "wrong");
}

#[test]
fn the_type_of_a_capture_can_name_the_imported_control_rs62() {
    let entry = "control unpack(x: outcome<unit.signal>) ■ answer {n:u32}
│ Δ ▾x: answer {n}
│ ■ answer {n}
╵

pub control sample() ■ answer {n:u32}
│ x := capture unit.signal(7)
│ forward unpack(▾x)
╵";
    let library = "pub control signal(n:u32) ■ answer {n:u32}
│ ■ answer {n}
╵";
    assert!(formatted_calls(entry, library).contains("outcome<unit.signal>"));
    let same = format!("pub outcome signal: answer {{n:u32}}\n\n{library}");
    done_and_accepted_rs29(entry, &same);
    let renamed = library.replace("control signal(", "control different(");
    let different = format!("pub outcome signal: answer {{n:u32}}\n\n{renamed}");
    let other = entry.replace("capture unit.signal(", "capture unit.different(");
    refused_rs29(&other, &different, "C1", "has the type outcome");
}

#[test]
fn the_import_of_a_captured_type_checks_kind_and_visibility_rs62() {
    let entry = "struct packet {inbox: outcome<unit.signal>}

pub control sample() ■ answer {n:u32}
│ ■ answer {7}
╵";
    for library in [
        "pub outcome signal: answer {n:u32}",
        "pub control signal(n:u32) ■ answer {n:u32}\n│ ■ answer {n}\n╵",
    ] {
        done_and_accepted_rs29(entry, library);
        refused_rs29(
            entry,
            library.trim_start_matches("pub "),
            "U22",
            "is not `pub`",
        );
    }
    refused_rs29(
        entry,
        "pub struct signal {n:u32}",
        "U22",
        "where an outcome or a control is expected",
    );
    refused_rs29(
        entry,
        "pub outcome other: answer",
        "U22",
        "has no declaration `signal`",
    );
    let unbound = entry.replace("unit.signal", "absent.signal");
    refused_rs29(
        &unbound,
        "pub outcome signal: answer",
        "C1",
        "is not a declared outcome or control",
    );
    let extra = entry.replace("unit.signal", "unit.part.signal");
    refused_rs29(
        &extra,
        "pub outcome signal: answer",
        "U22",
        "names no declaration",
    );
}

#[test]
fn the_type_of_an_imported_capture_survives_a_variant_and_an_erased_argument_rs62() {
    let caller = "variant slot: waiting {x:outcome < unit . signal >} │ empty

struct tag<t> {v:u32}

struct packet {inbox:tag<outcome<unit.signal>>}

pub control sample() ■ answer {n:u32}
│ r := capture unit.signal(7)
│ s := slot.waiting {▾r}
│ Δ ▾s: waiting {v} │ empty → ■ answer {0}
│ Δ ▾v: answer {n}
│ ■ answer {n}
╵";
    let library = "pub struct signal {n:u32}

pub control signal(n:u32) ■ answer {n:u32}
│ ■ answer {n}
╵";
    let printed = formatted_calls(caller, library);
    assert_eq!(
        printed.matches("outcome<unit.signal>").count(),
        2,
        "{printed}"
    );
    let missing = caller.replace("tag<outcome<unit.signal>>", "tag<outcome<unit.absent>>");
    refused_rs29(&missing, library, "U22", "has no declaration `absent`");
    let library = library.replace("pub control", "control");
    refused_rs29(caller, &library, "U22", "is not `pub`");
}

#[test]
fn the_unpacked_fields_of_a_given_instance_have_their_declared_types_rs65() {
    let source = "control signal(n:u32) ■ answer {n:u32}
│ ■ answer {n}
╵

struct packet<t> {v:t}

pub control sample() ■ answer {n:u32}
│ r := capture signal(7)
│ p:packet<outcome<signal>> := packet {▾r}
│ packet {v} := ▾p
│ Δ ▾v: answer {n}
│ ■ answer {n}
╵";
    let blank = "pub struct other {v:u32}";
    formatted_calls(source, blank);
    refused_rs29(
        &source.replace(":= ▾p", ":= p"),
        blank,
        "U11",
        "requires the move mark",
    );
    let caller = source
        .replace("struct packet<t> {v:t}\n\n", "")
        .replace("packet", "unit.packet");
    let library = "pub struct packet<t> {v:t}";
    formatted_calls(&caller, library);
    refused_rs29(
        &caller.replace(":= ▾p", ":= p"),
        library,
        "U11",
        "requires the move mark",
    );
}

#[test]
fn unpacking_before_a_forward_requires_the_mark_even_without_a_decision_rs65() {
    let entry = "control signal(n:u32) ■ answer {n:u32}
│ ■ answer {n}
╵

control decode(v:outcome<signal>) ■ answer {n:u32}
│ Δ ▾v: answer {n}
│ ■ answer {n}
╵

pub control sample() ■ answer {n:u32}
│ r := capture signal(7)
│ p:unit.packet<outcome<signal>> := unit.packet {▾r}
│ unit.packet {v} := p
│ forward decode(▾v)
╵";
    let lib = "pub struct packet<t> {v:t}";
    refused_rs29(entry, lib, "U11", "requires the move mark");
    done_and_accepted_rs29(&entry.replace(":= p\n", ":= ▾p\n"), lib);
}

#[test]
fn a_generic_packet_unpacks_at_the_kind_of_its_argument_rs65() {
    let entry = "control signal(n:u32) ■ answer {n:u32}
│ ■ answer {n}
╵

struct packet<t> {v:t}

struct wrapper {v:packet<outcome<signal>>}

pub control sample() ■ answer {n:u32}
│ a:packet<u32> := packet {u32(7)}
│ packet {n} := a
│ r := capture signal(n)
│ b := wrapper {packet {▾r}}
│ wrapper {c} := ▾b
│ packet {v} := ▾c
│ Δ ▾v: answer {x}
│ ■ answer {x}
╵";
    let blank = "pub struct other {v:u32}";
    formatted_calls(entry, blank);
    refused_rs29(
        &entry.replace(":= a\n", ":= ▾a\n"),
        blank,
        "U11",
        "only written when moving",
    );
    refused_rs29(
        &entry.replace(":= ▾c", ":= c"),
        blank,
        "U11",
        "requires the move mark",
    );
}

#[test]
fn the_fields_of_an_inferred_packet_still_need_the_move_mark_rs65() {
    let source = "control signal(n:u32) ■ answer {n:u32}
│ ■ answer {n}
╵

pub control sample() ■ answer {n:u32}
│ r := capture signal(7)
│ p := unit.packet {▾r}
│ unit.packet {v} := ▾p
│ Δ ▾v: answer {n}
│ ■ answer {n}
╵";
    let library = "pub struct packet<t> {v:t}";
    formatted_calls(source, library);
    let literal = source.replace(
        "p := unit.packet {▾r}\n│ unit.packet {v} := ▾p",
        "unit.packet {v} := unit.packet {▾r}",
    );
    formatted_calls(&literal, library);
    refused_rs29(
        &source.replace(":= ▾p", ":= p"),
        library,
        "U11",
        "requires the move mark",
    );
    refused_rs29(
        &source.replace("▾r", "r"),
        library,
        "U11",
        "requires the move mark",
    );
}

#[test]
fn the_inferred_packet_and_the_generic_callee_use_the_marks_at_their_own_sites_rs65() {
    let source = "struct packet<t> {v:t}

control signal(n:u32) ■ answer {n:u32}
│ ■ answer {n}
╵

control decode(v:outcome<signal>) ■ answer {n:u32}
│ Δ ▾v: answer {n}
│ ■ answer {n}
╵

control unpack<t>(p:packet<t>) ■ result {v:t}
│ packet {v} := p
│ ■ result {v}
╵

pub control sample() ■ answer {n:u32}
│ r := capture signal(7)
│ p := packet {▾r}
│ packet {v} := ▾p
│ q := packet {▾v}
│ Δ unpack(▾q): result {w}
│ forward decode(▾w)
╵";
    let spare = "pub struct ignored {n:u32}";
    formatted_calls(source, spare);
    refused_rs29(
        &source.replace(":= ▾p", ":= p"),
        spare,
        "U11",
        "requires the move mark",
    );
    refused_rs29(
        &source.replace("unpack(▾q)", "unpack(q)"),
        spare,
        "U11",
        "requires the move mark",
    );
}

#[test]
fn nested_packet_literals_carry_the_inner_result_type_rs65() {
    let source = "control signal(n:u32) ■ answer {n:u32}
│ ■ answer {n}
╵

pub control sample() ■ answer {n:u32}
│ r := capture signal(7)
│ p := unit.parcel {unit.packet {▾r}}
│ unit.parcel {q} := ▾p
│ unit.packet {v} := ▾q
│ Δ ▾v: answer {n}
│ ■ answer {n}
╵";
    let library = "pub struct packet<t> {v:t}

pub struct parcel<t> {v:t}";
    formatted_calls(source, library);
    let literal = source.replace(
        "p := unit.parcel {unit.packet {▾r}}\n│ unit.parcel {q} := ▾p",
        "unit.parcel {q} := unit.parcel {unit.packet {▾r}}",
    );
    formatted_calls(&literal, library);
    for name in ["p", "q"] {
        refused_rs29(
            &source.replace(&format!(":= ▾{name}"), &format!(":= {name}")),
            library,
            "U11",
            "requires the move mark",
        );
    }
}

#[test]
fn an_inferred_field_from_a_loan_has_the_type_borrowed_rs65() {
    let source = "view struct reader {n:&u32}

control unpack(input:&u32) ■ answer {n:u32}
│ p := unit.packet {input}
│ unit.packet {n} := p
│ ■ answer {n}
╵

pub control sample() ■ answer {n:u32}
│ ~x:u32 := 7
│ forward unpack(x)
╵";
    let library = "pub struct packet<t> {v:t}";
    let write = source
        .replace("input:&u32", "input:&~u32")
        .replace("unpack(x)", "unpack(~x)");
    let view = source
        .replace("input:&u32", "input:reader")
        .replace("{input}", "{input.n}")
        .replace("unpack(x)", "unpack(reader {x})");
    for entry in [source, &write, &view] {
        formatted_calls(entry, library);
        refused_rs29(
            &entry.replace(":= p\n", ":= ▾p\n"),
            library,
            "U11",
            "only written when moving",
        );
    }
}

#[test]
fn the_inferred_packet_uses_the_element_type_inside_containers_rs65() {
    let source = "control read(x:&u32) ■ answer {n:u32}
│ ■ answer {x}
╵

control unwrap(input:&u32) ■ answer {n:u32}
│ p := unit.packet {[input]}
│ unit.packet {v} := p
│ ? len(v) ≠ 1 → ■ answer {0}
│ forward read(v[0])
╵

pub control sample() ■ answer {n:u32}
│ ~x:u32 := 7
│ forward unwrap(x)
╵";
    let library = "pub struct packet<t> {v:t}

pub struct holder<t> {item:t}";
    let single = source.replace("│ ? len(v) ≠ 1 → ■ answer {0}\n", "");
    let vector = source
        .replace("[input]", "[unit.holder {input}]")
        .replace("v[0]", "v[0].item");
    let boxed = single
        .replace("[input]", "box(unit.holder {input})")
        .replace("v[0]", "v.item");
    let cell = single
        .replace("[input]", "cell(unit.holder {input})")
        .replace(
            "forward read(v[0])",
            "m := contents(v)\n│ forward read(m.item)",
        );
    for entry in [source, &vector, &boxed, &cell] {
        let write = entry
            .replace("input:&u32", "input:&~u32")
            .replace("unwrap(x)", "unwrap(~x)");
        for text in [entry, &write] {
            let temporary = text.replace("p := unit.packet {", "s := ").replace(
                "}\n│ unit.packet {v}",
                "\n│ p := unit.packet {s}\n│ unit.packet {v}",
            );
            for form in [text, &temporary] {
                formatted_calls(form, library);
                refused_rs29(
                    &form.replace(":= p\n", ":= ▾p\n"),
                    library,
                    "U11",
                    "only written when moving",
                );
            }
        }
    }
}

#[test]
fn vector_elements_read_borrowed_integers_in_value_position_rs67() {
    let source = "control take_input(input:&~u32) ■ answer {n:u32}
│ v := [input]
│ ? len(v) ≠ 1 → ■ answer {0}
│ ■ answer {v[0]}
╵

pub control sample() ■ answer {n:u32}
│ ~n:u32 := 7
│ forward take_input(~n)
╵";
    let library = "pub struct ignored {n:u32}";
    let second = source
        .replace("[input]", "[0, input]")
        .replace("≠ 1", "≠ 2")
        .replace("v[0]", "v[1]");
    let nested = source.replace("[input]", "[[input]]").replace(
        "■ answer {v[0]}",
        "? len(v[0]) ≠ 1 → ■ answer {0}\n│ ■ answer {v[0][0]}",
    );
    let branch = source.replace("[input]", "[? input = 0 → input │ input]");
    for (entry, ty) in [
        (source, "[u32]"),
        (&second, "[u32]"),
        (&nested, "[[u32]]"),
        (&branch, "[u32]"),
    ] {
        let read = entry
            .replace("&~u32", "&u32")
            .replace("take_input(~n)", "take_input(n)");
        for text in [entry, &read] {
            formatted_calls(text, library);
            formatted_calls(&text.replace("v :=", &format!("v:{ty} :=")), library);
        }
    }
    let loan = source.replace("[input]", "[~input]");
    refused_rs29(&loan, library, "W6", "a vector holds no borrow");
    refused_rs29(
        &loan.replace("v :=", "v:[u32] :="),
        library,
        "U11",
        "only written for",
    );
}

#[test]
fn the_generic_variant_constructor_gives_the_decision_its_payload_type_rs66() {
    fn stuck_and_rejected(entry: &str, library: &str) {
        let files = module_pair_rs29(entry, library, "//! run sample() => stuck X2 E-Var");
        let run = script::check_surface_with_files(
            "entry.rails",
            &files[0].1,
            &mut read_from_send(&files),
        );
        assert!(run.failures.is_empty(), "{:?}", run.failures);
        assert_eq!(run.runs, 1);
        assert_eq!(
            run.stuck.iter().map(String::as_str).collect::<Vec<_>>(),
            ["X2 E-Var"]
        );
        let program = surface::elaborate_with_files("entry.rails", &mut read_from_send(&files))
            .unwrap()
            .resolve()
            .unwrap();
        let error = check::check(&program).expect_err("moved a captured result out of a borrow");
        assert_eq!(error.clause, "O3", "{error}");
    }
    let entry = "control signal(n:u32) ■ answer {n:u32}
│ ■ answer {n}
╵

control decode(v:outcome<signal>) ■ answer {n:u32}
│ Δ ▾v: answer {n}
│ ■ answer {n}
╵

pub control sample() ■ answer {n:u32}
│ r := capture signal(7)
│ q := unit.packet.full {▾r}
│ Δ ▾q: full {v} │ empty → ■ answer {0}
│ forward decode(▾v)
╵";
    let library = "pub variant packet<t>: full {v:t} │ empty";
    for source in [
        entry.to_owned(),
        entry.replace("q :=", "q:unit.packet<outcome<signal>> :="),
    ] {
        formatted_calls(&source, library);
        let decide = source.replace("forward decode(▾v)", "Δ ▾v: answer {n}\n│ ■ answer {n}");
        formatted_calls(&decide, library);
        stuck_and_rejected(&source.replace("Δ ▾q:", "Δ q:"), library);
        refused_rs29(
            &source.replace("{▾r}", "{r}"),
            library,
            "U11",
            "requires the move mark",
        );
    }
}

const SPARE: &str = "pub struct spare {x: u32}";

/// The message that refuses `entry`, if one does.
fn resolved(entry: &str) -> Result<(), String> {
    let files = module_pair_rs29(entry, SPARE, "");
    surface::elaborate_with_files("entry.rails", &mut read_from_send(&files))
        .map_err(|error| error.to_string())
        .and_then(|elaborated| elaborated.resolve().map_err(|error| error.to_string()))
        .map(|_| ())
}

fn printed(entry: &str, library: &str) -> String {
    let files = module_pair_rs29(entry, library, "");
    let elaborated =
        surface::elaborate_with_files("entry.rails", &mut read_from_send(&files)).unwrap();
    elaborated.closed_program().unwrap().print()
}

fn c_header(entry: &str, library: &str) -> String {
    let files = module_pair_rs29(entry, library, "");
    let elaborated =
        surface::elaborate_with_files("entry.rails", &mut read_from_send(&files)).unwrap();
    villanelle_v2::codegen::emit_c_header(&elaborated.resolve().unwrap(), 64)
}

/// [U24] The type of a value inside a constructor decides what `p.v` is, so each
/// of these decisions needs it.
#[test]
fn the_type_of_a_value_in_a_constructor_is_known_at_a_decision_u24() {
    done_and_accepted_rs29(
        "copy variant light: on │ off

struct pack<t> {v: t}

copy struct row {b: bool, l: light}

pub control sample() ■ answer {n: u32}
│ r := row {true, light.on}
│ p := pack {r.l}
│ Δ p.v: on → ■ answer {7} │ off → ■ answer {9}
╵",
        SPARE,
    );
    done_and_accepted_rs29(
        "copy variant light: on │ off

struct pack<t> {v: t}

copy struct row {b: bool, l: light}

pub control sample() ■ answer {n: u32}
│ r := box(row {true, light.on})
│ p := pack {r.l}
│ Δ p.v: on → ■ answer {7} │ off → ■ answer {9}
╵",
        SPARE,
    );
    done_and_accepted_rs29(
        "copy variant light: on │ off

struct pack<t> {v: t}

pub control sample() ■ answer {n: u32}
│ r: [light] := [light.on]
│ p := pack {r[0]}
│ Δ p.v: on → ■ answer {7} │ off → ■ answer {9}
╵",
        SPARE,
    );
    done_and_accepted_rs29(
        "copy variant light: on │ off

struct pack<t> {v: t}

pub control sample() ■ answer {n: u32}
│ r := box([light.on])
│ p := pack {r[0]}
│ Δ p.v: on → ■ answer {7} │ off → ■ answer {9}
╵",
        SPARE,
    );
    done_and_accepted_rs29(
        "copy variant light: on │ off

struct pack<t> {v: t}

pub control sample() ■ answer {n: u32}
│ c: cell<light> := cell(light.on)
│ p := pack {contents(c)}
│ Δ p.v: on → ■ answer {7} │ off → ■ answer {9}
╵",
        SPARE,
    );
    done_and_accepted_rs29(
        "copy variant light: on │ off

struct pack<t> {v: t}

pub control sample() ■ answer {n: u32}
│ a: u32 := 7
│ p := ? a > 3 → pack {light.on} │ pack {light.off}
│ Δ p.v: on → ■ answer {7} │ off → ■ answer {9}
╵",
        SPARE,
    );
}

/// [W16] A cell is found in the instance that a captured outcome holds, and
/// in the key or the value of a map that a template stores.
#[test]
fn a_trait_finds_the_cell_of_an_instance_w16() {
    refused_rs29(
        "variant lamp<t>: on {c: cell<t>} │ off

control make() ■ made {v: lamp<u32>}
│ ■ made {lamp.off}
╵

trait keeper
│ control keep(with: &self, m: outcome<make>) ■ kept
╵

pub control sample() ■ answer {n: u32}
│ ■ answer {7}
╵",
        SPARE,
        "W16",
        "which holds a cell",
    );
    refused_rs29(
        "struct lamp<t> {c: cell<t>}

control make() ■ made {v: lamp<u32>}
│ ■ made {lamp {cell(3)}}
╵

trait keeper
│ control keep(with: &self, m: outcome<make>) ■ kept
╵

pub control sample() ■ answer {n: u32}
│ ■ answer {7}
╵",
        SPARE,
        "W16",
        "which holds a cell",
    );
    refused_rs29(
        "trait keeper
│ control keep(with: &self, m: u32 ⇀ cell<u32>) ■ kept
╵

pub control sample() ■ answer {n: u32}
│ ■ answer {7}
╵",
        SPARE,
        "W16",
        "which holds a cell",
    );
    refused_rs29(
        "struct store<t> {m: u32 ⇀ t}

trait keeper
│ control keep(with: &self, m: store<cell<u32>>) ■ kept
╵

pub control sample() ■ answer {n: u32}
│ ■ answer {7}
╵",
        SPARE,
        "W16",
        "which holds a cell",
    );
    refused_rs29(
        "struct store<t> {m: t ⇀ u32}

trait keeper
│ control keep(with: &self, m: store<cell<u32>>) ■ kept
╵

pub control sample() ■ answer {n: u32}
│ ■ answer {7}
╵",
        SPARE,
        "W16",
        "which holds a cell",
    );
}

/// [U25] The levels that a written type adds count wherever `self`, or a name
/// for it, stands in the type.
#[test]
fn an_associated_type_counts_the_levels_of_the_implementing_type_u25() {
    refused_rs29("struct wrap<t> {v: t}

struct seed {n: u32}

trait shaped
│ type a
╵

implement shaped for wrap<wrap<wrap<wrap<wrap<wrap<wrap<wrap<wrap<wrap<wrap<wrap<wrap<wrap<wrap<wrap<wrap<wrap<wrap<wrap<wrap<wrap<wrap<wrap<wrap<wrap<wrap<wrap<wrap<wrap<wrap<wrap<wrap<wrap<wrap<wrap<wrap<wrap<wrap<wrap<seed>>>>>>>>>>>>>>>>>>>>>>>>>>>>>>>>>>>>>>>>
│ type a := [[[[[[[[[[[[[[[[[[[[[[[[[[[[[[self]]]]]]]]]]]]]]]]]]]]]]]]]]]]]]
╵

pub control sample() ■ answer {n: u32}
│ ■ answer {7}
╵", SPARE, "U25", "more than 64 levels");
    refused_rs29("struct wrap<t> {v: t}

struct seed {n: u32}

trait shaped
│ type a
│ type b
╵

implement shaped for wrap<wrap<wrap<wrap<wrap<wrap<wrap<wrap<wrap<wrap<wrap<wrap<wrap<wrap<wrap<wrap<wrap<wrap<wrap<wrap<wrap<wrap<wrap<wrap<wrap<wrap<wrap<wrap<wrap<wrap<wrap<wrap<wrap<wrap<wrap<wrap<wrap<wrap<wrap<wrap<seed>>>>>>>>>>>>>>>>>>>>>>>>>>>>>>>>>>>>>>>>
│ type a := self
│ type b := [[[[[[[[[[[[[[[[[[[[[[[[[[[[[[a]]]]]]]]]]]]]]]]]]]]]]]]]]]]]]
╵

pub control sample() ■ answer {n: u32}
│ ■ answer {7}
╵", SPARE, "U25", "more than 64 levels");
    refused_rs29("struct seed {n: u32}

trait shaped
│ type a
│ type b
╵

implement shaped for seed
│ type a := [[[[[[[[[[[[[[[[[[[[[[[[[[[[[[[[[[[[[[[[[[[[[[[[[[[[[[[[[[[[[[[u32]]]]]]]]]]]]]]]]]]]]]]]]]]]]]]]]]]]]]]]]]]]]]]]]]]]]]]]]]]]]]]]
│ type b := [[a]]
╵

pub control sample() ■ answer {n: u32}
│ ■ answer {7}
╵", SPARE, "U25", "more than 64 levels");
}

/// [U25] An associated type is checked as an instance even where no signature
/// uses it, and a struct can have the name `self`.
#[test]
fn an_unused_associated_type_is_still_a_type_u25() {
    refused_rs29(
        "struct table<k> {m: k ⇀ u32}

struct seed {n: u32}

trait shaped
│ type a
╵

implement shaped for seed
│ type a := table<f64>
╵

pub control sample() ■ answer {n: u32}
│ ■ answer {7}
╵",
        SPARE,
        "C1",
        "holds a float",
    );
    refused_rs29(
        "struct pack<t> {v: t}

struct seed {n: u32}

trait shaped
│ type a
╵

implement shaped for seed
│ type a := pack<u32, u32>
╵

pub control sample() ■ answer {n: u32}
│ ■ answer {7}
╵",
        SPARE,
        "U24",
        "takes 1 types, and 2 are given",
    );
    refused_rs29(
        "view struct look {v: &u32}

struct pack<t> {v: u32}

struct seed {n: u32}

trait shaped
│ type a
╵

implement shaped for seed
│ type a := pack<pack<look>>
╵

pub control sample() ■ answer {n: u32}
│ ■ answer {7}
╵",
        SPARE,
        "W6",
        "may not occur inside a type argument",
    );
    refused_rs29(
        "struct pack<t> {v: [t]}

struct seed {n: u32}

trait shaped
│ type a
╵

implement shaped for seed
│ type a := pack<&u32>
╵

pub control sample() ■ answer {n: u32}
│ ■ answer {7}
╵",
        SPARE,
        "W6",
        "may not occur inside a type argument",
    );
    done_and_accepted_rs29(
        "struct pack<t> {v: t}

struct seed {n: u32}

trait shaped
│ type a
│ type b
│ control give(with: &self) ■ got {v: b}
│ control take(with: &self, x: a) ■ got {v: b}
╵

implement shaped for seed
│ type a := pack<u32>
│ type b := pack<a>
│ control give(with: &seed) ■ got {v: pack<pack<u32>>}
│ │ ■ got {pack {pack {with.n}}}
│ ╵
│ control take(with: &seed, x: pack<u32>) ■ got {v: pack<pack<u32>>}
│ │ ■ got {pack {x}}
│ ╵
╵

control use<t: shaped>(s: &t, x: t.a) ■ got {v: t.b}
│ Δ s.take(x): got {v}
│ ■ got {v}
╵

pub control sample() ■ answer {n: u32}
│ s := seed {7}
│ x: pack<u32> := pack {7}
│ Δ use(&s, x): got {v}
│ ■ answer {v.v.v}
╵",
        SPARE,
    );
    done_and_accepted_rs29(
        "struct pack<t> {v: t}

struct seed {n: u32}

trait shaped
│ type a
│ type b
│ control give(with: &self) ■ got {v: b}
╵

implement shaped for seed
│ type b := pack<a>
│ type a := pack<u32>
│ control give(with: &seed) ■ got {v: b}
│ │ x: a := pack {with.n}
│ │ ■ got {pack {x}}
│ ╵
╵

control use<t: shaped>(s: &t) ■ got {v: t.b}
│ forward s.give()
╵

pub control sample() ■ answer {n: u32}
│ s := seed {7}
│ Δ use(&s): got {v}
│ ■ answer {v.v.v}
╵",
        SPARE,
    );
    done_and_accepted_rs29(
        "struct self {v: u32}

trait shaped
│ control show(with: &self) ■ got {n: u32}
╵

implement shaped for self
│ control show(with: &self) ■ got {n: u32}
│ │ ■ got {with.v}
│ ╵
╵

control use<t: shaped>(s: &t) ■ got {n: u32}
│ forward s.show()
╵

pub control sample() ■ answer {n: u32}
│ s := self {7}
│ Δ use(&s): got {n}
│ ■ answer {n}
╵",
        SPARE,
    );
}

/// [U21] No statement takes the name of an import for a value, whatever form
/// it has.
#[test]
fn an_import_names_no_value_in_any_binder_u21() {
    refused_rs29(
        "pub control sample() ■ answer {n: u32}
│ unit ← 7
│ ■ answer {7}
╵",
        SPARE,
        "U21",
        "names an import and cannot name a value",
    );
    refused_rs29(
        "pub control sample() ■ answer {n: u32}
│ unit.x ← 7
│ ■ answer {7}
╵",
        SPARE,
        "U21",
        "names an import and cannot name a value",
    );
    refused_rs29(
        "copy struct row {n: u32}

trait source
│ control read(with: &self) ■ got {v: u32}
╵

implement source for row
│ control read(with: &self) ■ got {v: u32}
│ │ ■ got {with.n}
│ ╵
╵

control use<t: source>(s: &t) ■ answer {n: u32}
│ unit ← s.read()
│ ■ answer {7}
╵

pub control sample() ■ answer {n: u32}
│ s := row {7}
│ forward use(s)
╵",
        SPARE,
        "U21",
        "names an import and cannot name a value",
    );
    refused_rs29(
        "trait source
│ control read(with: &self) ■ got {v: u32}
╵

control use<t: source>(s: &t) ■ answer {n: u32}
│ unit := s.read()
│ ■ answer {7}
╵

pub control sample() ■ answer {n: u32}
│ ■ answer {7}
╵",
        SPARE,
        "U21",
        "names an import and cannot name a value",
    );
    refused_rs29(
        r#"boundary worker()
│ fault "abc"
╵
contingency(unit: string)
│ terminate
╵

pub control sample() ■ answer {n: u32}
│ supervise worker()
│ ■ answer {7}
╵"#,
        SPARE,
        "U21",
        "names an import and cannot name a value",
    );
}

/// [U12], [U22] `unit.len()` calls the function of the import, alone or within
/// an expression and with or without parentheses.
#[test]
fn a_method_spelling_calls_the_function_of_an_import_u22() {
    done_and_accepted_rs29(
        "pub control sample() ■ answer {n: u32}
│ n := unit.len() +% unit.clone() +% unit.count()
│ ■ answer {n}
╵",
        "pub function len(): u32 := 1

pub function clone(): u32 := 2

pub function count(): u32 := 4",
    );
    done_and_accepted_rs29(
        "pub control sample() ■ answer {n: u32}
│ n := 2 +% unit.clone()
│ ■ answer {n}
╵",
        "pub function len(): u32 := 1

pub function clone(): u32 := 5",
    );
    done_and_accepted_rs29(
        "pub control sample() ■ answer {n: u32}
│ n: u32 := unit.len() +% unit.clone()
│ ■ answer {n}
╵",
        "pub function len(): u32 := 3

pub function clone(): u32 := 4",
    );
    done_and_accepted_rs29(
        "pub control sample() ■ answer {n: u32}
│ Δ (unit.clone()): got {n}
│ ■ answer {n}
╵",
        "pub control clone() ■ got {n: u32}
│ ■ got {7}
╵",
    );
    done_and_accepted_rs29(
        "pub control sample() ■ answer {n: u32}
│ Δ ((unit).clone())
│ └ got {n}
│ ■ answer {n}
╵",
        "pub control clone() ■ got {n: u32}
│ ■ got {7}
╵",
    );
    done_and_accepted_rs29(
        "pub control sample() ■ answer {n: u32}
│ Δ (((unit).count())): got {n}
│ ■ answer {n}
╵",
        "pub control count() ■ got {n: u32}
│ ■ got {7}
╵",
    );
    done_and_accepted_rs29(
        "pub control sample() ■ answer {n: u32}
│ Δ (unit
│     .clone()): got {n}
│ ■ answer {n}
╵",
        "pub control clone() ■ got {n: u32}
│ ■ got {7}
╵",
    );
}

/// [U20], [U26] The place or the type that takes the result of a method belongs
/// to the file of the call.
#[test]
fn a_method_gives_its_result_to_a_place_of_its_own_file_u26() {
    done_and_accepted_rs29(
        "copy struct row {b: bool}

pub control sample() ■ answer {n: u32}
│ forward unit.bound()
╵",
        "copy struct row {n: u32}

trait source
│ control read(with: &self) ■ got {v: row}
╵

implement source for row
│ control read(with: &self) ■ got {v: row}
│ │ ■ got {row {with.n}}
│ ╵
╵

control use<t: source>(s: &t) ■ answer {n: u32}
│ v: row := s.read()
│ ■ answer {v.n}
╵

pub control bound() ■ answer {n: u32}
│ s := row {7}
│ forward use(s)
╵",
    );
    done_and_accepted_rs29(
        "pub control sample() ■ answer {n: u32}
│ forward unit.bound()
╵",
        "copy struct row {n: u32}

function first(): usize := 0

trait source
│ control read(with: &self) ■ got {v: u32}
╵

implement source for row
│ control read(with: &self) ■ got {v: u32}
│ │ ■ got {with.n}
│ ╵
╵

pub control bound() ■ answer {n: u32}
│ s := row {7}
│ forward use(s)
╵

control use<t: source>(s: &t) ■ answer {n: u32}
│ ~v: [u32] := [0]
│ v[first()] ← s.read()
│ ? len(v) = 0 → ■ answer {98}
│ ■ answer {v[0]}
╵",
    );
    done_and_accepted_rs29(
        "trait named
│ control name(with: &self) ■ got {n: u32}
╵

copy struct id {n: u32}

implement named for id
│ control name(with: &self) ■ got {n: u32}
│ │ ■ got {with.n}
│ ╵
╵

struct pack<t> {v: t}

control wrap<k: named>(m: k ⇀ u32, probe: &k) ■ made {p: pack<k ⇀ u32>, n: u32}
│ Δ probe.name(): got {n}
│ p := pack {m}
│ ■ made {p, n}
╵

pub control sample() ■ answer {n: u32}
│ m: id ⇀ u32 := ∅
│ i := id {7}
│ Δ wrap(m, i): made {p, n}
│ pack {inner} := p
│ ■ answer {n}
╵",
        SPARE,
    );
    done_and_accepted_rs29(
        "pub control sample() ■ answer {n: u32}
│ forward unit.bound()
╵",
        "copy variant lamp: green │ blue

trait pair
│ control one(with: &self) ■ answer {n: u32}
│ control two(with: &self) ■ answer {n: u32}
╵

copy struct seed {n: u32}

implement pair for seed
│ control one(with: &self) ■ answer {n: u32}
│ │ lamp := with.n
│ │ ■ answer {lamp}
│ ╵
│ control two(with: &self) ■ answer {n: u32}
│ │ x := lamp.green
│ │ Δ x
│ │ ├ green → ■ answer {7}
│ │ └ blue  → ■ answer {8}
│ ╵
╵

control use<t: pair>(s: &t) ■ answer {n: u32}
│ Δ s.one(): answer {m}
│ ? m ≠ 4 → ■ answer {99}
│ forward s.two()
╵

pub control bound() ■ answer {n: u32}
│ s := seed {4}
│ forward use(s)
╵",
    );
    done_and_accepted_rs29(
        "function unit__pick(x: u32): u32 := 1

function unit__pick_2(x: u32): u32 := 2

pub control sample() ■ answer {n: u32}
│ ? unit__pick(0) + unit__pick_2(0) ≠ 3 → ■ answer {99}
│ forward unit.bound()
╵",
        "function pick(x: u32): u32 := x

pub control bound() ■ answer {n: u32}
│ n := pick(7)
│ ■ answer {n}
╵",
    );
}

/// [W6] The view of one template is no type argument of another one.
#[test]
fn a_type_parameter_is_no_view_of_another_template_w6() {
    done_and_accepted_rs29(
        "struct pack<t> {v: t}

trait plain
│ control weigh(with: &self) ■ got {n: u32}
╵

copy struct seed {n: u32}

implement plain for seed
│ control weigh(with: &self) ■ got {n: u32}
│ │ ■ got {with.n}
│ ╵
╵

control count_all<v: iterator>(it: v) ■ done
│ ■ done
╵

control open<v: plain>(p: &pack<v>) ■ got {n: u32}
│ forward p.v.weigh()
╵

pub control sample() ■ answer {n: u32}
│ p := pack {seed {7}}
│ Δ open(p): got {n}
│ ■ answer {n}
╵",
        SPARE,
    );
}

/// [U27] A parameter that is called hides a built-in form of its name in its
/// own control only, and the refusals name it for what it is.
#[test]
fn a_callable_parameter_hides_a_name_in_its_own_control_u27() {
    done_and_accepted_rs29(
        "control find(count: (u32) → u32) ■ found {count: u32} ⇐ count > 0
│ ■ found {1}
╵

pub control sample() ■ answer {n: u32}
│ Δ find(y ↦ y): found {n}
│ ? n ≤ 0 → ■ answer {99}
│ ■ answer {n +% 6}
╵",
        SPARE,
    );
    done_and_accepted_rs29(
        "pub control sample() ■ answer {n: u32}
│ forward unit.bound()
╵",
        "function pick(x: u32): u32 := x +% 1

control one(pick: (u32) → u32) ■ got {n: u32}
│ ■ got {pick(3)}
╵

function two(x: u32): u32 := pick(x)

pub control bound() ■ answer {n: u32}
│ Δ one(x ↦ x): got {n}
│ m := two(n)
│ ■ answer {m +% 3}
╵",
    );
    refused_rs29(
        "control use(trim: (u32) → u32) ■ got {n: u32}
│ ■ got {trim.on}
╵

pub control sample() ■ answer {n: u32}
│ Δ use(x ↦ x): got {n}
│ ■ answer {n}
╵",
        SPARE,
        "W14",
        "has a callable type",
    );
    refused_rs29(
        "control use(trim: (u32) → u32) ■ got {n: u32}
│ a := trim(3)
│ ↻ look(i: u32 := 0)
│ ║ ? i = 3 → □ found {trim: i}
│ ║ ↑ look(i + 1)
│ ■ got {a}
╵

pub control sample() ■ answer {n: u32}
│ Δ use(x ↦ x): got {n}
│ ■ answer {7}
╵",
        SPARE,
        "W4",
        "differ in type or mutability",
    );
    refused_rs29(
        "function trim(x: u32): u32 := x

control use(trim: (u32) → u32) ■ got {n: u32} ⇐ n = old(trim)
│ ■ got {3}
╵

pub control sample() ■ answer {n: u32}
│ Δ use(x ↦ x): got {n}
│ ■ answer {n}
╵",
        SPARE,
        "W7",
        "to be an `&~` parameter",
    );
    refused_rs29(
        "control use(trim: (u32) → u32) ■ got {n: usize}
│ ■ got {trim.count()}
╵

pub control sample() ■ answer {n: u32}
│ Δ use(x ↦ x): got {n}
│ ■ answer {7}
╵",
        SPARE,
        "TK1",
        "requires a task set",
    );
}

/// [C1] A function and a control share one namespace, also where the name is
/// that of a built-in, and a type has its own.
#[test]
fn a_second_declaration_is_refused_under_a_built_in_name_c1() {
    refused_rs29(
        "function pick(x: u32): u32 := x

control pick(x: u32) ■ got {n: u32}
│ ■ got {x}
╵

pub control sample() ■ answer {n: u32}
│ ■ answer {7}
╵",
        SPARE,
        "C1",
        "`pick` is declared twice",
    );
    refused_rs29(
        "function give(x: u32): u32 := x

control give() ■ got {n: u32}
│ ■ got {4}
╵

pub control sample() ■ answer {n: u32}
│ ■ answer {7}
╵",
        SPARE,
        "C1",
        "`give` is declared twice",
    );
    refused_rs29(
        "function len(x: u32): u32 := x

control len() ■ got {n: u32}
│ ■ got {4}
╵

pub control sample() ■ answer {n: u32}
│ ■ answer {7}
╵",
        SPARE,
        "C1",
        "is declared twice",
    );
    refused_rs29(
        "control len() ■ got {n: u32}
│ ■ got {4}
╵

function len(x: u32): u32 := x

pub control sample() ■ answer {n: u32}
│ ■ answer {7}
╵",
        SPARE,
        "C1",
        "is declared twice",
    );
    refused_rs29(
        "struct x<t> {v: t}

struct x<t> {w: t}

pub control sample() ■ answer {n: u32}
│ ■ answer {7}
╵",
        SPARE,
        "C1",
        "type `x` is declared twice",
    );
    let entry = "function x<t>(v: t): t := v\n\nfunction x<t>(v: t): t := v\n\npub control sample() ■ answer {n: u32}\n│ ■ answer {7}\n╵";
    refused_rs29(entry, SPARE, "C1", "`x` is declared twice");
    let error = resolved(entry).expect_err("declared twice");
    assert!(!error.contains("type `x`"), "{error}");
    done_and_accepted_rs29(
        "control give() ■ got {n: u32}
│ ■ got {4}
╵

copy variant give: on │ off

pub control sample() ■ answer {n: u32}
│ l := give.on
│ Δ give(): got {n}
│ Δ l: on → ■ answer {n +% 3} │ off → ■ answer {99}
╵",
        SPARE,
    );
    done_and_accepted_rs29(
        "control lamp() ■ got {n: u32}
│ ■ got {4}
╵

copy variant lamp: on │ off

pub control sample() ■ answer {n: u32}
│ l := lamp.on
│ Δ lamp(): got {n}
│ Δ l: on → ■ answer {n +% 3} │ off → ■ answer {99}
╵",
        SPARE,
    );
    done_and_accepted_rs29(
        "pub control sample() ■ answer {n: u32}
│ l := unit.lamp.on
│ Δ unit.lamp(): got {n}
│ Δ l: on → ■ answer {n +% 3} │ off → ■ answer {99}
╵",
        "pub control lamp() ■ got {n: u32}
│ ■ got {4}
╵

pub copy variant lamp: on │ off",
    );
}

/// [C1] A constructor of a generic variant without fields can stand on either
/// side of a comparison.
#[test]
fn a_generic_constructor_is_compared_with_a_value_c1() {
    done_and_accepted_rs29(
        "variant maybe<t>: some {v: t} │ none

pub control sample() ■ answer {n: u32}
│ m: maybe<u32> := maybe.none
│ ? m = maybe.none → ■ answer {7}
│ ■ answer {99}
╵",
        SPARE,
    );
    done_and_accepted_rs29(
        "variant maybe<t>: some {v: t} │ none

pub control sample() ■ answer {n: u32}
│ m: maybe<u32> := maybe.none
│ ? maybe.none = m → ■ answer {7}
│ ■ answer {99}
╵",
        SPARE,
    );
}

/// [G3] An inferred contract gives a plain struct as it is and states what a
/// borrowed result of a built-in lives in.
#[test]
fn an_inferred_contract_states_the_origin_of_a_built_in_result_g3() {
    done_and_accepted_rs29(
        "copy struct row {n: u32}

control make<t>(x: &t) ■ auto
│ ■ got {row {7}}
╵

pub control sample() ■ answer {n: u32}
│ b: bool := true
│ Δ make(&b): got {r}
│ ■ answer {r.n}
╵",
        SPARE,
    );
    done_and_accepted_rs29(
        "control find(m: &[u8]) ■ auto
│ Δ as_text(m)
│ ├ text {value} → ■ got {value}
│ └ invalid      → ■ lost
╵

pub control sample() ■ answer {n: u32}
│ b: [u8] := [104, 105]
│ Δ find(&b)
│ ├ got {value} → ■ answer {? len(value) = 2 → 7 │ 9}
│ └ lost        → ■ answer {99}
╵",
        SPARE,
    );
}

/// [G13] The brackets of one expression do not count for the next.
#[test]
fn brackets_count_within_one_expression_g13() {
    let entry = |deep: usize| {
        format!(
            "pub control sample() ■ answer {{n: u32}}\n│ ~n: u32 := 7\n│ n ← (7)\n│ n ← (7)\n│ n ← {}7{}\n│ ■ answer {{n}}\n╵",
            "(".repeat(deep),
            ")".repeat(deep)
        )
    };
    done_and_accepted_rs29(&entry(1023), SPARE);
    refused_rs29(&entry(1025), SPARE, "G13", "more than 1024 brackets");
}

/// [U6], [U12], [U20] The formatter keeps the spelling of a call that another
/// spelling would send elsewhere.
#[test]
fn the_formatter_keeps_a_call_that_a_bound_or_a_control_names_u20() {
    let written = formatted_calls(
        "pub control sample() ■ answer {n: u32}
│ xs: [u32] := [1]
│ n := xs.len()
│ m := xs.clone()
│ ■ answer {7}
╵",
        SPARE,
    );
    assert!(written.contains("n := len(xs)"), "{written}");
    assert!(written.contains("m := clone(xs)"), "{written}");
    let written = formatted_calls(
        r#"control trim(xs: &[u32]) ■ got {n: usize}
│ ■ got {0}
╵

pub control sample() ■ answer {n: u32}
│ s := " a "
│ n := s.trim()
│ xs: [u32] := [1]
│ m := trim(xs)
│ ? n ≠ "a" ∨ m ≠ 0 → ■ answer {99}
│ ■ answer {7}
╵"#,
        SPARE,
    );
    // The bare call is the file's own (RS59), and the method the built-in one.
    assert!(written.contains("n := s.trim()"), "{written}");
    assert!(written.contains("m := trim(xs)"), "{written}");
    let written = formatted_calls(
        "trait sized
│ control trim(with: &self) ■ got {n: u32}
╵

control use<t: sized>(s: &t, text: &string) ■ answer {n: u32}
│ part := trim(text)
│ a := s.trim()
│ ? len(part) = 0 → ■ answer {a}
│ ■ answer {a}
╵

pub control sample() ■ answer {n: u32}
│ ■ answer {7}
╵",
        SPARE,
    );
    assert!(written.contains("trim(text)"), "{written}");
    let written = formatted_calls(
        "trait sized
│ control count(with: &self) ■ got {n: u32}
╵

async control use<t: sized>(s: &t) ■ answer {n: usize}
│ ~pool: tasks<work> := tasks()
│ n := count(pool)
│ Δ s.count(): got {m}
│ ↻ drain
│ ║ Δ await next pool: done → ↑ drain │ empty → □
│ ■ answer {n}
╵

async control work(x: u32) ■ done
│ ■ done
╵

pub control sample() ■ answer {n: u32}
│ ■ answer {7}
╵",
        SPARE,
    );
    assert!(written.contains("count(pool)"), "{written}");
}

/// [U26] The name that stands between a call and a place is no variable.
#[test]
fn a_result_on_its_way_to_a_place_has_an_immutable_name_u26() {
    let core = printed(
        "control only() ■ got {n: u32}
│ ■ got {7}
╵

pub control sample() ■ answer {n: u32}
│ ~x: u32 := 3
│ x ← only()
│ ■ answer {x}
╵",
        SPARE,
    );
    assert!(core.contains("x ← _v"), "{core}");
    assert!(!core.contains("~_v"), "{core}");
}

/// Errors come in the order of the names of the generic declarations.
#[test]
fn the_first_error_does_not_depend_on_the_order_of_the_templates() {
    let entry = "control zeta<t>(x: &t) ■ got {n: u32}
│ ■ got {true}
╵

control alpha<t>(x: &t) ■ got {n: u32}
│ ■ got {true}
╵

pub control sample() ■ answer {n: u32}
│ ■ answer {7}
╵";
    let files = module_pair_rs29(entry, SPARE, "");
    let report =
        script::check_surface_with_files("entry.rails", &files[0].1, &mut read_from_send(&files));
    assert_eq!(report.failures.len(), 1, "{:?}", report.failures);
    assert!(
        report.failures[0].contains("line 8: a bool stands where u32 is expected"),
        "{:?}",
        report.failures
    );
}

/// [W14] No bound could call a control of a trait that takes a callable
/// parameter, so the trait is refused (RS68).
#[test]
fn a_control_of_a_trait_takes_no_callable_rs68() {
    refused_rs29(
        "trait keeper
│ control keep(with: &self, f: (cell<u32>) → u32) ■ kept
╵

pub control sample() ■ answer {n: u32}
│ ■ answer {7}
╵",
        SPARE,
        "W14",
        "only a defined control takes a callable parameter",
    );
    refused_rs29(
        "trait keeper
│ control keep(with: &self, f: (u32) ■ made {c: cell<u32>}) ■ kept
╵

pub control sample() ■ answer {n: u32}
│ ■ answer {7}
╵",
        SPARE,
        "W14",
        "only a defined control takes a callable parameter",
    );
}

/// The accessor functions of a map have the names of the source, not those that
/// the reader chose for a variant or an outcome (oracle section 16.46).
#[test]
fn a_map_of_a_renamed_type_keeps_its_c_names_rs36() {
    let header = c_header(
        "pub control sample() ■ answer {n: u32}
│ ■ answer {7}
╵

copy variant lamp: on │ off

struct pack<t> {v: t}

control lamp(x: u32) ■ on │ off
│ ■ on
╵

pub control look(m: &u32 ⇀ pack<lamp>, l: lamp) ■ got {n: usize}
│ Δ l: on │ off
│ Δ lamp(3): on │ off
│ ■ got {len(m)}
╵",
        SPARE,
    );
    assert!(header.contains("map_u32_pack_27e8_lamp_27e9_"), "{header}");
    assert!(!header.contains("lamp_variant"), "{header}");
    let header = c_header(
        "pub control sample() ■ answer {n: u32}
│ ■ answer {7}
╵

control len(x: u32) ■ on │ off
│ ■ on
╵

pub control look(m: &u32 ⇀ outcome<len>) ■ got {n: u32}
│ ■ got {3}
╵",
        SPARE,
    );
    assert!(header.contains("map_u32_len"), "{header}");
    assert!(!header.contains("entry__len"), "{header}");
}

// The author's choice of 22 December 2026: in a bind or an assignment a control
// of the file comes before the built-in expression of its name, whichever that
// is. Inside a larger expression, and in another file, the built-in is meant.
#[test]
fn a_bind_calls_the_control_of_a_built_in_expression_s_name_rs59() {
    let entry = r#"control u32(n: u64) ■ made {n: u32}
│ ■ made {1}
╵

control f32(n: u64) ■ made {n: u32}
│ ■ made {2}
╵

control trim(t: &string) ■ made {n: u32}
│ ■ made {4}
╵

control is_scalar_boundary(t: &string, at: usize) ■ made {n: u32}
│ ■ made {8}
╵

pub control sample() ■ answer {n: u32}
│ big: u64 := 300
│ s := "  é "
│ a := u32(big)
│ b := f32(big)
│ c := trim(s)
│ d := is_scalar_boundary(s, 3)
│ ? a +% b +% c +% d ≠ 15 → ■ answer {90}
│ ~e: u32 := 0
│ e ← u32(big)
│ ? e ≠ 1 → ■ answer {91}
│ ? s.trim() ≠ "é" ∨ is_scalar_boundary(s, 3) → ■ answer {92}
│ ? e +% u32(big) ≠ 301 → ■ answer {93}
│ Δ unit.own(200): made {f}
│ ? f ≠ 200 → ■ answer {94}
│ ■ answer {7}
╵"#;
    let library = "pub control own(n: u8) ■ made {n: u32}
│ x := u32(n)
│ ■ made {x}
╵";
    let written = formatted_calls(entry, library);
    for line in ["c := trim(s)", "s.trim() ≠", "a := u32(big)"] {
        assert!(written.contains(line), "{written}");
    }
    // Without the controls each name is the built-in one again.
    let plain = "pub control sample() ■ answer {n: u32}
│ big: u64 := 300
│ s := \"  é \"
│ a := u32(big)
│ c := trim(s)
│ d := is_scalar_boundary(s, 3)
│ ? a ≠ 300 ∨ c ≠ \"é\" ∨ d → ■ answer {90}
│ ■ answer {7}
╵";
    done_and_accepted_rs29(plain, "pub struct spare {x:u32}");
}

#[test]
fn a_capture_writes_the_type_of_its_result_rs63() {
    let entry = "outcome shared: go {n: u32} │ stop

control signal(n: u32) ■ go {n: u32} │ stop
│ ? n > 3 → ■ go {n}
│ ■ stop
╵

control named(n: u32) ■ shared
│ ? n > 3 → ■ go {n}
│ ■ stop
╵

pub control sample() ■ answer {n: u32}
│ x: outcome<signal> := capture signal(4)
│ ~y: outcome<named> := capture named(3)
│ z: outcome<unit.far> := capture unit.far(3)
│ ~got: u32 := 0
│ y ← ▾x
│ Δ ▾y
│ ├ go {n} → got ← n
│ └ stop
│ Δ ▾z: hit {m}
│ ■ answer {got +% m}
╵";
    let library = "pub control far(n: u32) ■ hit {n: u32}
│ ■ hit {n}
╵";
    // `signal` and `named` have contracts of the same alternatives, and each
    // is a type of its own.
    refused_rs29(entry, library, "C1", "outcome⟨signal⟩");
    let entry = entry.replace("│ y ← ▾x\n", "│ Δ ▾x\n│ ├ go {k} → got ← k\n│ └ stop\n");
    let entry = entry.replace("named(3)", "named(4)");
    let written = formatted_calls(&entry, library);
    for line in [
        "x: outcome<signal> := capture signal(4)",
        "~y: outcome<named> := capture named(4)",
        "z: outcome<unit.far> := capture unit.far(3)",
    ] {
        assert!(written.contains(line), "{written}");
    }
    for (from, to, part) in [
        ("x: outcome<signal>", "x: outcome<named>", "outcome⟨signal⟩"),
        (
            "x: outcome<signal>",
            "x: outcome<shared>",
            "outcome⟨signal⟩",
        ),
        ("x: outcome<signal>", "x: u32", "outcome⟨signal⟩"),
    ] {
        refused_rs29(&entry.replace(from, to), library, "C4", part);
    }
}

#[test]
fn an_outcome_and_a_control_of_one_name_have_one_contract_rs64() {
    let program = |outcome: &str, control: &str| {
        format!(
            "outcome other: go {{n: u32}} │ stop
outcome signal: {outcome}

control signal(n: u32) ■ {control}
│ ? n > 3 → ■ go {{n}}
│ ■ stop
╵

control relay(x: outcome<signal>) ■ got {{n: u32}}
│ Δ ▾x
│ ├ go {{n}} → ■ got {{n}}
│ └ stop → ■ got {{99}}
╵

pub control sample() ■ answer {{n: u32}}
│ x := capture signal(7)
│ Δ relay(▾x): got {{n}}
│ ■ answer {{n}}
╵"
        )
    };
    let library = "pub struct spare {x:u32}";
    let same = "go {n: u32} │ stop";
    done_and_accepted_rs29(&program(same, same), library);
    done_and_accepted_rs29(&program(same, "signal"), library);
    done_and_accepted_rs29(&program("go {other: u32} │ stop", same), library);
    for outcome in [
        "go {n: u8} │ stop",
        "go {n: u32}",
        "go {n: u32, m: u32} │ stop",
        "stop │ go {n: u32}",
        "gone {n: u32} │ stop",
    ] {
        // Without `relay`, whose arms the reader would refuse first.
        let text = program(outcome, same);
        let relay = text.find("control relay").unwrap();
        let sample = text.find("pub control sample").unwrap();
        let text = format!("{}{}", &text[..relay], &text[sample..]).replace(
            "│ Δ relay(▾x): got {n}\n│ ■ answer {n}",
            "│ Δ ▾x\n│ ├ go {n} → ■ answer {n}\n│ └ stop → ■ answer {99}",
        );
        refused_rs29(&text, library, "C4", "two contracts");
    }
    // Two files are two names.
    done_and_accepted_rs29(
        &program(same, same),
        "pub outcome signal: go {n: u8}\n\npub struct spare {x: u32}",
    );
}
