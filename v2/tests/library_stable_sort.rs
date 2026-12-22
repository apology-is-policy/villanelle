//! Public Powersort on individually identified, owned elements. Private probes
//! record the actual merges and any repair in a separately instrumented copy.
#[path = "library_support/ordering.rs"]
mod ordering;
use std::fmt::Write;
use villanelle_v2::{certificate, check, codegen, host, oracle, script, surface, typed};

const LIBRARY: &str = include_str!("../library/ordering.rails");
const CONSUMER: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/sort_consumer.rails");
const PARCELS: &str = r#"
extern resource token on fault release
struct parcel {rank: u8, ticket: token}
struct by_rank {descending: bool}

implement ordering.comparator for by_rank
│ type item := parcel
│ control compare(rule: &by_rank, a: &parcel, b: &parcel) ■ before │ equal │ after
│ │ ? a.rank = b.rank → ■ equal
│ │ ? rule.descending →
│ │ ┆ ? a.rank > b.rank → ■ before
│ │ ┆ ■ after
│ │ ? a.rank < b.rank → ■ before
│ │ ■ after
│ ╵
╵

control arrange(source: [parcel], down: bool) ■ sorted {values: [parcel]}
│ rule := by_rank {down}
│ forward ordering.sort(▾source, rule)
╵
"#;

fn display(rows: &[(u8, usize)]) -> String {
    let rows: Vec<_> = rows
        .iter()
        .map(|(key, ticket)| format!("parcel {{{key}, token#{ticket}}}"))
        .collect();
    format!("[{}]", rows.join(", "))
}

fn case(control: &str, ranks: &[u8], down: bool) -> (String, String) {
    let mut rows: Vec<_> = ranks.iter().copied().zip(1..).collect();
    let input = format!("{control}({}, {down})", display(&rows));
    if down {
        rows.sort_by(|(a, _), (b, _)| b.cmp(a));
    } else {
        rows.sort_by_key(|(key, _)| *key);
    }
    (input, format!("done sorted {{{}}}", display(&rows)))
}

fn long_runs() -> Vec<u8> {
    let mut ranks = Vec::new();
    let mut base = 0;
    for len in [40, 33, 65, 41, 34, 17] {
        ranks.extend(base..base + len);
        base += len - 2;
    }
    ranks
}

fn public_source() -> String {
    format!("import \"../library/ordering.rails\" as ordering\n{PARCELS}")
}

/// Reads `source` as a file beside this one, with the library that it imports.
fn elaborate_consumer(source: &str) -> surface::Elaborated {
    surface::elaborate_with_files(CONSUMER, &mut |path| {
        if path == CONSUMER {
            Ok(source.to_string())
        } else {
            std::fs::read_to_string(path).map_err(|error| error.to_string())
        }
    })
    .unwrap()
}

#[test]
fn the_public_sort_returns_every_owner_in_stable_order_at_both_widths() {
    let mut source = public_source();
    let elaborated = elaborate_consumer(&source);
    let imported = elaborated.resolve().unwrap();
    let mut core = elaborated.closed_program().unwrap().print();
    let proof = check::check(&villanelle_v2::load(&core).unwrap()).unwrap();
    assert_eq!(
        certificate::validate(&proof.certificate_text().unwrap()).unwrap(),
        proof.certificates.len()
    );

    let inputs = [
        vec![],
        vec![7],
        vec![1; 38],
        vec![8, 8, 6, 6, 4, 3, 3],
        (0..81).map(|i| (i % 7) as u8).collect(),
        long_runs(),
    ];
    let mut wants = Vec::new();
    for ranks in inputs {
        for down in [false, true] {
            let (args, want) = case("arrange", &ranks, down);
            writeln!(source, "//! run {args} fuel 4000000 => {want}").unwrap();
            writeln!(core, "//! run {args} fuel 4000000 => {want}").unwrap();
            wants.push(want);
        }
    }
    let report = script::check_surface_entry(CONSUMER, &source);
    assert_eq!((report.runs, report.compared), (wants.len(), wants.len()));
    assert!(report.failures.is_empty(), "{:?}", report.failures);
    let (reference, runs) = script::native_runs(&core).unwrap();
    assert_eq!(runs.len(), wants.len());
    for (name, program, expected_merges) in
        [("imported", &imported, 1), ("printed core", &reference, 0)]
    {
        let merge_count = (0..program.controls.len())
            .filter(|&id| program.guarded_merge_comparator(id).is_some())
            .count();
        assert_eq!(merge_count, expected_merges, "{name}");
        for bits in [32, 64] {
            for opt in [0, 2] {
                let native = codegen::run_native_batch(program, &runs, bits, opt).unwrap();
                assert_eq!(native.len(), wants.len());
                for ((end, trace), want) in native.iter().zip(&wants) {
                    assert_eq!(&end.to_string(), want, "{name} usize {bits} -O{opt}");
                    assert!(trace.is_empty());
                }
            }
        }
    }
}

fn probe(source: &mut String, control: &str, call: &str) {
    let signature = source.find(&format!("control {control}<")).unwrap();
    let body = source[signature..].find("\n│ ").unwrap() + signature + 1;
    source.insert_str(body, &format!("│ Δ {call}: noted\n"));
}

fn traced_library() -> String {
    let mut source = LIBRARY.to_string();
    probe(
        &mut source,
        "merge_adjacent",
        "note_merge(first, middle, end)",
    );
    probe(&mut source, "repair_order", "note_repair()");
    source.push_str("\nextern control note_merge(first: usize, middle: usize, end: usize) ■ noted\nextern control note_repair() ■ noted\n");
    source.push_str(&PARCELS.replace("ordering.", ""));
    source
}

#[derive(Default)]
struct Calls(Vec<String>);

impl host::Host for Calls {
    fn call(
        &mut self,
        control: &typed::Control,
        arguments: &[oracle::Value],
        _: &oracle::Config,
    ) -> Result<host::Answer, String> {
        if !matches!(control.name.as_str(), "note_merge" | "note_repair") {
            return Err(format!("unexpected extern {}", control.name));
        }
        let args = arguments
            .iter()
            .map(ToString::to_string)
            .collect::<Vec<_>>()
            .join(", ");
        self.0.push(format!("{}({args})", control.name));
        Ok(host::Answer::returned("noted".into(), vec![]))
    }
}

fn observed_calls(source: &str, ranks: &[u8]) -> Vec<String> {
    let (args, want) = case("arrange", ranks, false);
    let mut core = ordering::elaborate(source)
        .unwrap()
        .closed_program()
        .unwrap()
        .print();
    writeln!(core, "//! run {args} fuel 4000000 => {want}").unwrap();
    let (typed, runs) = script::native_runs(&core).unwrap();
    check::check(&typed).unwrap();
    assert_eq!(runs.len(), 1);
    let run = &runs[0];
    let mut calls = Calls::default();
    let result = oracle::run(
        &typed,
        &run.entry,
        run.arguments.clone(),
        &mut calls,
        &run.config(64),
    );
    assert_eq!(result.end.to_string(), want);
    calls.0
}

#[test]
fn actual_merges_follow_the_powers_of_prepared_runs_without_repair() {
    // At lengths [40,33,65,41,34,17] the original midpoint powers are
    // [3,2,1,2,3]. For the minrun-extended [32,32,17] they are [1,2].
    let source = traced_library();
    for (ranks, triples) in [
        (
            long_runs(),
            vec![
                (0, 40, 73),
                (0, 73, 138),
                (179, 213, 230),
                (138, 179, 230),
                (0, 138, 230),
            ],
        ),
        (
            (0..81).map(|n| (n % 2) as u8).collect(),
            vec![(32, 64, 81), (0, 32, 81)],
        ),
    ] {
        let calls: Vec<_> = triples
            .iter()
            .map(|(a, b, c)| format!("note_merge({a}, {b}, {c})"))
            .collect();
        assert_eq!(observed_calls(&source, &ranks), calls);
    }
}

#[test]
fn repair_sorts_stably_and_its_use_on_a_normal_schedule_is_observable() {
    // A forged left sibling at the start of the first run makes the real
    // scheduler return invalid. Repair produces the same sorted owners,
    // but its call sequence differs from the normal Powersort schedule.
    let normal = traced_library();
    let force = normal.replace(
        "│ ~stack: [schedule.pending_run] := []",
        "│ ~stack: [schedule.pending_run] := [schedule.pending_run {0, 1}]",
    );
    assert_ne!(force, normal);
    let ranks: Vec<_> = (0..81).map(|n| (n % 2) as u8).collect();
    let observed = observed_calls(&force, &ranks);
    assert_eq!(observed, ["note_repair()"]);
    assert_ne!(observed, observed_calls(&normal, &ranks));

    let mut direct = format!("{LIBRARY}\n{}\n", PARCELS.replace("ordering.", ""));
    direct.push_str("control repaired(source: [parcel], down: bool) ■ sorted {values: [parcel]}\n│ ~values := ▾source\n│ rule := by_rank {down}\n│ Δ repair_order(~values, rule): repaired\n│ ■ sorted {▾values}\n╵\n//! check\n");
    for down in [false, true] {
        let (args, want) = case("repaired", &[3, 1, 3, 2, 1], down);
        writeln!(direct, "//! run {args} => {want}").unwrap();
    }
    let report = script::check_surface_entry(ordering::ENTRY, &direct);
    assert_eq!((report.runs, report.compared), (2, 2));
    assert!(report.failures.is_empty(), "{:?}", report.failures);
}

/// RB36: the merge says that nothing changes its rule, of whatever kind the
/// type of the rule is. Only for a `copy struct` it did, and for any other
/// the loop of the merge read the rule for every element.
#[test]
fn a_merge_reads_its_rule_once_rb36() {
    let source = |kind: &str, field: &str, value: &str| {
        public_source()
            .replace(
                "struct by_rank {descending: bool}",
                &format!("{kind}by_rank {{{field}descending: bool}}"),
            )
            .replace("by_rank {down}", &format!("by_rank {{{value}down}}"))
    };
    for (kind, field, value, size) in [
        ("copy struct ", "", "", 1),
        ("struct ", "", "", 1),
        ("struct ", "name: string, ", "\"rule\", ", 32),
    ] {
        let source = source(kind, field, value);
        let typed = elaborate_consumer(&source).resolve().unwrap();
        check::check(&typed).unwrap().revalidate().unwrap();
        let ir = codegen::emit_llvm(&typed, 64).unwrap();
        let merge = ir
            .split("\ndefine ")
            .find(|function| function.contains("\nfront.loop:"))
            .expect("the merge of the library");
        let signature = merge.lines().next().unwrap();
        let align = if size == 1 { 1 } else { 8 };
        let rule = format!("ptr noalias readonly align {align} dereferenceable({size}) %rule");
        assert!(signature.contains(&rule), "{signature}");
    }
}
