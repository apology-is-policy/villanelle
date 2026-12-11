//! Installed as a temporary test in each frozen source worktree.
use std::fmt::Write as _;
use std::path::Path;
use villanelle_v2::{check, codegen, differential, host, oracle, script, surface};

const SOURCE: &str = r#"
struct entry {key: u8}
struct ascending {}
implement ordering.comparator for ascending
│ type item := entry
│ control compare(rule: &ascending, a: &entry, b: &entry) ■ before │ equal │ after
│ │ ? a.key < b.key → ■ before
│ │ ? a.key = b.key → ■ equal
│ │ ■ after
│ ╵
╵
extern async control tick(id: u32) ■ ready │ cancelled uses io.net
extern control mark(n: usize) ■ marked uses io.net
control plain(source: [entry]) ■ done {n: usize}
│ rule := ascending {}
│ Δ ordering.sort(source, &rule): sorted {values}
│ ■ done {len(values)}
╵
async control work(source: [entry]) ■ done {n: usize} │ stopped uses io.net
│ Δ await tick(1): ready │ cancelled → ■ stopped
│ Δ plain(source): done {n}
│ Δ mark(n): marked
│ Δ await tick(2): ready │ cancelled → ■ stopped
│ ■ done {n}
╵
control run_work(source: [entry]) ■ done {n: usize} │ stopped uses io.net
│ forward run work(source)
╵
"#;

#[test]
fn compare_checked_workspaces() {
    let source = format!("import \"ordering.rails\" as ordering\n{SOURCE}");
    let library = Path::new(env!("CARGO_MANIFEST_DIR")).join("library");
    let elaborated = surface::elaborate_with_files("app.rails", &mut |path| match path {
        "app.rails" => Ok(source.clone()),
        "ordering.rails" | "powersort_schedule.rails" => {
            std::fs::read_to_string(library.join(path)).map_err(|e| e.to_string())
        }
        _ => Err(format!("unknown module {path}")),
    })
    .unwrap();
    let pg = elaborated.resolve().unwrap();
    check::check(&pg).unwrap().revalidate().unwrap();
    let mut core = elaborated.closed_program().unwrap().print();
    let inputs = [
        ("single", (0..31).rev().collect::<Vec<_>>()),
        ("multi", (0..35).chain(0..35).collect::<Vec<_>>()),
    ];
    for (_, keys) in &inputs {
        let items = keys
            .iter()
            .map(|k| format!("entry {{{k}}}"))
            .collect::<Vec<_>>()
            .join(", ");
        writeln!(
            core,
            "//! run plain([{items}]) => done done {{{}}}",
            keys.len()
        )
        .unwrap();
        writeln!(core, "//! run run_work([{items}]) with [tick -> ready; mark -> marked; tick -> ready] => done done {{{}}}", keys.len()).unwrap();
    }
    let (_, runs) = script::native_runs(&core).unwrap();
    assert_eq!(runs.len(), 4);
    let version = std::env::var("SORT_VERSION").unwrap();
    let mut records = String::new();
    for bits in [32, 64] {
        for (i, (shape, keys)) in inputs.iter().enumerate() {
            let plain = &runs[i * 2];
            let work = &runs[i * 2 + 1];
            let wanted = format!("done done {{{}}}", keys.len());
            for cap in [1, keys.len() - 1, keys.len()] {
                let mut run = plain.clone();
                run.capacity = Some(cap as u64);
                let out = differential::compare(
                    &pg,
                    &run.entry,
                    run.arguments.clone(),
                    &mut host::Script::default(),
                    &run.config(bits),
                );
                assert_eq!(out.verdict, differential::Verdict::Same);
                let want = if cap >= keys.len() || (version == "fast" && *shape == "single") {
                    &wanted
                } else {
                    "exhausted"
                };
                assert_eq!(out.oracle.end.to_string(), want, "{version} {shape} {bits}");
                let native = codegen::run_native_batch(&pg, &[run], bits, 2).unwrap();
                assert_eq!(native[0].0.to_string(), want);
                assert!(native[0].1.is_empty());
                writeln!(records, "{version},{bits},{shape},capacity,{cap},{want},[]").unwrap();
            }
            for stem in ["prepare_run⟨", "merge_pending⟨", "schedule_step"] {
                let target = pg.controls.iter().find(|c| c.name.contains(stem)).unwrap();
                let mut config = plain.config(bits);
                config.frame_refusal = Some(oracle::FrameRefusal {
                    callee: target.name.clone(),
                    after: 0,
                });
                let out = differential::compare(
                    &pg,
                    &plain.entry,
                    plain.arguments.clone(),
                    &mut host::Script::default(),
                    &config,
                );
                assert_eq!(out.verdict, differential::Verdict::Same);
                let want = if *shape == "single"
                    && (version == "fast" || version == "preserve")
                    && stem != "prepare_run⟨"
                {
                    &wanted
                } else {
                    "exhausted"
                };
                assert_eq!(out.oracle.end.to_string(), want, "{version} {shape} {bits}");
                let specs = std::slice::from_ref(plain);
                let ir = codegen::emit_native_harness_with_frame_refusal(
                    &pg,
                    specs,
                    bits,
                    config.frame_refusal.as_ref(),
                )
                .unwrap();
                let native = codegen::run_native_ir(&pg, specs, &ir, 2).unwrap();
                assert_eq!(native.runs[0].0.to_string(), want);
                assert!(native.runs[0].1.is_empty());
                writeln!(records, "{version},{bits},{shape},frame,{stem},{want},[]").unwrap();
            }
            let no_failure =
                codegen::run_native_counted(&pg, std::slice::from_ref(plain), bits, 2).unwrap();
            assert_eq!(no_failure.runs[0].0.to_string(), wanted);
            assert!(no_failure.asked < 24);
            let mut denied = Vec::new();
            for index in 0..=no_failure.asked {
                let mut run = plain.clone();
                run.refusal = Some(index);
                denied.push(run);
            }
            let outcomes = codegen::run_native_batch(&pg, &denied, bits, 2).unwrap();
            let states = outcomes
                .iter()
                .map(|(e, t)| {
                    assert!(t.is_empty());
                    e.to_string()
                })
                .collect::<Vec<_>>();
            assert_eq!(states.last().unwrap(), &wanted);
            assert!(states.iter().all(|s| s == &wanted || s == "exhausted"));
            writeln!(
                records,
                "{version},{bits},{shape},heap,{},{},{}",
                no_failure.asked,
                no_failure.allocations,
                states.join("|")
            )
            .unwrap();
            let cases = [Some(1), Some(2), Some(3), None];
            let mut expected = Vec::new();
            let mut specs = Vec::new();
            for turn in cases {
                let mut run = work.clone();
                run.cancel_at_turn = turn;
                let mut host = host::Scheduled::new(host::Script {
                    answers: run.answers.clone().into(),
                });
                host.cancel_at_turn = turn;
                let out = differential::compare(
                    &pg,
                    &run.entry,
                    run.arguments.clone(),
                    &mut host,
                    &run.config(bits),
                );
                assert_eq!(out.verdict, differential::Verdict::Same);
                let end = out.oracle.end.to_string();
                let trace = out
                    .oracle
                    .trace
                    .iter()
                    .map(ToString::to_string)
                    .collect::<Vec<_>>()
                    .join("|");
                if turn.is_none() {
                    assert_eq!(end, wanted);
                    assert!(trace.contains("mark(") && trace.contains("tick(2)"));
                }
                expected.push((end, trace));
                specs.push(run);
            }
            println!("{version} {shape} {bits} cancellation {expected:?}");
            let native = codegen::run_native_batch(&pg, &specs, bits, 2).unwrap();
            for ((turn, (e, trace)), (end, events)) in cases.into_iter().zip(&expected).zip(&native)
            {
                assert_eq!(&end.to_string(), e);
                assert_eq!(
                    &events
                        .iter()
                        .map(ToString::to_string)
                        .collect::<Vec<_>>()
                        .join("|"),
                    trace
                );
                writeln!(
                    records,
                    "{version},{bits},{shape},cancel,{turn:?},{e},{trace}"
                )
                .unwrap();
            }
            assert!(
                expected
                    .iter()
                    .any(|(e, t)| e == "done stopped {}" && t.is_empty())
            );
            assert!(
                expected
                    .iter()
                    .any(|(e, t)| e == "done stopped {}" && t.contains("mark("))
            );
        }
    }
    std::fs::write(std::env::var("SORT_REPORT").unwrap(), records).unwrap();
}
