//! A frame refused before entry ends the run at its existing trace prefix.

use villanelle_v2::differential::{Verdict, compare};
use villanelle_v2::host::Arithmetic;
use villanelle_v2::int::Int;
use villanelle_v2::oracle::{Config, End, FrameRefusal, Value};
use villanelle_v2::{check, expand, fuzz, resolve, text};

const SOURCE: &str = r#"
function legal(n : u32) : bool := n ≤ u32.max
function inner(n : u32) : u32 := n
function outer(n : u32) : u32 := inner(n)
extern control tick(n : u32) ■ { noted } uses io

control leaf(n : u32) ■ { counted {value : u32} } uses io
    ⊤ ▷ m : Δ tick(2) ▸ noted {}
    ⊤ ▷ ■ counted {outer(n)}

control root(n : u32) ⊢ legal(n) ■ { counted {value : u32} } uses io
    ⊤ ▷ m : Δ tick(1) ▸ noted {}
    ⊤ ▷ ⊢ legal(n)
    ⊤ ▷ c : Δ leaf(n) ▸ counted {v}
    ⊤ ▷ ■ counted {v}

control down(n : u32) ■ { counted {value : u32} } uses io
    ⊤ ▷ m : Δ tick(n) ▸ noted {}
    ⊤ ▷ t : ? n = 0
    t.true ▷ ■ counted {7}
    ⊤ ▷ c : Δ down(n - 1) ▸ counted {v}
    ⊤ ▷ ■ counted {v}

async control worker(n : u32) ■ { counted {value : u32} } uses io
    ⊤ ▷ m : Δ tick(n) ▸ noted {}
    ⊤ ▷ ■ counted {n}

async control owner(n : u32) ■ { counted {value : u32} } uses io
    ⊤ ▷ m : Δ tick(3) ▸ noted {}
    ⊤ ▷ ~pool : tasks⟨worker⟩ := tasks⟨worker⟩()
    ⊤ ▷ spawn worker(n) into pool
    ⊤ ▷ d : Δ await next(pool) ▸ counted {v} │ empty {}
    d.empty ▷ ⊥
    ⊤ ▷ end : Δ await next(pool) ▸ counted {extra} │ empty {}
    end.counted ▷ ⊥
    end.empty ▷ ■ counted {v}

async control middle(n : u32) ■ { counted {value : u32} } uses io
    ⊤ ▷ m : Δ tick(2) ▸ noted {}
    ⊤ ▷ r := capture await owner(n)
    ⊤ ▷ d : Δ outcome(▾r) ▸ counted {v}
    ⊤ ▷ ■ counted {v}

control start(n : u32) ■ { counted {value : u32} } uses io
    ⊤ ▷ m : Δ tick(1) ▸ noted {}
    ⊤ ▷ d : Δ run middle(n) ▸ counted {v}
    ⊤ ▷ ■ counted {v}

"#;

fn run(
    source: &villanelle_v2::syntax::Program,
    entry: &str,
    callee: &str,
    after: u64,
    ticks: &[u64],
    exhausted: bool,
) {
    let program = resolve::resolve(source).unwrap();
    check::check(&program).unwrap();
    let config = Config {
        frame_refusal: Some(FrameRefusal {
            callee: callee.into(),
            after,
        }),
        ..Config::default()
    };
    let mut host = Arithmetic(fuzz::host_of(&program, 37, 5));
    let outcome = compare(
        &program,
        entry,
        vec![Value::Int(Int::from_u64(7))],
        &mut host,
        &config,
    );
    assert_eq!(
        outcome.verdict,
        Verdict::Same,
        "{entry} / {callee}: {}",
        outcome.oracle.end
    );
    if exhausted {
        assert!(
            matches!(outcome.oracle.end, End::Exhausted),
            "{}",
            outcome.oracle.end
        );
        assert_eq!(outcome.oracle.rules.get("E-Exhaust"), Some(&1));
    } else {
        assert!(
            matches!(outcome.oracle.end, End::Done { ref alternative, ref payload } if alternative == "counted" && payload == &[Value::Int(Int::from_u64(7))]),
            "{}",
            outcome.oracle.end
        );
    }
    let spec = villanelle_v2::codegen::NativeRunSpec {
        leaves: None,
        entry: entry.into(),
        arguments: vec![Value::Int(Int::from_u64(7))],
        arithmetic: false,
        answers: outcome.answers,
        turns: outcome.turns,
        waiting: outcome.waiting,
        cancel_at_turn: outcome.cancel_at_turn,
        capacity: None,
        refusal: None,
    };
    let specs = [spec];
    for width in [32, 64] {
        let ir = villanelle_v2::codegen::emit_native_harness_with_frame_refusal(
            &program,
            &specs,
            width,
            config.frame_refusal.as_ref(),
        )
        .unwrap();
        for level in [0, 2] {
            let native =
                villanelle_v2::codegen::run_native_ir(&program, &specs, &ir, level).unwrap();
            let [(end, trace)] = native.runs.as_slice() else {
                panic!("expected one native run")
            };
            assert_eq!(
                end.to_string(),
                outcome.oracle.end.to_string(),
                "{entry} / {callee} after {after}, {width}-bit -O{level}"
            );
            assert_eq!(trace, &outcome.oracle.trace);
        }
    }
    assert_eq!(outcome.oracle.trace.len(), ticks.len());
    for (event, tick) in outcome.oracle.trace.iter().zip(ticks) {
        assert_eq!(event.control, "tick");
        assert_eq!(event.arguments, [Value::Int(Int::from_u64(*tick))]);
    }
}

#[test]
fn refused_frames_end_execution_before_the_callee_and_preserve_earlier_effects() {
    let source = text::parse(SOURCE).unwrap();
    run(&source, "root", "root", 0, &[], true);
    run(&source, "root", "leaf", 0, &[1], true);
    run(&source, "root", "outer", 0, &[1, 2], true);
    run(&source, "root", "inner", 0, &[1, 2], true);
    run(&source, "root", "inner", 1, &[1, 2], false);
    run(&source, "root", "legal", 0, &[1, 2], false);
    run(&source, "down", "down", 2, &[7, 6], true);
    run(&source, "down", "down", 8, &[7, 6, 5, 4, 3, 2, 1, 0], false);
}

#[test]
fn an_expanded_call_needs_no_frame_and_calls_that_remain_can_exhaust() {
    let source = text::parse(SOURCE).unwrap();
    let expanded = expand::expand(&source).unwrap();
    run(&source, "root", "leaf", 0, &[1], true);
    run(&expanded, "root", "leaf", 0, &[1, 2], false);
    run(&expanded, "root", "inner", 0, &[1, 2], true);
}

#[test]
fn refusal_applies_to_run_await_and_spawn_at_activation_creation() {
    let source = text::parse(SOURCE).unwrap();
    run(&source, "start", "middle", 0, &[1], true);
    run(&source, "start", "owner", 0, &[1, 2], true);
    run(&source, "start", "worker", 0, &[1, 2, 3], true);
    run(&source, "start", "worker", 1, &[1, 2, 3, 7], false);
}
