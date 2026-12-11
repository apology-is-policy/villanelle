//! [G4] A process status belongs to an explicitly declared final outcome.
use villanelle_v2::{check, codegen, load_surface, script, surface};

#[test]
fn headers_use_the_final_written_contract_and_keep_tags_independent() {
    let source = "outcome origin: ok ↦ 007 │ no ↦ 1\n\n\
        outcome final_result: ok ↦ 255 │ no ↦ 255\n\n\
        control inner(b: bool) ■ origin\n│ ? b → ■ ok\n│ ■ no\n╵\n\n\
        control outer(b: bool) ■ final_result\n│ Δ inner(b): ok → ■ ok │ no → ■ no\n╵\n\n\
        control inferred(b: bool) ■ auto\n│ forward inner(b)\n╵\n\n\
        control grouped(b: bool) ■ unused │ …origin\n│ forward inner(b)\n╵\n\n\
        //! check\n//! run inner(true) => done ok {}\n//! run outer(false) => done no {}\n\
        //! run inferred(true) => done ok {}\n//! run grouped(false) => done no {}\n";
    let report = script::check_surface(source);
    assert_eq!(report.failures, Vec::<String>::new());
    assert_eq!((report.runs, report.compared), (4, 4));
    let program = load_surface(source).unwrap();
    codegen::check_c_names(&program).unwrap();
    for width in [32, 64] {
        let header = codegen::emit_c_header(&program, width);
        let statuses: Vec<_> = header
            .lines()
            .filter(|l| l.starts_with("#define VN2_STATUS_"))
            .collect();
        assert_eq!(
            statuses,
            [
                "#define VN2_STATUS_INNER_OK 7",
                "#define VN2_STATUS_INNER_NO 1",
                "#define VN2_STATUS_OUTER_OK 255",
                "#define VN2_STATUS_OUTER_NO 255",
                "#define VN2_STATUS_GROUPED_OK 7",
                "#define VN2_STATUS_GROUPED_NO 1",
            ]
        );
        assert!(header.lines().any(|line| line == "#define VN2_OUTER_NO 1"));
    }
}

#[test]
fn a_status_stays_in_its_imported_module_and_its_closed_control_instance() {
    let library = "pub outcome result: done ↦ 61\n\n\
        pub control borrowed<t>(v: &t) ■ result\n│ ■ done\n╵\n";
    let entry = "import \"lib.rails\" as lib\n\n\
        outcome result: done ↦ 62\n\n\
        control inner() ■ result\n│ ■ done\n╵\n\n\
        control use_it(n: u32) ■ lib.result\n│ forward lib.borrowed(n)\n╵\n";
    let elab = surface::elaborate_with_files("main.rails", &mut |path| match path {
        "main.rails" => Ok(entry.to_owned()),
        "lib.rails" => Ok(library.to_owned()),
        _ => Err(format!("unknown module {path}")),
    })
    .unwrap();
    let program = elab.resolve().unwrap();
    check::check(&program).unwrap().revalidate().unwrap();
    let header = codegen::emit_c_header(&program, 64);
    let lines: Vec<_> = header
        .lines()
        .filter(|l| l.starts_with("#define VN2_STATUS_"))
        .collect();
    assert!(
        lines.contains(&"#define VN2_STATUS_INNER_DONE 62")
            && lines.contains(&"#define VN2_STATUS_USE_IT_DONE 61"),
        "{lines:?}"
    );
    assert!(
        lines
            .iter()
            .any(|l| l.contains("BORROWED") && l.ends_with("_DONE 61")),
        "{lines:?}"
    );
}

#[test]
fn unrepresentable_status_and_duplicate_header_macro_are_diagnosed() {
    for number in ["256", "999999999999999999999999999999", "-1", "3.5"] {
        let program = format!("outcome result: ok ↦ {number}\n");
        assert_eq!(
            surface::elaborate(&program).unwrap_err().clause,
            "G4",
            "{number}"
        );
    }
    let source = "outcome result: end ↦ 0\n\n\
        control take_me() ■ result\n│ ■ end\n╵\n\n\
        control status_take_me() ■ end\n│ ■ end\n╵\n";
    let program = load_surface(source).unwrap();
    check::check(&program).unwrap().revalidate().unwrap();
    let error = codegen::check_c_names(&program).unwrap_err();
    assert!(
        error.contains("VN2_STATUS_TAKE_ME_END") && error.contains("one macro"),
        "{error}"
    );
}
