//! An impossible statement describes the histories still live at its position.
use std::fmt::Write as _;
use villanelle_v2::{check, codegen, script};

const CHOOSE: &str = "
control choose(p: bool, q: bool) ■ {red │ green │ blue}
⊤ ▷ first : ? p
first.true ▷ ■ red {}
⊤ ▷ second : ? q
second.true ▷ ■ green {}
⊤ ▷ ■ blue {}
";

#[test]
fn earlier_exits_survive_later_impossible_guards_in_every_arm_order() {
    let colors = ["red", "green", "blue"];
    let mut source = CHOOSE.to_owned();
    let mut directives = String::new();
    let mut expected = Vec::new();
    let mut index = 0;
    for order in [
        [0, 1, 2],
        [0, 2, 1],
        [1, 0, 2],
        [1, 2, 0],
        [2, 0, 1],
        [2, 1, 0],
    ] {
        for cut in [1, 2] {
            for separate in [false, true] {
                let name = format!("case_{index}");
                writeln!(
                    source,
                    "\ncontrol {name}(p: bool, q: bool) ■ {{red │ green │ blue}}"
                )
                .unwrap();
                writeln!(
                    source,
                    "⊤ ▷ s : Δ choose(p, q) ▸ red {{}} │ green {{}} │ blue {{}}"
                )
                .unwrap();
                for (i, &arm) in order.iter().enumerate() {
                    let color = colors[arm];
                    writeln!(source, "s.{color} ▷ ■ {color} {{}}").unwrap();
                    if i + 1 == cut {
                        if separate {
                            writeln!(source, "⊤ ▷ intervening : ? p").unwrap();
                        }
                        writeln!(source, "s.{} ▷ ⊥", colors[order[0]]).unwrap();
                    }
                }
                for (p, q, color) in [
                    (false, false, "blue"),
                    (false, true, "green"),
                    (true, false, "red"),
                    (true, true, "red"),
                ] {
                    writeln!(directives, "//! run {name}({p}, {q}) => done {color}").unwrap();
                    expected.push(format!("done {color} {{}}"));
                }
                index += 1;
            }
        }
    }
    source.push_str(&directives);
    let interpreted = script::check(&source);
    assert!(
        interpreted.failures.is_empty(),
        "{:?}",
        interpreted.failures
    );
    assert_eq!((interpreted.runs, interpreted.compared), (96, 96));
    let (typed, runs) = script::native_runs(&source).unwrap();
    check::check(&typed).unwrap().revalidate().unwrap();
    for bits in [32, 64] {
        for opt in [0, 2] {
            let actual = codegen::run_native_batch(&typed, &runs, bits, opt).unwrap();
            assert_eq!(actual.len(), 96, "usize {bits} -O{opt}");
            for ((end, trace), want) in actual.iter().zip(&expected) {
                assert_eq!(&end.to_string(), want, "usize {bits} -O{opt}");
                assert!(trace.is_empty());
            }
        }
    }
}

#[test]
fn removing_the_covering_exit_makes_the_later_statement_reachable() {
    let source = format!(
        "{CHOOSE}
control lost(p: bool, q: bool) ■ {{red │ green │ blue}}
⊤ ▷ s : Δ choose(p, q) ▸ red {{}} │ green {{}} │ blue {{}}
s.green ▷ ■ green {{}}
s.red ▷ ⊥
s.blue ▷ ■ blue {{}}
//! run lost(true, false) => stuck X6 E-Impossible
"
    );
    let report = script::check(&source);
    assert!(report.failures.is_empty(), "{:?}", report.failures);
    assert!(report.stuck_in.contains_key("lost"));
    let error = check::check(&villanelle_v2::load(&source).unwrap()).unwrap_err();
    assert_eq!((error.control.as_str(), error.clause), ("lost", "P6"));
}
