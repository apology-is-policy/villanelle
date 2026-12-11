//! An async named boundary gives its protected work the source rules of an
//! async body. Its contingency keeps the synchronous restrictions of [F6].

use villanelle_v2::{expand, resolve, surface, text};

const SOURCE: &str = r#"
extern async control ready() ■ ok uses test.ready

control sync_helper() ■ ok uses test.ready
│ forward run ready()
╵

boundary plain()
│ terminate
╵
contingency(reason: string)
│ terminate
╵

async boundary wait_here()
│ Δ sync_helper(): ok
│ Δ await ready(): ok
│ supervise plain()
│ terminate
╵
contingency(wait_reason: string)
│ terminate
╵

async boundary outer()
│ supervise wait_here()
│ terminate
╵
contingency(reason: string)
│ terminate
╵

pub async control start() ■ done uses test.ready
│ supervise outer()
│ ■ done
╵
"#;

#[test]
fn rails_core_and_expansion_preserve_the_boundary_execution_mode() {
    let source = surface::elaborate(SOURCE).unwrap();
    let formatted = surface::format(SOURCE).unwrap();
    assert!(formatted.contains("async boundary wait_here()"));
    assert_eq!(surface::format(&formatted).unwrap(), formatted);
    assert_eq!(
        surface::elaborate(&formatted).unwrap().print(),
        source.print()
    );
    let core = source.print();
    assert!(core.contains("async boundary outer("));
    let reloaded = text::parse(&core).unwrap();
    assert_eq!(core, reloaded.print());
    for tree in [source, reloaded] {
        let program = resolve::resolve(&tree).unwrap();
        let boundary = |name| &program.boundaries[program.boundary(name).unwrap()];
        assert!(!boundary("plain").is_async);
        assert!(boundary("wait_here").is_async && boundary("outer").is_async);
        assert_eq!(boundary("outer").uses, ["test.ready"]);
        // Inlining this synchronous helper would put a nested run directly in
        // async boundary work, where [W10] prohibits it.
        let expanded = expand::expand(&tree).unwrap();
        let printed = expanded.print();
        let work = printed.split("async boundary wait_here(").nth(1).unwrap();
        assert!(
            work.split("} contingency")
                .next()
                .unwrap()
                .contains("sync_helper(")
        );
        resolve::resolve(&expanded).unwrap();
    }
}

#[test]
fn synchronous_callers_and_contingencies_refuse_async_work() {
    let cases = [
        (
            SOURCE.replace("pub async control start()", "pub control start()"),
            "W10",
        ),
        (
            SOURCE.replace("async boundary outer()", "boundary outer()"),
            "W10",
        ),
        (
            SOURCE.replace("async boundary wait_here()", "boundary wait_here()"),
            "W10",
        ),
        (
            SOURCE.replace("Δ await ready(): ok", "Δ run ready(): ok"),
            "W10",
        ),
        (
            SOURCE.replace(
                "contingency(wait_reason: string)\n│ terminate",
                "contingency(wait_reason: string)\n│ Δ await ready(): ok\n│ terminate",
            ),
            "W10",
        ),
        (
            SOURCE.replace(
                "contingency(wait_reason: string)\n│ terminate",
                "contingency(wait_reason: string)\n│ supervise outer()\n│ terminate",
            ),
            "F6",
        ),
    ];
    for (source, clause) in cases {
        let tree = surface::elaborate(&source).unwrap();
        for input in [tree.clone(), text::parse(&tree.print()).unwrap()] {
            let error = resolve::resolve(&input).expect_err("source admitted an invalid boundary");
            assert_eq!(error.clause, clause, "{error}");
        }
    }
}

#[test]
fn effects_of_a_member_spawned_by_a_boundary_reach_its_supervisor() {
    let source = r#"
extern async control ready() ■ ok uses test.ready
async control child() ■ ok uses test.ready
│ forward await ready()
╵
async boundary pool()
│ ~members: tasks<child> := tasks()
│ spawn child() into members
│ ↻ drain
│ ║ Δ await next members: ok → ↑ drain │ empty → □
│ terminate
╵
contingency(reason: string)
│ terminate
╵
pub async control start() ■ done uses test.ready
│ supervise pool()
│ ■ done
╵
"#;
    let tree = surface::elaborate(source).unwrap();
    let program = resolve::resolve(&tree).unwrap();
    let pool = &program.boundaries[program.boundary("pool").unwrap()];
    assert_eq!(pool.uses, ["test.ready"]);
}

#[test]
fn imported_and_plain_form_boundaries_keep_their_declared_mode() {
    let source = r#"
async boundary quiet() { terminate } contingency(m: string) { terminate }
pub async control work() ■ done
│ supervise quiet()
│ ■ done
╵
"#;
    let entry = r#"import "worker.rails" as worker
pub async control start() ■ done
│ forward await worker.work()
╵
"#;
    let imported = surface::elaborate_with_files("main.rails", &mut |name| match name {
        "main.rails" => Ok(entry.to_owned()),
        "worker.rails" => Ok(source.to_owned()),
        other => Err(format!("unexpected module {other}")),
    })
    .unwrap();
    let program = resolve::resolve(&imported.program).unwrap();
    assert_eq!(program.boundaries.len(), 1);
    assert!(program.boundaries[0].is_async);
    let wrapped = source.replace("async boundary quiet()", "async\n    boundary\n    quiet()");
    let rendered = surface::format(&wrapped).unwrap();
    assert!(
        rendered.contains("async\n    boundary\n    quiet("),
        "{rendered}"
    );
    assert_eq!(rendered, surface::format(&rendered).unwrap());
    assert_eq!(
        surface::elaborate(&rendered).unwrap().print(),
        surface::elaborate(source).unwrap().print()
    );
    let public = source.replace("async boundary", "pub async boundary");
    assert_eq!(surface::elaborate(&public).unwrap_err().clause, "G12");
    let core = surface::elaborate(source).unwrap().print();
    assert!(text::parse(&core.replace("async boundary", "pub async boundary")).is_err());
}
