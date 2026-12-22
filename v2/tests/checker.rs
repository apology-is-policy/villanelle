//! Phase 3 checker conformance tests for slice 1.
//!
//! Tests every checking clause of `docs/v2/core.md` (`[K1]`–`[K8]`,
//! `[N1]`–`[N5]`, `[C2]`, `[O1]`, `[O2]`, `[O4]`, `[O6]`, `[P1]`–`[P8]`,
//! `[F3]`) and every fact-logic, certificate and counterexample clause of
//! `docs/v2/facts.md` (`[S1]`–`[S6]`, `[I1]`–`[I6]`, `[I8]`–`[I10]`, `[I13]`,
//! `[A1]`, `[A2]`, `[A7]`–`[A9]`, `[J1]`–`[J6]`, `[V1]`–`[V5]`,
//! `[M1]`–`[M6]`).

use villanelle_v2::check::{self, CheckedProgram};
use villanelle_v2::counts::{self, Counts};
use villanelle_v2::facts;
use villanelle_v2::generate;
use villanelle_v2::int::Int;
use villanelle_v2::kernel;
use villanelle_v2::mutate::{self, Class};
use villanelle_v2::oracle::Config;
use villanelle_v2::rng::Rng;
use villanelle_v2::terms::{Certificate, End, Instance, Part, Proof, Step};
use villanelle_v2::{
    certificate, expand, fuzz, load, load_surface, resolve, surface, syntax, text, typed,
};

fn check_core(source: &str) -> Result<CheckedProgram, check::Error> {
    let program = load(source).unwrap_or_else(|error| panic!("resolve failed: {error}\n{source}"));
    check::check(&program)
}

fn check_rails(source: &str) -> Result<CheckedProgram, check::Error> {
    let program =
        load_surface(source).unwrap_or_else(|error| panic!("resolve failed: {error}\n{source}"));
    check::check(&program)
}

fn accept_core(clause: &str, source: &str) -> CheckedProgram {
    match check_core(source) {
        Ok(report) => {
            // A kernel that has seen nothing of the check validates every
            // certificate again ([V1]).
            report
                .revalidate()
                .unwrap_or_else(|error| panic!("[{clause}] the kernel rejected {error}"));
            report
        }
        Err(error) => panic!("[{clause}] expected acceptance, got: {error}\n{source}"),
    }
}

/// What the kernel says of `certificate` as an answer to the question that
/// `proved` answered.
fn kernel_says(
    report: &CheckedProgram,
    proved: &check::Proved,
    certificate: &Certificate,
) -> Result<(), String> {
    kernel::validate(&report.bodies[proved.body].query(proved.goal), certificate)
}

fn reject_core(clause: &str, source: &str) -> check::Error {
    match check_core(source) {
        Ok(_) => panic!(
            "[{clause}] expected rejection by [{clause}], but program was accepted:\n{source}"
        ),
        Err(error) => {
            assert_eq!(
                error.clause, clause,
                "[{clause}] expected rejection by [{clause}], got [{}]: {error}\n{source}",
                error.clause
            );
            error
        }
    }
}

fn accept_rails(clause: &str, source: &str) -> CheckedProgram {
    match check_rails(source) {
        Ok(report) => report,
        Err(error) => panic!("[{clause}] expected Rails acceptance, got: {error}\n{source}"),
    }
}

fn reject_rails(clause: &str, source: &str) -> check::Error {
    match check_rails(source) {
        Ok(_) => panic!(
            "[{clause}] expected Rails rejection by [{clause}], but program was accepted:\n{source}"
        ),
        Err(error) => {
            assert_eq!(
                error.clause, clause,
                "[{clause}] expected Rails rejection by [{clause}], got [{}]: {error}\n{source}",
                error.clause
            );
            error
        }
    }
}

#[test]
fn coverage_and_history_clauses_k1_to_k8() {
    // [K1], [K2], [K3], [K4], [K5], [K7]: Boolean selectors, site structure,
    // test totality, and full coverage across split dispositions.
    accept_core(
        "K1-K7",
        "
        extern control probe(x : u32) ■ { a │ b │ c }

        pub control cover(x : u32) ■ { ok {v : u32} │ nope } :=
            ⊤ ▷ d : Δ probe(x) ▸ a │ b │ c
            d.a ▷ t : ? x > 10
            d.a ∧ t.true ▷ ■ ok {x}
            d.a ∧ ¬t.true ▷ ■ nope
            d.b ∨ d.c ▷ ■ nope
        ",
    );

    // [K7] rejection: `d.c` is not disposed and can reach the end of the body.
    let err = reject_core(
        "K7",
        "
        extern control probe(x : u32) ■ { a │ b │ c }

        pub control uncover(x : u32) ■ { ok │ nope } :=
            ⊤ ▷ d : Δ probe(x) ▸ a │ b │ c
            d.a ▷ ■ ok
            d.b ▷ ■ nope
        ",
    );
    let cex = err.counterexample.expect("counterexample for K7");
    assert!(
        cex.history.contains(&("d".to_string(), "c".to_string())),
        "counterexample history should witness d.c: {cex}"
    );

    // [K6], [K7], [K8]: Loop body coverage and exact loop arm reachability.
    // Here `□ unused` is guarded by `t.true ∧ t.false`, so `[K8]` makes
    // `lp.unused ↔ ⊥`; the body after the loop only needs to dispose `lp.done`.
    accept_core(
        "K6-K8",
        "
        pub control loop_exact(n : u32) ⊢ n ≤ 100 ■ { finished {v : u32} } :=
            ⊤ ▷ lp : ↻ step(i : u32 := 0) {
                ⊢ i ≤ n
                ⊤ ▷ t : ? i < n
                t.true ∧ t.false ▷ □ unused
                t.true ▷ ↑ step(i + 1)
                t.false ▷ □ done {i}
            } ▸ done {res} │ unused
            lp.done ▷ ■ finished {res}
        ",
    );

    // [K6], [K7] rejection inside a loop body: `t.false` neither repeats with
    // `↑` nor leaves with `□`/`■`/`⊥`.
    reject_core(
        "K7",
        "
        pub control loop_uncovered(n : u32) ⊢ n ≤ 100 ■ { finished } :=
            ⊤ ▷ lp : ↻ step(i : u32 := 0) {
                ⊢ i ≤ n
                ⊤ ▷ t : ? i < n
                t.true ▷ □ done
            } ▸ done
            lp.done ▷ ■ finished
        ",
    );
}

#[test]
fn facts_and_renaming_clauses_n1_to_n5() {
    // [N1], [N2], [N3], [N4], [N5]: Parameter bounds + precondition at entry,
    // binding and assignment equality facts, `⊢` assumption, test and decision
    // outcome conditions, and SSA renaming across assignments and loops.
    accept_core(
        "N1-N5",
        "
        extern control step_down(x : u32) ⊢ x > 0
            ■ { next {y : u32} ⇐ y = x - 1 }

        pub control facts_flow(a : u32) ⊢ a ≥ 10 ∧ a ≤ 200
            ■ { done {out : u32} ⇐ out = a } :=
            ⊤ ▷ ~cur : u32 := a
            ⊤ ▷ d : Δ step_down(cur) ▸ next {y}
            d.next ▷ ⊢ y = a - 1
            d.next ▷ cur ← y + 1
            d.next ▷ ⊢ cur = a
            d.next ▷ ■ done {cur}
        ",
    );

    // [N5] rejection: after `cur ← cur + 1`, the old fact `cur = 5` no longer
    // holds for the new version of `cur`.
    reject_core(
        "P1",
        "
        pub control stale_version() ■ { done } :=
            ⊤ ▷ ~cur : u32 := 5
            ⊤ ▷ cur ← cur + 1
            ⊤ ▷ ⊢ cur = 5
            ⊤ ▷ ■ done
        ",
    );

    // [N5] rejection across a loop boundary: `acc` is modified inside the loop,
    // so `acc = 0` before the loop does not survive into or after the loop
    // without an invariant.
    reject_core(
        "P1",
        "
        pub control loop_clobbers_outer(n : u32) ■ { done } :=
            ⊤ ▷ ~acc : u32 := 0
            ⊤ ▷ lp : ↻ step(i : u32 := 0) {
                ⊤ ▷ t : ? i < n
                t.true ▷ acc ← 1
                t.true ▷ □ left
                t.false ▷ □ left
            } ▸ left
            lp.left ▷ ⊢ acc = 0
            lp.left ▷ ■ done
        ",
    );
}

#[test]
fn contract_acknowledgement_c2() {
    // [C2] acceptance: every alternative of the operation is listed.
    accept_core(
        "C2",
        "
        extern control two_way(x : u32) ■ { yes │ no }

        pub control handle_both(x : u32) ■ { done } :=
            ⊤ ▷ d : Δ two_way(x) ▸ yes │ no
            d.yes ∨ d.no ▷ ■ done
        ",
    );

    // [C2] rejection on a typed program whose decision lists fewer arms than
    // the callee's contract.
    let tree = text::parse(
        "
        extern control two_way(x : u32) ■ { yes │ no }

        pub control handle_one(x : u32) ■ { done } :=
            ⊤ ▷ d : Δ two_way(x) ▸ yes │ no
            d.yes ∨ d.no ▷ ■ done
        ",
    )
    .unwrap();
    let mut program = resolve::resolve(&tree).unwrap();
    let body = program.controls[1].body.as_mut().unwrap();
    if let villanelle_v2::typed::Command::Decide { arms, .. } =
        &mut body.bodies[0].statements[0].command
    {
        arms.pop();
    }
    let err = check::check(&program).expect_err("missing arm must fail C2");
    assert_eq!(err.clause, "C2");
}

#[test]
fn availability_clauses_o1_o2_o4_o6() {
    // [O1], [O2], [O4], [O6] acceptance: `v` is bound on disjoint histories
    // (`t.true` and `t.false`), read after the join, and a mutable outer
    // variable `m` bound on `t.true` is updated inside a loop and read under
    // `t.true`.
    accept_core(
        "O1-O6",
        "
        pub control avail_ok(flag : bool) ■ { done {res : u32} } :=
            ⊤ ▷ t : ? flag
            t.true ▷ v : u32 := 10
            t.false ▷ v : u32 := 20
            t.true ▷ ~m : u32 := 1
            ⊤ ▷ lp : ↻ step(i : u32 := 0) {
                t.true ▷ m ← 2
                ⊤ ▷ □ out
            } ▸ out
            t.true ▷ ⊢ m ≥ 1
            ⊤ ▷ ■ done {v}
        ",
    );

    // [O1] rejection: two bindings of `v` can both execute on the same feasible
    // history (`t1.true ∧ t2.true`).
    reject_core(
        "O1",
        "
        pub control double_bind(a : bool, b : bool) ■ { done {res : u32} } :=
            ⊤ ▷ t1 : ? a
            ⊤ ▷ t2 : ? b
            t1.true ▷ v : u32 := 1
            t2.true ▷ v : u32 := 2
            t1.true ∧ t2.true ▷ ■ done {v}
            ¬(t1.true ∧ t2.true) ▷ ■ done {0}
        ",
    );

    // [O2] rejection: `v` is bound only on `t.true`, but read on `⊤`.
    reject_core(
        "O2",
        "
        pub control read_unbound(flag : bool) ■ { done {res : u32} } :=
            ⊤ ▷ t : ? flag
            t.true ▷ v : u32 := 10
            ⊤ ▷ ■ done {v}
        ",
    );

    // [O4] rejection: mutable `~m` is bound only on `t.true`, but assigned on `⊤`.
    reject_core(
        "O4",
        "
        pub control assign_unbound(flag : bool) ■ { done } :=
            ⊤ ▷ t : ? flag
            t.true ▷ ~m : u32 := 10
            ⊤ ▷ m ← 20
            ⊤ ▷ ■ done
        ",
    );
}

#[test]
fn obligation_clauses_p1_to_p8() {
    // [P1] acceptance and rejection.
    accept_core(
        "P1",
        "
        pub control p1_ok(x : u32) ⊢ x < 100 ■ { done } :=
            ⊤ ▷ ⊢ x ≤ 99
            ⊤ ▷ ■ done
        ",
    );
    reject_core(
        "P1",
        "
        pub control p1_bad(x : u32) ⊢ x < 100 ■ { done } :=
            ⊤ ▷ ⊢ x ≤ 50
            ⊤ ▷ ■ done
        ",
    );

    // [P2] acceptance, entry rejection, and repetition (`↑`) rejection.
    accept_core(
        "P2",
        "
        pub control p2_ok(n : u32) ⊢ n ≤ 10 ■ { done } :=
            ⊤ ▷ lp : ↻ step(i : u32 := 0) {
                ⊢ i ≤ n
                ⊤ ▷ t : ? i < n
                t.true ▷ ↑ step(i + 1)
                t.false ▷ □ out
            } ▸ out
            lp.out ▷ ■ done
        ",
    );
    reject_core(
        "P2",
        "
        pub control p2_bad_entry(n : u32) ■ { done } :=
            ⊤ ▷ lp : ↻ step(i : u32 := 5) {
                ⊢ i ≤ 3
                ⊤ ▷ □ out
            } ▸ out
            lp.out ▷ ■ done
        ",
    );
    reject_core(
        "P2",
        "
        pub control p2_bad_again() ■ { done } :=
            ⊤ ▷ lp : ↻ step(i : u32 := 0) {
                ⊢ i ≤ 3
                ⊤ ▷ t : ? i ≤ 3
                t.true ▷ ↑ step(i + 1)
                t.false ▷ □ out
            } ▸ out
            lp.out ▷ ■ done
        ",
    );

    // [P3] acceptance and rejection for function and control preconditions.
    accept_core(
        "P3",
        "
        function dec(x : u32) ⊢ x > 0 : u32 := x - 1
        extern control req_pos(x : u32) ⊢ x > 0 ■ { ok }

        pub control p3_ok(x : u32) ■ { done } :=
            ⊤ ▷ t : ? x > 0
            t.true ▷ y : u32 := dec(x)
            t.true ▷ d : Δ req_pos(x) ▸ ok
            t.true ∧ d.ok ▷ ■ done
            t.false ▷ ■ done
        ",
    );
    reject_core(
        "P3",
        "
        function dec(x : u32) ⊢ x > 0 : u32 := x - 1

        pub control p3_bad_fn(x : u32) ■ { done {v : u32} } :=
            ⊤ ▷ ■ done {dec(x)}
        ",
    );
    reject_core(
        "P3",
        "
        extern control req_pos(x : u32) ⊢ x > 0 ■ { ok }

        pub control p3_bad_call(x : u32) ■ { done } :=
            ⊤ ▷ d : Δ req_pos(x) ▸ ok
            d.ok ▷ ■ done
        ",
    );

    // [P4] acceptance and rejection for exit contract condition `⇐ φₐ`.
    accept_core(
        "P4",
        "
        pub control p4_ok(x : u32) ⊢ x < 10
            ■ { small {v : u32} ⇐ v ≤ 10 } :=
            ⊤ ▷ ■ small {x + 1}
        ",
    );
    reject_core(
        "P4",
        "
        pub control p4_bad(x : u32) ⊢ x < 10
            ■ { small {v : u32} ⇐ v < 10 } :=
            ⊤ ▷ ■ small {x + 1}
        ",
    );

    // [P5]: Checked arithmetic, unary negation, fixed-width bounds (`[A1]`),
    // target-independent `usize` bounds (`[A2]`), and non-zero divisors.
    accept_core(
        "P5",
        "
        pub control p5_ok(a : u8, b : i8, n : usize) ⊢ a ≤ 200 ∧ b > -128 ∧ n ≤ 1000
            ■ { done {x : u8, y : i8, z : usize} } :=
            ⊤ ▷ t : ? a > 0
            t.true ▷ q : u8 := 200 ÷ a
            t.true ▷ r : u8 := 200 mod a
            ⊤ ▷ ■ done {a + 55, -b, n + 1}
        ",
    );
    // Overflow on `u8`: `a + 56` can reach 256 when `a = 200`.
    reject_core(
        "P5",
        "
        pub control p5_overflow_u8(a : u8) ⊢ a ≤ 200 ■ { done {x : u8} } :=
            ⊤ ▷ ■ done {a + 56}
        ",
    );
    // Overflow on unary negation of `i8`: `-(-128) = 128 > 127`.
    reject_core(
        "P5",
        "
        pub control p5_negate_i8_min(b : i8) ■ { done {y : i8} } :=
            ⊤ ▷ ■ done {-b}
        ",
    );
    // `[A2]` on `usize`: `n + 1` without an upper bound on `n` is rejected,
    // while `n ≤ 4294967294` (`2^32 - 2`) is accepted because `high(usize) ≥ 2^32 - 1`.
    accept_core(
        "A2-P5",
        "
        pub control usize_within_32bit(n : usize) ⊢ n ≤ 4294967294 ■ { done {z : usize} } :=
            ⊤ ▷ ■ done {n + 1}
        ",
    );
    reject_core(
        "P5",
        "
        pub control usize_unbounded(n : usize) ■ { done {z : usize} } :=
            ⊤ ▷ ■ done {n + 1}
        ",
    );
    // Division and remainder by a possibly-zero divisor fail [P5].
    reject_core(
        "P5",
        "
        pub control p5_div_zero(a : u32, b : u32) ■ { done {q : u32} } :=
            ⊤ ▷ ■ done {a ÷ b}
        ",
    );
    reject_core(
        "P5",
        "
        pub control p5_rem_zero(a : u32, b : u32) ■ { done {r : u32} } :=
            ⊤ ▷ ■ done {a mod b}
        ",
    );

    // [P6]: `⊥` is accepted when unreachable and rejected when reachable.
    accept_core(
        "P6",
        "
        extern control checked_sub(a : u32, b : u32)
            ■ { difference {value : u32} ⇐ value = a - b │ underflow ⇐ a < b }

        pub control spend(total : u32, used : u32) ■ { left {value : u32} │ over } :=
            ⊤ ▷ t : ? used > total
            t.true ▷ ■ over
            t.false ▷ d : Δ checked_sub(total, used) ▸ difference {value} │ underflow
            t.false ∧ d.underflow ▷ ⊥
            t.false ∧ d.difference ▷ ■ left {value}
        ",
    );
    reject_core(
        "P6",
        "
        extern control checked_sub(a : u32, b : u32)
            ■ { difference {value : u32} ⇐ value = a - b │ underflow ⇐ a < b }

        pub control spend_bug(total : u32, used : u32) ■ { left {value : u32} │ over } :=
            ⊤ ▷ t : ? used ≥ total
            t.false ▷ ■ over
            t.true ▷ d : Δ checked_sub(total, used) ▸ difference {value} │ underflow
            t.true ∧ d.underflow ▷ ⊥
            t.true ∧ d.difference ▷ ■ left {value}
        ",
    );

    // [P7]: Short-circuit evaluation order of `∧` and `∨` (`e₂` is checked
    // under `e₁` for `∧`, and under `¬e₁` for `∨`).
    accept_core(
        "P7",
        "
        pub control short_circuit_ok(x : u32) ■ { done {a : bool, b : bool} } :=
            ⊤ ▷ a : bool := x > 0 ∧ 100 ÷ x > 2
            ⊤ ▷ b : bool := x = 0 ∨ 100 ÷ x > 2
            ⊤ ▷ ■ done {a, b}
        ",
    );
    reject_core(
        "P5",
        "
        pub control short_circuit_bad(x : u32) ■ { done {a : bool} } :=
            ⊤ ▷ a : bool := x = 0 ∧ 100 ÷ x > 2
            ⊤ ▷ ■ done {a}
        ",
    );

    // [P8]: Function declarations have their body obligations checked under
    // parameter range facts and the function's precondition.
    accept_core(
        "P8",
        "
        function safe_step(x : u8) ⊢ x < 255 : u8 := x + 1

        pub control use_fn(x : u8) ⊢ x < 100 ■ { done {v : u8} } :=
            ⊤ ▷ ■ done {safe_step(x)}
        ",
    );
    reject_core(
        "P5",
        "
        function unsafe_step(x : u8) : u8 := x + 1

        pub control use_fn() ■ { done } :=
            ⊤ ▷ ■ done
        ",
    );
}

#[test]
fn effects_clause_f3() {
    // [F3] acceptance: `pub` control lists `uses io`; dead call on an
    // infeasible history does not require the effect; private surface control
    // infers `uses io`.
    accept_core(
        "F3",
        "
        extern control write_byte(b : u8) ■ { ok } uses io

        pub control allowed(b : u8) ■ { done } uses io :=
            ⊤ ▷ d : Δ write_byte(b) ▸ ok
            d.ok ▷ ■ done

        pub control dead_effect_call(b : u8) ■ { done } :=
            ⊤ ▷ t : ? b < 0
            t.true ▷ d : Δ write_byte(b) ▸ ok
            t.true ∧ d.ok ▷ ■ done
            t.false ▷ ■ done
        ",
    );

    // [F3] rejection in core: calling `write_byte` on a feasible history without `uses io`.
    reject_core(
        "F3",
        "
        extern control write_byte(b : u8) ■ { ok } uses io

        pub control forbidden(b : u8) ■ { done } :=
            ⊤ ▷ d : Δ write_byte(b) ▸ ok
            d.ok ▷ ■ done
        ",
    );

    // [F3] in Rails surface syntax: private control infers `uses io`, while a
    // `pub` caller without `uses io` is rejected by `[F3]`.
    accept_rails(
        "F3-surface-ok",
        "\
extern control write_byte(b: u8) ■ ok uses io

control helper(b: u8) ■ done
│ write_byte(b)
│ ■ done
╵

pub control entry(b: u8) ■ done uses io
│ helper(b)
│ ■ done
╵
",
    );
    reject_rails(
        "F3",
        "\
extern control write_byte(b: u8) ■ ok uses io

control helper(b: u8) ■ done
│ write_byte(b)
│ ■ done
╵

pub control entry(b: u8) ■ done
│ helper(b)
│ ■ done
╵
",
    );
}

#[test]
fn fact_logic_axioms_a7_a8_a9_i10_and_chvatal_gomory_j3() {
    // [A7]: Division and remainder by a constant (`e₁ = k·q + r`, `0 ≤ r < |k|`).
    accept_core(
        "A7",
        "
        pub control div_mod_const(x : u32) ⊢ x ≤ 100 ■ { done } :=
            ⊤ ▷ q : u32 := x ÷ 4
            ⊤ ▷ r : u32 := x mod 4
            ⊤ ▷ ⊢ r ≤ 3 ∧ q ≤ 25 ∧ x = 4 * q + r
            ⊤ ▷ ■ done
        ",
    );

    // [A8]: Division and remainder by a non-constant term (`t ≥ 1, s ≥ 0` and
    // `t ≤ -1, s ≥ 0`).
    accept_core(
        "A8",
        "
        pub control div_mod_var(a : u32, d : u32, s : i32, t : i32)
            ⊢ d > 0 ∧ s ≥ 0 ∧ s ≤ 100 ∧ t < 0 ∧ t ≥ -50
            ■ { done } :=
            ⊤ ▷ r : u32 := a mod d
            ⊤ ▷ q : u32 := a ÷ d
            ⊤ ▷ ⊢ r < d ∧ r ≤ a ∧ q ≤ a
            ⊤ ▷ qs : i32 := s ÷ t
            ⊤ ▷ rs : i32 := s mod t
            ⊤ ▷ ⊢ qs ≥ -s ∧ qs ≤ 0 ∧ rs ≥ 0 ∧ rs ≤ -t - 1
            ⊤ ▷ ■ done
        ",
    );

    // [A9]: Product bounds from declared intervals (`[0, 7] * [0, 7] ⊆ [0, 49]`,
    // `[-7, 7] * [-7, 7] ⊆ [-49, 49]`, and `u8 * u8` fitting in `u16`).
    accept_core(
        "A9",
        "
        pub control product_bounds(a : u8, s : i8) ■ { done {p : u8, q : i8} } :=
            ⊤ ▷ p : u8 := (a mod 8) * ((a ÷ 2) mod 8)
            ⊤ ▷ ⊢ p ≤ 49
            ⊤ ▷ q : i8 := (s mod 8) * (-(s mod 8))
            ⊤ ▷ ⊢ q ≥ -49 ∧ q ≤ 49
            ⊤ ▷ ■ done {p, q}
        ",
    );

    // [I10]: Pure operation congruence (`alt_f` and `pay_{f, a, i}`): calling a
    // pure extern control twice with equal arguments cannot take two different
    // alternatives, and on the same alternative yields equal payloads.
    accept_core(
        "I10",
        "
        extern control lookup(key : u32)
            ■ { found {val : u32} │ missing }

        pub control pure_congruence(k1 : u32, k2 : u32) ⊢ k1 = k2 ■ { done } :=
            ⊤ ▷ d1 : Δ lookup(k1) ▸ found {v1} │ missing
            ⊤ ▷ d2 : Δ lookup(k2) ▸ found {v2} │ missing
            d1.found ∧ d2.missing ▷ ⊥
            d1.missing ∧ d2.found ▷ ⊥
            d1.found ∧ d2.found ▷ ⊢ v1 = v2
            d1.found ∧ d2.found ▷ ■ done
            d1.missing ∧ d2.missing ▷ ■ done
        ",
    );

    // [V3] Round: `x = 2 * q` and `x = 2 * r + 1` have rational solutions and
    // no integer one. Replacing `x` leaves `2 * q - 2 * r = 1`, which rounds
    // to a contradiction.
    let report = accept_core(
        "V3",
        "
        pub control parity_impossible(x : i32, q : i32, r : i32)
            ⊢ q ≥ -100 ∧ q ≤ 100 ∧ r ≥ -100 ∧ r ≤ 100
            ■ { done } :=
            ⊤ ▷ t1 : ? x = 2 * q
            ⊤ ▷ t2 : ? x = 2 * r + 1
            t1.true ∧ t2.true ▷ ⊥
            ¬(t1.true ∧ t2.true) ▷ ■ done
        ",
    );
    let saw_round = report.certificates.iter().any(|proved| {
        proved
            .certificate
            .lemmas()
            .any(|lemma| lemma.proof.rounds())
    });
    assert!(saw_round, "expected a [V3] Round step in a certificate");
}

/// Review finding RC12. The procedure is exact on integers ([J5]): a
/// precondition with rational solutions and no integer one makes `⊥`
/// unreachable, and the proof splits. It gives up only at the counted limit
/// of [J6], which is reported as the compiler's limit and never as a verdict
/// on the program.
#[test]
fn the_procedure_is_exact_on_integers_and_gives_up_only_at_a_counted_limit() {
    let source = "
        pub control c(x : i32, y : i32)
            ⊢ 11 * x + 13 * y ≥ 27 ∧ 11 * x + 13 * y ≤ 45 ∧ 7 * x - 9 * y ≥ -10 ∧ 7 * x - 9 * y ≤ 4
            ■ { r } :=
            ⊤ ▷ ⊥
    ";
    let report = accept_core("J5", source);
    assert!(
        report.certificates.iter().any(|proved| proved
            .certificate
            .lemmas()
            .any(|lemma| lemma.proof.splits() > 0)),
        "only a split refutes the precondition"
    );

    // With three steps the same question has no answer. That is an error
    // of its own kind, with no counterexample.
    let error = facts::with_step_limit(3, || check_core(source)).expect_err("no answer");
    assert_eq!(error.clause, "J6", "{error}");
    assert!(error.counterexample.is_none());
    assert!(
        error.to_string().contains("limit of 3 steps"),
        "the report names the limit: {error}"
    );

    // An obligation that does not hold is refuted with a model, not with a
    // limit: `x` and `y` may be 2 and 1.
    let error = reject_core(
        "P6",
        "
        pub control c(x : i32, y : i32)
            ⊢ 11 * x + 13 * y ≥ 27 ∧ 11 * x + 13 * y ≤ 45 ∧ 7 * x - 9 * y ≥ -10 ∧ 7 * x - 9 * y ≤ 5
            ■ { r } :=
            ⊤ ▷ ⊥
        ",
    );
    assert!(error.counterexample.is_some());
}

/// Review finding RC12, the rest of it. The procedure is complete without
/// bounds. The precondition speaks of the difference of two parameters, so
/// its four rows bound neither, and the splits on one of them do not end:
/// the answer was the limit of [J6]. The Omega test refutes the rows by
/// their splinters, and the kernel validates its proof from the text.
#[test]
fn a_condition_without_a_bound_is_decided_by_the_omega_test() {
    let source = "
        pub control c(u : i64, v : i64, y : i64)
            ⊢ 11 * (u - v) + 13 * y ≥ 27 ∧ 11 * (u - v) + 13 * y ≤ 45 ∧ 7 * (u - v) - 9 * y ≥ -10 ∧ 7 * (u - v) - 9 * y ≤ 4
            ■ { r } :=
            ⊤ ▷ ⊥
    ";
    let before = counts::now();
    let report = accept_core("J5", source);
    let done = counts::now().since(&before);
    assert_eq!(done.omega_tests, 1, "{done}");
    assert_eq!(done.splinters, 16, "{done}");
    assert!(
        report.certificates.iter().any(|proved| proved
            .certificate
            .lemmas()
            .any(|lemma| lemma.proof.splits() >= 16)),
        "the proof splits for every splinter"
    );
    let text = report.certificate_text().expect("a text");
    assert_eq!(
        certificate::validate(&text),
        Ok(report.certificates.len()),
        "the text validates"
    );

    // One more value of the last row, and the obligation does not hold:
    // the difference may be 2 and `y` 1.
    let error = reject_core(
        "P6",
        "
        pub control c(u : i64, v : i64, y : i64)
            ⊢ 11 * (u - v) + 13 * y ≥ 27 ∧ 11 * (u - v) + 13 * y ≤ 45 ∧ 7 * (u - v) - 9 * y ≥ -10 ∧ 7 * (u - v) - 9 * y ≤ 5
            ■ { r } :=
            ⊤ ▷ ⊥
        ",
    );
    assert!(error.counterexample.is_some());

    // The limit of [J6] remains for a search that is too long. With
    // `1 ≤ m·x - (m - 1)·y ≤ 3` and `4 ≤ y ≤ m` there is no `x`, every `y`
    // has a rational one, and the splinters are about `m`: a million.
    let wedge = "
        pub control c(x : i64, y : i64)
            ⊢ 1000000 * x - 999999 * y ≥ 1 ∧ 1000000 * x - 999999 * y ≤ 3 ∧ y ≥ 4 ∧ y ≤ 1000000
            ■ { r } :=
            ⊤ ▷ ⊥
    ";
    let before = counts::now();
    let error = facts::with_step_limit(100_000, || check_core(wedge)).expect_err("no answer");
    let done = counts::now().since(&before);
    assert_eq!(error.clause, "J6", "{error}");
    assert!(error.counterexample.is_none());
    assert!(done.splinters > 1_000, "{done}");
}

/// Review finding RC11. Whether a history is feasible is an entailment like
/// any other: a history that is ruled out is ruled out by a certificate that
/// the kernel validated ([V1]), and the certificate is listed.
#[test]
fn an_infeasible_history_is_ruled_out_by_a_validated_certificate() {
    let report = accept_core(
        "V1",
        "
        extern control read(port : u32) ■ { value {v : u32} │ closed } uses io

        pub control c(a : u8) ■ { r } :=
            ⊤ ▷ t : ? a > 255
            t.true ▷ d : Δ read(1) ▸ value {v} │ closed
            ⊤ ▷ ■ r
        ",
    );
    let feasibility: Vec<_> = report
        .certificates
        .iter()
        .filter(|proved| proved.clause == "N1")
        .collect();
    assert!(
        !feasibility.is_empty(),
        "the decision on `read` needs `uses io` unless its history is infeasible"
    );
    for proved in feasibility {
        kernel_says(&report, proved, &proved.certificate)
            .expect("the kernel validates the certificate");
    }
}

#[test]
fn certificate_kernel_rejects_corrupted_proofs_v1_to_v5() {
    let report = accept_core(
        "V1-V5",
        "
        extern control checked_sub(a : u32, b : u32)
            ■ { difference {value : u32} ⇐ value = a - b │ underflow ⇐ a < b }

        pub control spend(total : u32, used : u32) ■ { left {value : u32} │ over } :=
            ⊤ ▷ t : ? used > total
            t.true ▷ ■ over
            t.false ▷ d : Δ checked_sub(total, used) ▸ difference {value} │ underflow
            t.false ∧ d.underflow ▷ ⊥
            t.false ∧ d.difference ▷ ⊢ value ≤ total
            t.false ∧ d.difference ▷ ■ left {value}
        ",
    );
    assert!(
        !report.certificates.is_empty(),
        "expected validated certificates"
    );
    for proved in &report.certificates {
        kernel_says(&report, proved, &proved.certificate)
            .expect("the kernel validates every certificate of the check");
        let printed = proved.certificate.to_string();
        assert!(
            printed.contains("certificate (premises:"),
            "the text of a certificate:\n{printed}"
        );
    }

    // The certificate of `value ≤ total`: it needs the range of `used`
    // ([A1]), the fact that `checked_sub` states, and a lemma.
    let proved = report
        .certificates
        .iter()
        .find(|proved| {
            proved.certificate.lemmas().next().is_some()
                && proved.certificate.instances().next().is_some()
        })
        .expect("a certificate with an instance and a lemma");
    let whole = &proved.certificate;
    let without = |drop: fn(&Part) -> bool| Certificate {
        parts: whole
            .parts
            .iter()
            .filter(|part| !drop(part))
            .cloned()
            .collect(),
    };
    let with_proof = |proof: Proof| Certificate {
        parts: whole
            .parts
            .iter()
            .map(|part| match part {
                Part::Lemma(lemma) => {
                    let mut lemma = lemma.clone();
                    lemma.proof = proof.clone();
                    Part::Lemma(lemma)
                }
                other => other.clone(),
            })
            .collect(),
    };
    let with_part = |part: Part| {
        let mut certificate = whole.clone();
        certificate.parts.push(part);
        certificate
    };
    let refused = |certificate: &Certificate, why: &str| {
        assert!(
            kernel_says(&report, proved, certificate).is_err(),
            "the kernel must refuse {why}"
        );
    };

    // [V2]: the Boolean step is recomputed. Without its lemmas, without its
    // instances or without its facts, the certificate leaves a case open.
    refused(
        &without(|part| matches!(part, Part::Lemma(_))),
        "a certificate without its lemmas",
    );
    refused(
        &without(|part| matches!(part, Part::Instance(_))),
        "a certificate without its instances",
    );
    refused(
        &without(|part| matches!(part, Part::Fact(_))),
        "a certificate without its facts",
    );

    // [V3]: the steps of a proof.
    refused(
        &with_proof(Proof {
            steps: vec![
                Step::Literal(0),
                Step::Combine(vec![(0, Int::from_i128(-1))]),
            ],
            end: End::Close(1),
        }),
        "a sum with a negative multiplier",
    );
    refused(
        &with_proof(Proof {
            steps: vec![
                Step::Literal(0),
                Step::Combine(vec![(99, Int::from_i128(1))]),
            ],
            end: End::Close(1),
        }),
        "a sum of a row that is not on the path",
    );
    refused(
        &with_proof(Proof {
            steps: vec![Step::Literal(0)],
            end: End::Close(0),
        }),
        "a branch that closes on a row that is no contradiction",
    );

    // [V2], review finding RC9: an instance is named, and the kernel makes
    // its formula. A name that is not the name of an instance is refused,
    // even beside a certificate that is complete without it.
    let terms = report.bodies[proved.body].terms.len();
    refused(
        &with_part(Part::Instance(Instance::Term(terms))),
        "an instance of a term that the query does not have",
    );
    let names: Vec<usize> = whole
        .instances()
        .filter_map(|instance| match instance {
            Instance::Term(term) => Some(*term),
            _ => None,
        })
        .collect();
    refused(
        &with_part(Part::Instance(Instance::Pair(names[0], names[0]))),
        "an instance for two terms of which the theory says nothing together",
    );
    refused(
        &with_part(Part::Instance(Instance::Frame {
            update: names[0],
            element: names[0],
            original: names[0],
        })),
        "a frame instance for a term that is no update",
    );
    refused(
        &with_part(Part::Instance(Instance::Extension {
            structure: 0,
            left: names[0],
            left_fields: Vec::new(),
            right: names[0],
            right_fields: Vec::new(),
        })),
        "an extension instance for a struct that the program does not have",
    );

    // [V2]: a premise is read from the checker's list, by its position.
    let body = &report.bodies[proved.body];
    refused(
        &with_part(Part::Fact(body.facts.len())),
        "a fact that the checker did not state",
    );
    refused(
        &with_part(Part::Structure(body.structure.len())),
        "a formula that is not in `Ω`",
    );

    // [V1], review finding RC10: the kernel is told the goal by the checker.
    // The same certificate is no answer to another question: here, whether
    // the premises alone have no model.
    let other = body.query(villanelle_v2::bdd::TRUE);
    assert!(
        kernel::validate(&other, whole).is_err(),
        "the kernel must refuse a certificate as the answer to another goal"
    );
    // And the kernel reads only what it is given: a certificate with no
    // part is an answer to a goal that is false, and to no other.
    let nothing = Certificate::default();
    assert!(kernel::validate(&body.query(villanelle_v2::bdd::FALSE), &nothing).is_ok());
    refused(&nothing, "a certificate that names nothing");
}

#[test]
fn counterexample_clauses_m1_to_m6() {
    // [M1], [M2], [M6]: Counterexample includes history witness, integer
    // valuation satisfying all active facts and negating the obligation, and
    // readable display.
    let err = reject_core(
        "P1",
        "
        pub control cex_basic(x : u8) ⊢ x ≥ 10 ■ { done } :=
            ⊤ ▷ t : ? x < 20
            t.true ▷ ⊢ x < 15
            t.true ▷ ■ done
            t.false ▷ ■ done
        ",
    );
    let cex = err.counterexample.expect("counterexample for P1");
    assert!(cex.history.contains(&("t".to_string(), "true".to_string())));
    let x_str = cex.values.get("x").expect("valuation for x");
    let x_val = Int::parse(x_str).expect("integer value for x");
    assert!(
        x_val >= Int::from_i128(15) && x_val < Int::from_i128(20),
        "x = {x_val} must satisfy 15 <= x < 20"
    );

    // [M3]: Nonlinear incompleteness note when a nonlinear product is treated
    // as an abstract term with `[A9]` bounds.
    let err_nl = reject_core(
        "P1",
        "
        pub control cex_nonlinear(a : u8, b : u8) ■ { done } :=
            ⊤ ▷ p : u8 := (a mod 8) * (b mod 8)
            ⊤ ▷ ⊢ p ≠ 11
            ⊤ ▷ ■ done
        ",
    );
    let cex_nl = err_nl
        .counterexample
        .expect("counterexample for nonlinear P1");
    assert!(
        cex_nl.assumed_remark.is_some(),
        "expected [M3] nonlinear remark on unproved product obligation"
    );
    assert!(
        cex_nl.to_string().contains("depends on `*`"),
        "expected [M3] text in counterexample output:\n{cex_nl}"
    );

    // [M4]: Loop boundary note when an obligation fails inside a loop body.
    let err_loop = reject_core(
        "P1",
        "
        pub control cex_loop(n : u32) ■ { done } :=
            ⊤ ▷ lp : ↻ step(i : u32 := 0) {
                ⊢ i ≤ 10
                ⊤ ▷ ⊢ i < 10
                ⊤ ▷ □ out
            } ▸ out
            lp.out ▷ ■ done
        ",
    );
    let cex_loop = err_loop.counterexample.expect("counterexample inside loop");
    assert!(
        cex_loop.in_loop,
        "expected [M4] loop boundary note inside loop body"
    );
    assert!(
        cex_loop.to_string().contains("start of an iteration"),
        "expected [M4] text in counterexample output:\n{cex_loop}"
    );
}

#[test]
fn surface_files_and_generated_valid_programs_pass_the_checker() {
    for path in [
        "tests/slice1_surface/spend.rails",
        "tests/slice1_surface/show_file.rails",
        "tests/slice1_surface/groups_and_auto.rails",
        "tests/slice1_surface/loops_and_paths.rails",
    ] {
        let source = std::fs::read_to_string(path).unwrap();
        accept_rails(path, &source);
    }

    // The fixed program of the first harness, with 80 sets of numbers: the
    // checker accepts each, and a kernel that saw nothing of the check
    // validates every certificate again.
    let mut total_certificates = 0usize;
    for seed in 1..=80 {
        let mut rng = Rng::new(seed);
        let syntax_program = generate::template(&mut rng);
        let program = resolve::resolve(&syntax_program).unwrap();
        let report = check::check(&program).unwrap_or_else(|error| {
            panic!(
                "seed {seed}: the template is rejected: {error}\n{}",
                syntax_program.print()
            )
        });
        total_certificates += report.certificates.len();
    }
    assert!(
        total_certificates >= 80 * 10,
        "expected at least 800 validated certificates across 80 seeds, got {total_certificates}"
    );

    // Programs of the generator, which differ in shape. Seeds 1 to 40 are
    // tried with their runs in `tests/harness.rs`; these are others.
    let mut total_certificates = 0usize;
    for seed in 41..=50 {
        let syntax_program = fuzz::program_of(seed);
        let program = resolve::resolve(&syntax_program).unwrap();
        let report = check::check(&program).unwrap_or_else(|error| {
            panic!(
                "seed {seed}: a generated program is rejected: {error}\n{}",
                syntax_program.print()
            )
        });
        report
            .revalidate()
            .unwrap_or_else(|error| panic!("seed {seed}: the kernel rejected {error}"));
        total_certificates += report.certificates.len();
    }
    assert!(
        total_certificates >= 10 * 50,
        "expected at least 500 validated certificates across 10 seeds, got {total_certificates}"
    );
}

/// Every mutant of a generated program that has a stuck run is rejected:
/// by `resolve`, or by the checker. The runs of a mutant are drawn for its
/// own preconditions, so that a run that is stuck is the program's doing.
#[test]
fn every_stuck_mutant_of_a_generated_program_is_rejected() {
    let config = Config {
        fuel: 5_000,
        ..Config::default()
    };
    let mut stuck: std::collections::BTreeMap<mutate::Kind, usize> = Default::default();
    for seed in 1..=4 {
        let tree = fuzz::program_of(seed);
        for mutant in mutate::mutate(&tree) {
            let Ok(typed) = resolve::resolve(&mutant.program) else {
                continue;
            };
            let mut rng = Rng::new(seed);
            let runs = generate::entry_runs(&mut rng, &typed, &config, 4);
            let Class::Stuck(state) = mutate::classify(&mutant, &runs, seed, &config) else {
                continue;
            };
            *stuck.entry(mutant.kind).or_default() += 1;
            assert!(
                check::check(&typed).is_err(),
                "seed {seed}: {:?} in `{}` ({}) is stuck (X{} {}: {}) and the checker accepts it:\n{}",
                mutant.kind,
                mutant.control,
                mutant.detail,
                state.state,
                state.clause,
                state.detail,
                mutant.program.print()
            );
        }
    }
    // A dropped invariant leaves no run stuck: the oracle does not ask for
    // one. Every other kind does.
    for kind in [
        mutate::Kind::RemoveArm,
        mutate::Kind::RemoveDisposition,
        mutate::Kind::DropGuard,
        mutate::Kind::ShiftLiteral,
        mutate::Kind::FlipComparison,
    ] {
        assert!(
            stuck.get(&kind).copied().unwrap_or(0) > 0,
            "no stuck mutant of the kind {kind:?}: {stuck:?}"
        );
    }
    let total: usize = stuck.values().sum();
    assert!(total >= 60, "{total} stuck mutants: {stuck:?}");
}

#[test]
fn every_stuck_mutation_and_dropped_invariant_is_rejected_by_the_checker() {
    let config = Config {
        fuel: 5_000,
        ..Config::default()
    };
    let mut stuck_mutants = 0usize;
    let mut dropped_invariants = 0usize;

    for seed in 1..=8 {
        let mut rng = Rng::new(seed);
        let syntax_program = generate::template(&mut rng);
        let typed_program = resolve::resolve(&syntax_program).unwrap();
        let runs = generate::sample_runs(&mut rng, &typed_program, &config);

        for mutant in mutate::mutate(&syntax_program) {
            let class = mutate::classify(&mutant, &runs, seed * 100, &config);
            let is_stuck = matches!(class, Class::Stuck(_));
            let is_drop_inv = mutant.kind == mutate::Kind::DropInvariant;
            if !is_stuck && !is_drop_inv {
                continue;
            }
            if is_stuck {
                stuck_mutants += 1;
            }
            if is_drop_inv {
                dropped_invariants += 1;
            }
            let rejected = match resolve::resolve(&mutant.program) {
                Err(_) => true,
                Ok(resolved) => check::check(&resolved).is_err(),
            };
            assert!(
                rejected,
                "seed {seed} ({:?}, {}, class {:?}) was NOT rejected by resolve or check:\n{}",
                mutant.kind,
                mutant.detail,
                class,
                mutant.program.print()
            );
        }
    }
    assert!(
        stuck_mutants >= 180,
        "expected >= 180 stuck mutants, got {stuck_mutants}"
    );
    assert_eq!(dropped_invariants, 8, "expected 8 DropInvariant mutants");
}

#[test]
fn u16_warns_when_alternative_is_proved_impossible_without_bottom() {
    // [U16]: When the fact logic proves that an alternative of a decision
    // cannot happen and the arm is not `⊥`, the compiler warns and suggests `⊥`.
    let with_exit_instead_of_bottom = "\
extern control checked_sub(a: u32, b: u32)
    ■ difference {value: u32} ⇐ value = a - b
    ■ underflow ⇐ a < b

pub control spend(total: u32, used: u32) ■ left {value: u32} │ over
│ ? used > total → ■ over
│ Δ checked_sub(total, used): difference {value} │ underflow → ■ over
│ ■ left {value}
╵
//! warn U16
";
    let report = villanelle_v2::script::check_surface(with_exit_instead_of_bottom);
    assert!(
        report.failures.is_empty(),
        "expected U16 warning, got failures: {:?}",
        report.failures
    );

    // When the arm IS marked `→ ⊥`, no [U16] warning is emitted.
    let with_bottom = "\
extern control checked_sub(a: u32, b: u32)
    ■ difference {value: u32} ⇐ value = a - b
    ■ underflow ⇐ a < b

pub control spend(total: u32, used: u32) ■ left {value: u32} │ over
│ ? used > total → ■ over
│ Δ checked_sub(total, used): difference {value} │ underflow → ⊥
│ ■ left {value}
╵
";
    let prog = villanelle_v2::load_surface(with_bottom).unwrap();
    let checked = check::check(&prog).unwrap();
    assert!(
        checked.warnings.is_empty(),
        "expected no U16 warning when `→ ⊥` is used, got {:?}",
        checked.warnings
    );

    // Pure operation Determinism ([I10]) also triggers [U16] when a second call
    // with the same arguments leaves a contradicting arm without `→ ⊥`.
    let pure_second_call = "\
extern control classify(x: u32) ■ low │ high

pub control twice(x: u32) ■ same │ diff
│ Δ classify(x)
│ ├ low →
│ │ ┆ Δ classify(x): low → ■ same │ high → ■ diff
│ └ high → ■ same
╵
//! warn U16
";
    let report2 = villanelle_v2::script::check_surface(pure_second_call);
    assert!(
        report2.failures.is_empty(),
        "expected U16 warning on second pure call, got failures: {:?}",
        report2.failures
    );
}

/// The certificate text of a check, and the work of the search as counts.
fn text_and_counts(program: &typed::Program) -> (String, Counts) {
    let before = counts::now();
    let report = check::check(program).expect("the program is accepted");
    let done = counts::now().since(&before);
    (report.certificate_text().expect("a text"), done)
}

/// The surface programs of the three slices and the kernel program, and
/// generated programs, each with its expansion.
fn trees_for_repetition() -> Vec<(String, syntax::Program)> {
    let mut trees = Vec::new();
    for directory in [
        "slice1_surface",
        "slice2_surface",
        "slice3_surface",
        "kernels",
    ] {
        let root = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("tests")
            .join(directory);
        let mut paths: Vec<_> = std::fs::read_dir(&root)
            .expect("a directory of programs")
            .map(|entry| entry.expect("an entry").path())
            .filter(|path| {
                path.extension()
                    .is_some_and(|extension| extension == "rails")
            })
            .collect();
        paths.sort();
        for path in paths {
            let source = std::fs::read_to_string(&path).expect("a readable program");
            let tree = surface::elaborate_with_warnings(&source)
                .unwrap_or_else(|error| panic!("{}: {error}", path.display()))
                .closed_program()
                .unwrap_or_else(|error| panic!("{}: {error}", path.display()));
            trees.push((path.display().to_string(), tree));
        }
    }
    for seed in 1..=4 {
        trees.push((format!("seed {seed}"), fuzz::program_of(seed)));
    }
    let expanded: Vec<_> = trees
        .iter()
        .map(|(name, tree)| {
            let expansion = expand::expand(tree).unwrap_or_else(|error| panic!("{name}: {error}"));
            (format!("the expansion of {name}"), expansion)
        })
        .collect();
    trees.extend(expanded);
    trees
}

/// [J6] makes the limit a count so that an answer does not depend on the
/// machine. It must not depend on the run either: a program that is checked
/// again, on another thread, gives the same certificate text and the same
/// counts. The checker once numbered the terms of a loop in the
/// order of a hash table, which differs from table to table.
#[test]
fn a_check_is_the_same_every_time() {
    let trees = trees_for_repetition();
    assert!(trees.len() >= 30, "{} programs", trees.len());
    let mut certificates = 0;
    for (name, tree) in &trees {
        let first = {
            let program = resolve::resolve(tree).unwrap_or_else(|error| panic!("{name}: {error}"));
            text_and_counts(&program)
        };
        let elsewhere = std::thread::scope(|scope| {
            scope
                .spawn(|| {
                    let program = resolve::resolve(tree).expect("resolved before");
                    text_and_counts(&program)
                })
                .join()
                .expect("the thread ends")
        });
        assert!(
            first.0 == elsewhere.0,
            "{name}: the text differs on the second check"
        );
        assert_eq!(first.1, elsewhere.1, "{name}");
        certificates += first
            .0
            .lines()
            .filter(|line| line.starts_with("goal "))
            .count();
    }
    assert!(certificates >= 2_000, "{certificates} certificates");
}

/// Review finding RC16, held by counts: the data kernel of slice 2 and its
/// expansion are checked with a search that stays small. Before the search
/// looked for a model ahead of the rounded sums, the expansion took 2,538
/// theory checks and its exchanges wrote 29.7 million entries of tableaus.
#[test]
fn the_search_stays_small_on_the_kernel_program_of_slice_two() {
    let tree = surface::elaborate(include_str!("kernels/slice2_data.rails")).expect("elaborated");
    let expansion = expand::expand(&tree).expect("expanded");
    for (name, tree) in [("the program", &tree), ("its expansion", &expansion)] {
        let program = resolve::resolve(tree).expect("resolved");
        let before = counts::now();
        let report = check::check(&program).unwrap_or_else(|error| panic!("{name}: {error}"));
        let done = counts::now().since(&before);
        report.revalidate().expect("the kernel validates again");
        assert!(report.certificates.len() >= 170, "{name}");
        assert!(done.theory_checks <= 900, "{name}: {done}");
        assert!(done.entries <= 400_000, "{name}: {done}");
        assert!(done.tableaus <= done.theory_checks, "{name}: {done}");
    }
}

/// The exit condition `7 ≥ r0` holds of
/// `v17 * 5 mod 4 + v17 mod 4 * (v17 mod 8) mod 6` for `-18 ≤ v17 ≤ 18`,
/// and it takes the remainders case by case to see it. The program is a
/// mutant of a generated one (seed 18, a literal 3 shifted to 4). The
/// search adds every instance that a model fails, and one candidate of this
/// question then had rows that the splits did not decide. The question
/// reached the limit of [J6] until the theory check was complete, and the
/// Omega test refuted that candidate. Since an instance of [A7] has one row
/// for its case (review finding RC35) the candidates have no row `t ≤ 0`
/// beside `0 ≤ t`, that candidate does not arise, and the splits decide
/// every one; `a_condition_without_a_bound_is_decided_by_the_omega_test`
/// holds the Omega test.
#[test]
fn a_condition_on_remainders_and_products_is_decided() {
    let program = load(include_str!("kernels/remainders_and_products.core")).expect("resolved");
    let before = counts::now();
    let report = check::check(&program).unwrap_or_else(|error| panic!("{error}"));
    let done = counts::now().since(&before);
    report.revalidate().expect("the kernel validates again");
    assert!(
        report.certificates.len() >= 300,
        "{}",
        report.certificates.len()
    );
    assert!(done.splits <= 20_000, "{done}");
    assert!(done.theory_checks <= 800, "{done}");
    assert!(done.entries <= 8_000_000, "{done}");
}

/// Review finding RC35. A name that several quotients divide has an
/// instance of [A7] for each, and each asks which case holds. The second
/// case said `t ≤ 0`, a row of its own, so the diagram kept both rows of a
/// name open while the instances of the other names were conjoined between
/// them, and it doubled and more with every name: the program below, eight
/// names each taken modulo 2 to 5 and added up, made 1.6 million nodes.
/// The cases are told apart by `0 ≤ t` and its complement now, and it makes
/// about 133,000. A program of slice 4 reached the limit of [J6] that way
/// (seed 376 of the generator).
#[test]
fn the_quotients_of_one_name_keep_the_diagram_small_rc35() {
    let names: Vec<String> = (0..8).map(|index| format!("a{index}")).collect();
    let values: Vec<u64> = (0..8).map(|index| 7 * index + 5).collect();
    let terms: Vec<String> = (2..6)
        .flat_map(|k| names.iter().map(move |name| format!("{name} mod {k}")))
        .collect();
    let total: u64 = (2..6)
        .flat_map(|k| values.iter().map(move |value| value % k))
        .sum();
    let source = format!(
        "control c({}) ■ {{ done {{r0 : usize}} }}\n⊤ ▷ v1 : usize := {}\n⊤ ▷ ■ done {{v1}}\n\n//! run c({}) => done done {{{total}}}\n",
        names
            .iter()
            .map(|name| format!("{name} : usize"))
            .collect::<Vec<_>>()
            .join(", "),
        terms.join(" + "),
        values
            .iter()
            .map(u64::to_string)
            .collect::<Vec<_>>()
            .join(", "),
    );
    let report = villanelle_v2::script::check(&source);
    assert!(
        report.failures.is_empty() && report.runs == 1 && report.stuck.is_empty(),
        "{:?}\n{source}",
        report.failures
    );
    let before = counts::now();
    let checked = accept_core("RC35", &source);
    let done = counts::now().since(&before);
    assert!(!checked.certificates.is_empty(), "{done}");
    assert!(done.nodes <= 300_000, "{done}");
    assert!(done.entries <= 8_000_000, "{done}");
}

/// Review finding RC35, the rest. The rows of a candidate could name a
/// quotient or a product without its instance, which the search added only
/// when a model failed it. Then nothing bounded the term, and the theory
/// check looked among unbounded rows for an integer point that the instance
/// would have bounded or excluded at once: one candidate of 189 rows of the
/// program below was decided neither by the Omega test nor by the splits in
/// 40 million steps, and the question reached the limit of [J6]. The search
/// adds the instance of every term that the rows mention before it checks
/// them, and the program is accepted with no split.
#[test]
fn the_nested_quotients_of_rc35_are_decided() {
    let source = include_str!("kernels/nested_quotients.core");
    let report = villanelle_v2::script::check(source);
    assert!(
        report.failures.is_empty() && report.runs == 1 && report.stuck.is_empty(),
        "{:?}",
        report.failures
    );
    let before = counts::now();
    let checked = accept_core("RC35", source);
    let done = counts::now().since(&before);
    assert!(checked.certificates.len() >= 500, "{done}");
    assert!(done.splits <= 1_000, "{done}");
    assert!(done.theory_checks <= 600, "{done}");
    assert!(done.entries <= 1_000_000, "{done}");
}

/// Review finding RC38. Nested calls of a function that takes remainders,
/// found by the generator of slice 4 (seed 9890) after RC35 was closed: one
/// candidate held the band of a quotient that its contradiction does not
/// need, and the Omega test, which chose the removal with the fewest
/// splinters however many rows it added, reached the limit of [J6] on it.
#[test]
fn the_nested_functions_of_rc38_are_decided() {
    let source = include_str!("kernels/nested_functions.core");
    let report = villanelle_v2::script::check(source);
    assert!(
        report.failures.is_empty() && report.runs == 1 && report.stuck.is_empty(),
        "{:?}",
        report.failures
    );
    let before = counts::now();
    let checked = accept_core("RC38", source);
    let done = counts::now().since(&before);
    assert!(checked.certificates.len() >= 190, "{done}");
    assert!(done.splits <= 60_000, "{done}");
    assert!(done.entries <= 12_000_000, "{done}");
}

/// Review finding RC35, a mutant that it made slow. The product of two
/// remainders of one name has the planes of [A9], and the candidate that
/// cost the most had them without the bands of the two quotients: the Omega
/// test spent half of a million steps on it and the splits found its model
/// after that, and the mutant was rejected after 9.5 minutes. Each question
/// is decided now in a tenth of the steps that [J6] allows.
#[test]
fn a_product_of_remainders_is_bounded_before_it_is_checked_rc35() {
    let source = include_str!("kernels/products_of_remainders.core");
    let report = villanelle_v2::script::check(source);
    assert!(
        report.failures.is_empty() && report.runs == 1 && report.stuck.len() == 1,
        "{:?}",
        report.failures
    );
    let before = counts::now();
    let error = facts::with_step_limit(200_000, || check_core(source)).expect_err("rejected");
    let done = counts::now().since(&before);
    assert_eq!(error.clause, "P1", "{error}");
    assert!(error.counterexample.is_some(), "{error}");
    assert!(done.entries <= 10_000_000, "{done}");
}

/// Review finding RC22, held by counts. Four programs of the generator of
/// slice 2 with structs, vectors and strings, on which the checker gave no
/// answer in two minutes or answered after a minute with more than a
/// gigabyte of diagram. The model of a candidate had one number, zero, for
/// every constructor term that the candidate did not speak of, and for
/// every class of terms that it only said were equal. So the model failed
/// the instance "equal constructor terms have equal arguments" for every
/// two terms with different arguments, the search added them all, and the
/// diagram of the conjunction had hundreds of thousands of nodes for each
/// of the lemmas about the order of the numbers. A model now has a number
/// for a content (`facts/completion.rs`), and the nodes that the diagrams
/// of a check hold are a count.
#[test]
fn the_diagram_stays_small_on_programs_with_constructor_terms() {
    for (name, source) in [
        (
            "structs in loops",
            include_str!("kernels/structs_in_loops.core"),
        ),
        (
            "structs of bools",
            include_str!("kernels/structs_of_bools.core"),
        ),
        (
            "faults and boundaries",
            include_str!("kernels/faults_and_boundaries.core"),
        ),
        (
            "boundaries in works",
            include_str!("kernels/boundaries_in_works.core"),
        ),
    ] {
        let program = load(source).unwrap_or_else(|error| panic!("{name}: {error}"));
        let before = counts::now();
        let report = check::check(&program).unwrap_or_else(|error| panic!("{name}: {error}"));
        let done = counts::now().since(&before);
        report.revalidate().expect("the kernel validates again");
        assert!(report.certificates.len() >= 150, "{name}");
        assert!(done.theory_checks <= 500, "{name}: {done}");
        assert!(done.premises <= 1_500, "{name}: {done}");
        assert!(done.nodes <= 150_000, "{name}: {done}");
    }
}

/// Review finding RC22, the part of the theory check. One candidate of this
/// program had no model: a product of two remainders is at least 12, with
/// the four rows that [A9] gives a product and the rows of eight quotients.
/// The splits went on with it for 26,213 tableaus, in which the exchanges
/// wrote 81 million entries, before the Omega test refuted it in seven
/// splinters; the test was then asked as soon as a search without a turn
/// had found nothing, and this program needed it. Since the search adds the
/// instances of the terms of a candidate before it checks the rows (review
/// finding RC35), that candidate does not arise: the splits decide every
/// one, in a few thousand entries. The Omega test is held by
/// `a_condition_without_a_bound_is_decided_by_the_omega_test`.
#[test]
fn rows_that_kept_the_splits_are_decided_rc22() {
    let program = load(include_str!("kernels/exchanges.core")).expect("resolved");
    let before = counts::now();
    let report = check::check(&program).unwrap_or_else(|error| panic!("{error}"));
    let done = counts::now().since(&before);
    report.revalidate().expect("the kernel validates again");
    assert!(report.certificates.len() >= 100);
    assert!(done.theory_checks <= 150, "{done}");
    assert!(done.entries <= 1_000_000, "{done}");
}

/// A node that a diagram grows by in a question is a step of [J6]. The
/// conjunction of the premises can be far larger than the premises, and a
/// search that counted candidates, exchanges and splits alone was bounded
/// in none of the memory it took (review finding RC22). The body below has
/// sixteen tests of one name; every question about it is small in what the
/// search counted before, and the diagram is what the limit ends.
#[test]
fn the_nodes_of_a_diagram_are_steps_j6() {
    let mut source = String::from("pub control c(x : i32)\n    ■ { r } :=\n");
    for index in 0..16 {
        source.push_str(&format!("    ⊤ ▷ t{index} : ? x < {index}\n"));
    }
    source.push_str("    ⊤ ▷ ⊢ x ≤ 2147483647\n    ⊤ ▷ ■ r\n");
    let before = counts::now();
    let report = accept_core("P1", &source);
    let done = counts::now().since(&before);
    assert!(!report.certificates.is_empty());
    let other_steps = done.candidates + done.tableaus + done.exchanges + done.splits;
    assert!(other_steps < 60, "{done}");
    assert!(done.nodes > 60, "{done}");

    let error = facts::with_step_limit(60, || check_core(&source)).expect_err("no answer");
    assert_eq!(error.clause, "J6", "{error}");
    assert!(error.counterexample.is_none());
}

/// The program is stuck in the oracle in the way its directive says, and the
/// checker refuses it by `clause`.
fn stuck_and_rejected(clause: &str, source: &str) -> check::Error {
    let report = villanelle_v2::script::check(source);
    assert!(
        report.failures.is_empty() && report.runs > 0 && !report.stuck.is_empty(),
        "[{clause}] the oracle does not find the program stuck: {:?}\n{source}",
        report.failures
    );
    reject_core(clause, source)
}

/// The program runs to its end in the oracle, as its directive says, and the
/// checker accepts it.
fn done_and_accepted(clause: &str, source: &str) -> CheckedProgram {
    let report = villanelle_v2::script::check(source);
    assert!(
        report.failures.is_empty() && report.runs > 0 && report.stuck.is_empty(),
        "[{clause}] the oracle does not run the program to its end: {:?}\n{source}",
        report.failures
    );
    accept_core(clause, source)
}

/// The history of a use of the root parameter used to exhaust [J6]
/// after the last bounds check, while collecting mentions for [L2].
#[test]
fn updating_slot_links_does_not_query_a_restart_of_the_root_rc57() {
    let source = include_str!("kernels/rc57_slot_links.core");
    let checked = done_and_accepted("RC57", source);
    assert!(!checked.certificates.is_empty());
    let stuck = source
        .replace("spare ≥ len(links)", "spare > len(links)")
        .replace("=> done broken {}", "=> stuck X7 E-Index");
    stuck_and_rejected("P5", &stuck);
}

/// First ask all eight independent questions, then ask a follow-up to
/// each affirmative reply. The two scripts take and skip every follow-up.
fn interleaved_decisions() -> String {
    let mut source =
        String::from("extern control coin() ■ { yes │ no }\n\npub control c() ■ { ok } :=\n");
    for i in 0..8 {
        source.push_str(&format!(
            "    ⊤ ▷ first{i} : Δ coin() ▸ yes {{}} │ no {{}}\n"
        ));
    }
    for i in 0..8 {
        source.push_str(&format!(
            "    first{i}.yes ▷ next{i} : Δ coin() ▸ yes {{}} │ no {{}}\n"
        ));
    }
    source.push_str("    ⊤ ▷ ■ ok\n");
    for script in [vec!["coin -> yes"; 16], vec!["coin -> no"; 8]] {
        source.push_str(&format!(
            "//! run c() with [{}] => done ok\n",
            script.join("; ")
        ));
    }
    source
}

#[test]
fn guarded_sites_share_their_parents_diagram_rc44() {
    let source = interleaved_decisions();
    let before = counts::now();
    let report = done_and_accepted("RC44", &source);
    let work = counts::now().since(&before);
    assert_eq!(report.certificates.len(), 9);
    // Source-order variables used 107,229 nodes on the same questions.
    assert!(work.nodes < 30_000, "{work}");
}

#[test]
fn the_witness_gives_interleaved_sites_in_program_order_m2() {
    let guard = (0..8)
        .map(|i| format!("next{i}.yes"))
        .collect::<Vec<_>>()
        .join(" ∧ ");
    let source = interleaved_decisions()
        .replace("    ⊤ ▷ ■ ok", &format!("    {guard} ▷ ⊥\n    ⊤ ▷ ■ ok"))
        .replacen("=> done ok", "=> stuck X6 E-Impossible", 1);
    let error = stuck_and_rejected("P6", &source);
    let history = error
        .counterexample
        .expect("the failed obligation has a witness")
        .history;
    let expected = ["first", "next"]
        .into_iter()
        .flat_map(|prefix| (0..8).map(move |i| (format!("{prefix}{i}"), "yes".to_string())))
        .collect::<Vec<_>>();
    assert_eq!(history, expected);
}

/// With an effectful host the answers to successive calls can differ.
/// Without pure-call facts this isolates the cost of the Boolean structure.
#[test]
fn independent_host_replies_keep_a_small_history_rc44() {
    let source = interleaved_decisions()
        .replace("yes │ no }", "yes │ no } uses flips")
        .replace("ok } :=", "ok } uses flips :=");
    let mixed = ["coin -> yes", "coin -> no"].repeat(6).join("; ");
    let source = format!("{source}//! run c() with [{mixed}] => done ok\n");
    let before = counts::now();
    let checked = done_and_accepted("RC44", &source);
    let work = counts::now().since(&before);
    // A declaration-order diagram used 6,250 nodes. This query has no
    // arithmetic candidates or pure-call equalities.
    assert_eq!(work.theory_checks, 0);
    assert!(work.nodes < 1_200, "{work}");
    assert_eq!(
        certificate::validate(&checked.certificate_text().unwrap()),
        Ok(1)
    );
    let stuck = source
        .replace("    ⊤ ▷ ■ ok", "    ⊤ ▷ ⊥")
        .replace("=> done ok", "=> stuck X6 E-Impossible");
    stuck_and_rejected("P6", &stuck);
}

#[test]
fn the_three_quotient_programs_of_rc39_have_answers() {
    for (source, returned, expected) in [
        (
            include_str!("kernels/rc39_seed2929.core"),
            "■ none {v2 - v2, v27 * 0 = 1 ∨ v30 - v30 ≤ 0}",
            "done none {0, true}",
        ),
        (
            include_str!("kernels/rc39_seed4677.core"),
            "■ ok {-f1(p2, 7) ≤ v1 ÷ -1, 1 * (-1 + 0)}",
            "done ok {true, -1}",
        ),
        (
            include_str!("kernels/rc39_seed9950.core"),
            "■ some {32766, v5 + v5}",
            "done some {32766, -16}",
        ),
    ] {
        done_and_accepted("RC39", source);
        let stuck = source
            .replace(returned, "⊥")
            .replace(expected, "stuck X6 E-Impossible");
        stuck_and_rejected("P6", &stuck);
    }
}

/// A model of the return history must satisfy its loop and call facts. A
/// reachable impossible statement in the same place still has a model.
#[test]
fn a_large_history_is_decided_in_both_directions_rc42() {
    let source = include_str!("kernels/rc42_history.core");
    done_and_accepted("RC42", source);
    let stuck = source
        .replace("b9.done ∨ b9.done ▷ ■ left {}", "b9.done ∨ b9.done ▷ ⊥")
        .replace("=> done left {}", "=> stuck X6 E-Impossible");
    stuck_and_rejected("P6", &stuck);
}

/// A fault reaches the inner map contingency in each reduction of the
/// original program. Replacing the escalation by an impossible command
/// gives an actual stuck history in both.
#[test]
fn the_map_contingencies_of_rc46_have_answers() {
    for source in [
        include_str!("kernels/rc46_map_feasibility.core"),
        include_str!("kernels/rc46_reduced_map_history.core"),
    ] {
        done_and_accepted("RC46", source);
        let stuck = source
            .replace("⊤ ▷ escalate", "⊤ ▷ ⊥")
            .replace("done ok {}", "stuck X6 E-Impossible");
        stuck_and_rejected("P6", &stuck);
    }
}

/// The two translations of a conditional have equal values in every model.
#[test]
fn the_repeated_conditional_of_rc46_has_an_answer() {
    let source = include_str!("kernels/rc46_repeated_conditional.core");
    done_and_accepted("RC46", source);
    let stuck = source
        .replace("⊤ ▷ ⊢ v2 = ", "⊤ ▷ ⊢ v2 ≠ ")
        .replace("done ok {}", "stuck X7 E-Oblige");
    stuck_and_rejected("P1", &stuck);
}

/// Review finding RC56, found by the campaign of slice 5 on seed 4955. A
/// conditional that is not a formula was a fresh name each time the
/// checker translated it ([I14]), and a function is unfolded where it is
/// called, so the obligation below, which repeats the bind before it, had
/// a name of its own for each conditional of the two calls of `f0`, and a
/// quotient and a product of its own above each. The two sides were equal
/// only through the arithmetic of those terms, and the question reached
/// the limit of [J6] after two million nodes of diagrams. A conditional is
/// one name for each condition and pair of branches now.
#[test]
fn a_conditional_written_twice_is_one_name_rc56() {
    let source = include_str!("kernels/rc56_nested_conditionals.core");
    let report = villanelle_v2::script::check(source);
    assert!(
        report.failures.is_empty() && report.runs == 2 && report.stuck.is_empty(),
        "{:?}",
        report.failures
    );
    let before = counts::now();
    let checked = accept_core("RC56", source);
    let done = counts::now().since(&before);
    assert!(!checked.certificates.is_empty(), "{done}");
    assert!(done.nodes <= 20_000, "{done}");
    let stuck = source
        .replace("⊤ ▷ ⊢ v18 = f0(", "⊤ ▷ ⊢ v18 ≠ f0(")
        .replace("done low {}", "stuck X7 E-Oblige");
    let refused = stuck_and_rejected("P1", &stuck);
    assert!(refused.counterexample.is_some(), "{refused}");
}

/// Review finding RC56, the other side. Conditionals that differ in their
/// condition or in a branch are two names, and an obligation that equates
/// them is refused where a run tells them apart.
#[test]
fn conditionals_that_differ_are_two_names_rc56() {
    let base = "pub control differ(p : i64) ■ { ok {} }\n⊤ ▷ v1 : i64 := ? p > 0 → 1 │ 2\n⊤ ▷ ⊢ v1 = (? p > 0 → 1 │ 2)\n⊤ ▷ ■ ok {}\n\n//! run differ(5) => done ok {}\n//! run differ(-5) => done ok {}\n";
    done_and_accepted("RC56", base);
    for (other, stuck_at) in [
        ("(? p < 0 → 1 │ 2)", &["5", "-5"][..]),
        ("(? p > 0 → 4 │ 2)", &["5"][..]),
        ("(? p > 0 → 1 │ 3)", &["-5"][..]),
    ] {
        let mut source = base.replace("⊢ v1 = (? p > 0 → 1 │ 2)", &format!("⊢ v1 = {other}"));
        for input in stuck_at {
            source = source.replace(
                &format!("differ({input}) => done ok {{}}"),
                &format!("differ({input}) => stuck X7 E-Oblige"),
            );
        }
        stuck_and_rejected("P1", &source);
    }
}

/// The shifted modulus disagrees at 13. The coarse model of saturating
/// multiplication may report another input, so replay the concrete witness.
#[test]
fn the_shifted_modulus_of_seed_four_gets_an_arithmetic_answer() {
    let source = include_str!("kernels/seed4-integer-search.core");
    let error = stuck_and_rejected("P1", source);
    assert!(error.counterexample.is_some());

    let original = source
        .replace("v4 mod 8) mod 7", "v4 mod 8) mod 6")
        .replace("stuck X7 E-Oblige", "done miss {-1, 4.0}");
    let checked = done_and_accepted("P1", &original);
    assert!(!checked.certificates.is_empty());
}

#[test]
fn the_limits_of_a_type_are_its_least_and_greatest_value_e_limit_a2() {
    // Phase 5 (corpus limit O13): `i64.min` guards a negation, as the corpus
    // interpreter does. Without the guard the negation of the least value
    // overflows, and the oracle and the checker both say so.
    done_and_accepted(
        "P5",
        "control negate(a : i64) ■ { result {value : i64} │ overflow }
⊤ ▷ t : ? a = i64.min
t.true ▷ ■ overflow
⊤ ▷ ■ result {-a}

//! run negate(-9223372036854775808) => done overflow
//! run negate(9223372036854775807) => done result {-9223372036854775807}
",
    );
    stuck_and_rejected(
        "P5",
        "control negate(a : i64) ■ { result {value : i64} │ overflow }
⊤ ▷ t : ? a = i64.max
t.true ▷ ■ overflow
⊤ ▷ ■ result {-a}

//! run negate(-9223372036854775808) => stuck X7 E-Arith
",
    );
    // `usize.max` is the constant of [A2]: a subtraction from it of a
    // `usize` stays in range, an addition to it does not, and it is at
    // least `2^32 - 1` on every target.
    done_and_accepted(
        "P5",
        "control below(a : usize) ■ { result {value : usize} ⇐ value ≤ usize.max ∧ value ≥ 4294967295 - a }
⊤ ▷ ⊢ usize.max ≥ 4294967295
⊤ ▷ ■ result {usize.max - a}

//! run below(1) => done result {18446744073709551614}
",
    );
    stuck_and_rejected(
        "P5",
        "control above(a : usize) ■ { result {value : usize} }
⊤ ▷ ■ result {usize.max + a}

//! run above(1) => stuck X7 E-Arith
",
    );
    // The limit of a type is a value of it: `u8.max` bounds a `u8` that the
    // precondition keeps below it, and not one that it does not.
    done_and_accepted(
        "P5",
        "control next(a : u8) ⊢ a < u8.max ■ { result {value : u8} }
⊤ ▷ ■ result {a + 1}

//! run next(254) => done result {255}
",
    );
    stuck_and_rejected(
        "P5",
        "control next(a : u8) ⊢ a ≤ u8.max ■ { result {value : u8} }
⊤ ▷ ■ result {a + 1}

//! run next(255) => stuck X7 E-Arith
",
    );
}

#[test]
fn a_conversion_fits_its_target_type_unless_every_value_does_e_convert_p5_i6() {
    // Phase 5, Numbers. A narrowing conversion is proved from a test before
    // it, and refused without one, where the oracle is stuck.
    done_and_accepted(
        "P5",
        "control narrow(a : u32) ■ { small {value : u8} │ large }
⊤ ▷ t : ? a ≤ u32(u8.max)
t.false ▷ ■ large
⊤ ▷ ■ small {u8(a)}

//! run narrow(255) => done small {255}
//! run narrow(256) => done large
",
    );
    stuck_and_rejected(
        "P5",
        "control narrow(a : u32) ■ { small {value : u8} │ large }
⊤ ▷ t : ? a ≤ u32(u16.max)
t.false ▷ ■ large
⊤ ▷ ■ small {u8(a)}

//! run narrow(256) => stuck X7 E-Convert
",
    );
    // A change of sign at one width: the sign is a fact like any other.
    done_and_accepted(
        "P5",
        "control unsigned(a : i32) ⊢ a ≥ 0 ■ { result {value : u32} }
⊤ ▷ ■ result {u32(a)}

//! run unsigned(2147483647) => done result {2147483647}
",
    );
    stuck_and_rejected(
        "P5",
        "control unsigned(a : i32) ⊢ a ≥ -1 ■ { result {value : u32} }
⊤ ▷ ■ result {u32(a)}

//! run unsigned(-1) => stuck X7 E-Convert
",
    );
    // Every value of the source is a value of the target: no obligation,
    // whatever the width of `usize` ([A2]) between 32 and 64 bits.
    done_and_accepted(
        "P5",
        "control widen(a : u8, b : i8, c : u32, d : usize) ■ { wide {w : u32, x : i64, y : usize, z : u64} }
⊤ ▷ ■ wide {u32(a), i64(b), usize(c), u64(d)}

//! run widen(255, -128, 4294967295, 18446744073709551615) => done wide {255, -128, 4294967295, 18446744073709551615}
",
    );
    // A `u64` is not a `usize` on a target of 32 bits, nor a `usize` a
    // `u32` on one of 64.
    stuck_and_rejected(
        "P5",
        "control address(a : u64) ■ { result {value : usize} }
⊤ ▷ ■ result {usize(a)}

//! run address(4294967296) usize 32 => stuck X7 E-Convert
",
    );
    done_and_accepted(
        "P5",
        "control address(a : u64) ■ { result {value : usize} │ far }
⊤ ▷ t : ? a ≤ 4294967295
t.false ▷ ■ far
⊤ ▷ ■ result {usize(a)}

//! run address(4294967295) usize 32 => done result {4294967295}
//! run address(4294967296) usize 32 => done far
",
    );
    stuck_and_rejected(
        "P5",
        "control index(a : usize) ■ { result {value : u32} }
⊤ ▷ ■ result {u32(a)}

//! run index(4294967296) => stuck X7 E-Convert
",
    );
    // [I6]: a conversion denotes the same integer, so the product of two
    // `u32` converted to `u64` fits `u64` (fact logic, section 10.4), and a
    // condition may say what the converted value is. The product taken
    // before the conversion is a `u32`, and overflows.
    done_and_accepted(
        "P5",
        "control area(width : u32, height : u32) ■ { result {value : u64} ⇐ value = u64(width) * u64(height) }
⊤ ▷ ■ result {u64(width) * u64(height)}

//! run area(4294967295, 4294967295) => done result {18446744065119617025}
",
    );
    stuck_and_rejected(
        "P5",
        "control area(width : u32, height : u32) ■ { result {value : u64} }
⊤ ▷ ■ result {u64(width * height)}

//! run area(65536, 65536) => stuck X7 E-Arith
",
    );
    // A proved conversion is a fact afterwards ([P7]): the second
    // conversion of the same value needs nothing more, and the condition
    // that the value round-trips holds.
    done_and_accepted(
        "P5",
        "control twice(a : i64) ⊢ a ≥ -128 ∧ a ≤ 127 ■ { result {small : i8, same : i64} ⇐ i64(small) = a ∧ same = a }
⊤ ▷ x := i8(a)
⊤ ▷ ■ result {x, i64(x)}

//! run twice(-128) => done result {-128, -128}
",
    );
    stuck_and_rejected(
        "P4",
        "control twice(a : i64) ⊢ a ≥ -128 ∧ a ≤ 127 ■ { result {small : i8} ⇐ i64(small) = a + 1 }
⊤ ▷ ■ result {i8(a)}

//! run twice(5) => stuck X7 E-Exit
",
    );
}

#[test]
fn a_total_operator_has_no_obligation_and_the_facts_of_a11_e_arith_i6() {
    // Phase 5, Numbers. The checked sum overflows and is refused; the
    // wrapping and saturating sums of the same operands are accepted.
    stuck_and_rejected(
        "P5",
        "control next(a : u8) ■ { result {value : u8} }
⊤ ▷ ■ result {a + 1}

//! run next(255) => stuck X7 E-Arith
",
    );
    done_and_accepted(
        "P5",
        "control next(a : u8) ■ { result {wrapped : u8, capped : u8} }
⊤ ▷ ■ result {a +% 1, a +| 1}

//! run next(255) => done result {0, 255}
",
    );
    // The operands keep their obligations.
    stuck_and_rejected(
        "P5",
        "control next(a : u8, b : u8) ■ { result {value : u8} }
⊤ ▷ ■ result {(a * 2) +% b}

//! run next(128, 0) => stuck X7 E-Arith
",
    );
    // [A11]: in range, a wrapping sum is the sum; past the greatest value it
    // is the sum less the number of values, and not the sum.
    done_and_accepted(
        "P4",
        "control sum(a : u8, b : u8) ⊢ a ≤ 100 ∧ b ≤ 100 ■ { result {value : u8} ⇐ value = a + b }
⊤ ▷ ■ result {a +% b}

//! run sum(100, 100) => done result {200}
",
    );
    stuck_and_rejected(
        "P4",
        "control sum(a : u8, b : u8) ⊢ a ≤ 200 ∧ b ≤ 100 ■ { result {value : u8} ⇐ value = a + b }
⊤ ▷ ■ result {a +% b}

//! run sum(200, 100) => stuck X7 E-Exit
",
    );
    done_and_accepted(
        "P4",
        "control sum(a : u8, b : u8) ⊢ a ≥ 200 ∧ b ≥ 100 ■ { result {value : u8} ⇐ value = a + b - 256 }
⊤ ▷ ■ result {a +% b}

//! run sum(255, 255) => done result {254}
",
    );
    // A saturating difference stops at the least value, and only there.
    done_and_accepted(
        "P4",
        "control left(a : i8, b : i8) ⊢ b ≥ 0 ■ { result {value : i8} ⇐ value ≤ a ∧ value ≥ -128 }
⊤ ▷ ■ result {a -| b}

//! run left(-128, 127) => done result {-128}
",
    );
    stuck_and_rejected(
        "P4",
        "control left(a : i8, b : i8) ⊢ b ≥ 0 ■ { result {value : i8} ⇐ value = a - b }
⊤ ▷ ■ result {a -| b}

//! run left(-128, 1) => stuck X7 E-Exit
",
    );
    // `usize` wraps at `usize.max + 1`, whatever the target ([A2]).
    done_and_accepted(
        "P4",
        "control round(a : usize) ⊢ a = usize.max ■ { result {value : usize} ⇐ value = 0 }
⊤ ▷ ■ result {a +% 1}

//! run round(4294967295) usize 32 => done result {0}
",
    );
    // A wrapping product has only the range of its type ([A1]), and two
    // products of equal operands are one value (congruence): `c` is a name
    // of its own, equal to `b`.
    done_and_accepted(
        "P4",
        "control twice(a : u16, b : u16) ■ { result {first : u16, second : u16} ⇐ first = second }
⊤ ▷ c := b
⊤ ▷ ■ result {a *% b, a *% c}

//! run twice(300, 300) => done result {24464, 24464}
",
    );
    stuck_and_rejected(
        "P4",
        "control twice(a : u16, b : u16) ■ { result {first : u16, second : u16} ⇐ first = second }
⊤ ▷ ■ result {a *% b, b *% (a +% 1)}

//! run twice(300, 300) => stuck X7 E-Exit
",
    );
}

#[test]
fn a_float_is_opaque_and_its_comparisons_are_symbols_e_float_i6() {
    // Phase 5, Numbers (the author's choice of 7 December 2026). For
    // integers a test that `x < y` is false gives `x ≥ y`; for floats it
    // does not, since NaN is unordered, and the oracle is stuck there.
    stuck_and_rejected(
        "P4",
        "control at_least(x : f64, y : f64) ■ { result {value : f64} ⇐ value ≥ y }
⊤ ▷ t : ? x < y
t.true ▷ ■ result {y}
⊤ ▷ ■ result {x}

//! run at_least(3.0, 2.0) => done result {3.0}
//! run at_least(NaN, 2.0) => stuck X7 E-Exit
",
    );
    // The same comparison of the same values is the same symbol: a test
    // proves the condition that says what it tested.
    done_and_accepted(
        "P4",
        "control below(x : f64, y : f64) ■ { below {value : f64} ⇐ value < y │ other }
⊤ ▷ t : ? x < y
t.true ▷ ■ below {x}
⊤ ▷ ■ other

//! run below(1.0, 2.0) => done below {1.0}
//! run below(NaN, 2.0) => done other
",
    );
    // `=` of floats is not the equality of the logic: `x = x` is false for
    // NaN, and nothing proves it.
    stuck_and_rejected(
        "P4",
        "control same(x : f64) ■ { result {value : f64} ⇐ value = x }
⊤ ▷ ■ result {x}

//! run same(1.5) => done result {1.5}
//! run same(NaN) => stuck X7 E-Exit
",
    );
    // A precondition on floats is proved from a test of the same
    // comparison, and refused without one.
    done_and_accepted(
        "P3",
        "control positive(a : f64) ⊢ a > 0.0 ■ { result {value : f64} }
⊤ ▷ ■ result {a}

control caller(a : f64) ■ { result {value : f64} │ other }
⊤ ▷ t : ? a > 0.0
t.true ▷ p : Δ positive(a) ▸ result {value}
p.result ▷ ■ result {value}
⊤ ▷ ■ other

//! run caller(0.5) => done result {0.5}
//! run caller(NaN) => done other
//! run caller(-0.0) => done other
",
    );
    stuck_and_rejected(
        "P3",
        "control positive(a : f64) ⊢ a > 0.0 ■ { result {value : f64} }
⊤ ▷ ■ result {a}

control caller(a : f64) ■ { result {value : f64} │ other }
⊤ ▷ t : ? a ≥ 0.0
t.true ▷ p : Δ positive(a) ▸ result {value}
p.result ▷ ■ result {value}
⊤ ▷ ■ other

//! run caller(0.0) => stuck X7 E-Call
",
    );
    // A float operation has no obligation: a division by zero is a value.
    done_and_accepted(
        "P5",
        "control ratio(a : f64, b : f64) ■ { result {value : f64} }
⊤ ▷ ■ result {a ÷ b + f64(b) * -1.5}

//! run ratio(1.0, 0.0) => done result {inf}
//! run ratio(0.0, 0.0) => done result {NaN}
",
    );
    // The integer of a decided conversion has the range of its type, and
    // nothing more: its successor is refused where the oracle overflows.
    stuck_and_rejected(
        "P5",
        "control next(x : f32) ■ { result {value : u8} │ outside }
⊤ ▷ t : Δ u8(x) ▸ truncated {value} │ outside {}
t.truncated ▷ ■ result {value + 1}
⊤ ▷ ■ outside

//! run next(254.5) => done result {255}
//! run next(255.5) => stuck X7 E-Arith
",
    );
    done_and_accepted(
        "P5",
        "control next(x : f32) ■ { result {value : u8} │ outside }
⊤ ▷ t : Δ u8(x) ▸ truncated {value} │ outside {}
t.truncated ▷ u : ? value < 255
u.true ▷ ■ result {value + 1}
⊤ ▷ ■ outside

//! run next(254.5) => done result {255}
//! run next(255.5) => done outside
//! run next(NaN) => done outside
",
    );
}

#[test]
fn a_recursive_call_is_checked_against_the_contract_of_its_callee_e_call_p3_p4() {
    // Phase 5 (corpus, section 5): a control may invoke itself, and the
    // contract is all that the caller knows of the call, at every depth.
    // A precondition that the recursive call keeps is proved from the
    // caller's own; one that it breaks three calls down is refused, and the
    // oracle is stuck there.
    done_and_accepted(
        "P3",
        "control climb(n : u8) ⊢ n ≤ 5 ■ { peak {value : u8} ⇐ value = 5 }
⊤ ▷ t : ? n ≥ 4
t.true ▷ ■ peak {5}
⊤ ▷ r : Δ climb(n + 2) ▸ peak {v}
⊤ ▷ ■ peak {v}

//! run climb(1) => done peak {5}
//! run climb(4) => done peak {5}
",
    );
    stuck_and_rejected(
        "P3",
        "control climb(n : u8) ⊢ n ≤ 5 ■ { peak {value : u8} }
⊤ ▷ t : ? n = 5
t.true ▷ ■ peak {n}
⊤ ▷ r : Δ climb(n + 2) ▸ peak {v}
⊤ ▷ ■ peak {v}

//! run climb(2) => stuck X7 E-Call
",
    );
    // The exit is proved from the condition of the inner call, which is the
    // control's own: an induction that the checker does not see as one.
    done_and_accepted(
        "P4",
        "control count(n : u32) ■ { total {value : u32} ⇐ value = n }
⊤ ▷ t : ? n = 0
t.true ▷ ■ total {0}
⊤ ▷ r : Δ count(n - 1) ▸ total {rest}
⊤ ▷ ■ total {rest + 1}

//! run count(4) => done total {4}
",
    );
    stuck_and_rejected(
        "P4",
        "control count(n : u32) ■ { total {value : u32} ⇐ value = n }
⊤ ▷ t : ? n = 0
t.true ▷ ■ total {1}
⊤ ▷ r : Δ count(n - 1) ▸ total {rest}
⊤ ▷ ■ total {rest + 1}

//! run count(4) => stuck X7 E-Exit
",
    );
    // Through another control: what `odd` says of its result is what `even`
    // assumes, and the other way round.
    done_and_accepted(
        "P4",
        "control even(n : u32) ■ { yes ⇐ n mod 2 = 0 │ no ⇐ n mod 2 = 1 }
⊤ ▷ t : ? n = 0
t.true ▷ ■ yes
⊤ ▷ r : Δ odd(n - 1) ▸ yes │ no
r.yes ▷ ■ yes
⊤ ▷ ■ no

control odd(n : u32) ■ { yes ⇐ n mod 2 = 1 │ no ⇐ n mod 2 = 0 }
⊤ ▷ t : ? n = 0
t.true ▷ ■ no
⊤ ▷ r : Δ even(n - 1) ▸ yes │ no
r.yes ▷ ■ yes
⊤ ▷ ■ no

//! run even(6) => done yes
//! run odd(6) => done no
//! run even(3) => done no
",
    );
    stuck_and_rejected(
        "P4",
        "control even(n : u32) ■ { yes ⇐ n mod 2 = 0 │ no ⇐ n mod 2 = 1 }
⊤ ▷ t : ? n = 0
t.true ▷ ■ yes
⊤ ▷ r : Δ odd(n - 1) ▸ yes │ no
r.yes ▷ ■ no
⊤ ▷ ■ yes

control odd(n : u32) ■ { yes ⇐ n mod 2 = 1 │ no ⇐ n mod 2 = 0 }
⊤ ▷ t : ? n = 0
t.true ▷ ■ no
⊤ ▷ r : Δ even(n - 1) ▸ yes │ no
r.yes ▷ ■ yes
⊤ ▷ ■ no

//! run even(2) => stuck X7 E-Exit
",
    );
}

#[test]
fn a_fresh_tick_budget_does_not_inherit_the_sampling_phase_rc45() {
    use std::cell::Cell;
    use std::panic::{AssertUnwindSafe, catch_unwind};

    fn remaining(prior: u32) -> u32 {
        std::thread::spawn(move || {
            for _ in 0..prior {
                counts::count(|_| ());
            }
            counts::set_tick_limit(Some(1));
            let calls = Cell::new(0);
            let stopped = catch_unwind(AssertUnwindSafe(|| {
                for _ in 0..=4096 {
                    calls.set(calls.get() + 1);
                    counts::count(|_| ());
                }
            }));
            counts::set_tick_limit(None);
            assert!(stopped.is_err_and(|e| e.is::<counts::OutOfTime>()));
            calls.get()
        })
        .join()
        .expect("probe thread")
    }

    for prior in [0, 1, 2048, 4095, 4096, 8191] {
        assert_eq!(remaining(prior), 4096, "prior = {prior}");
    }

    // Same-thread repeatability on a real checked program whose work fits
    // within one full 4,096-count block (~900 counted calls), so an unreset
    // `TICKS = 4095` falsely aborts it with `[J6]` while a fresh phase accepts.
    let mut source = String::from("pub control c(x : i32) ■ { r } :=\n");
    for index in 0..8 {
        source.push_str(&format!("    ⊤ ▷ t{index} : ? x < {index}\n"));
    }
    source.push_str("    ⊤ ▷ ⊢ x ≤ 2147483647\n    ⊤ ▷ ■ r\n//! run c(0) => done r\n");
    let baseline = counts::now();
    done_and_accepted("RC45", &source);
    let needed = counts::now().since(&baseline);
    assert!(needed.queries > 0 && needed.nodes < 4096, "{needed}");

    let program = load(&source).expect("resolved");
    for prior in [0u32, 4095] {
        for _ in 0..prior {
            counts::count(|_| ());
        }
        counts::set_tick_limit(Some(2));
        let checked = catch_unwind(AssertUnwindSafe(|| check::check(&program)));
        counts::set_tick_limit(None);
        let report = checked
            .unwrap_or_else(|_| panic!("prior={prior} falsely timed out"))
            .expect("accepted");
        report.revalidate().expect("kernel validates");
    }
}

#[test]
fn a_conditional_owes_each_branch_only_under_its_condition_e_cond_p5_i14() {
    // Phase 5, value-position decisions (the author's choice of 9 December
    // 2026). A branch is evaluated where the condition chose it, so its
    // division and its overflow are owed there only ([P7], [E-Cond]).
    done_and_accepted(
        "P5",
        "control share(a : u32, b : u32) ■ { result {value : u32} }
⊤ ▷ ■ result {? b ≠ 0 → a ÷ b │ 0}

//! run share(9, 0) => done result {0}
//! run share(9, 3) => done result {3}
",
    );
    stuck_and_rejected(
        "P5",
        "control share(a : u32, b : u32) ■ { result {value : u32} }
⊤ ▷ ■ result {? b = 0 → a ÷ b │ 0}

//! run share(9, 0) => stuck X7 E-Arith
",
    );
    done_and_accepted(
        "P5",
        "control doubled(delay : u32, limit : u32) ■ { result {value : u32} }
⊤ ▷ next : u32 := ? delay ≤ limit ÷ 2 → delay * 2 │ limit
⊤ ▷ ■ result {next}

//! run doubled(3000000000, 4000000000) => done result {4000000000}
",
    );
    stuck_and_rejected(
        "P5",
        "control doubled(delay : u32, limit : u32) ■ { result {value : u32} }
⊤ ▷ next : u32 := ? delay ≥ limit ÷ 2 → delay * 2 │ limit
⊤ ▷ ■ result {next}

//! run doubled(3000000000, 4000000000) => stuck X7 E-Arith
",
    );
    // [I14]: the value is the first branch where the condition holds and
    // the second where it does not; nothing more.
    done_and_accepted(
        "P1",
        "control larger(a : u32, b : u32) ■ { result {value : u32} }
⊤ ▷ x : u32 := ? a ≥ b → a │ b
⊤ ▷ ⊢ x ≥ a ∧ x ≥ b ∧ (x = a ∨ x = b)
⊤ ▷ ■ result {x}

//! run larger(1, 2) => done result {2}
",
    );
    stuck_and_rejected(
        "P1",
        "control larger(a : u32, b : u32) ■ { result {value : u32} }
⊤ ▷ x : u32 := ? a ≥ b → a │ b
⊤ ▷ ⊢ x = a
⊤ ▷ ■ result {x}

//! run larger(1, 2) => stuck X7 E-Oblige
",
    );
    // A function that branches stands for its body in a formula.
    done_and_accepted(
        "P4",
        "function clamp(value : u32, limit : u32) : u32 := ? value > limit → limit │ value

control limited(a : u32) ■ { result {value : u32} ⇐ value ≤ 10 ∧ value = clamp(a, 10) }
⊤ ▷ ■ result {clamp(a, 10)}

//! run limited(40) => done result {10}
",
    );
    stuck_and_rejected(
        "P4",
        "function clamp(value : u32, limit : u32) : u32 := ? value > limit → value │ limit

control limited(a : u32) ■ { result {value : u32} ⇐ value ≤ 10 }
⊤ ▷ ■ result {clamp(a, 10)}

//! run limited(40) => stuck X7 E-Exit
",
    );
    // In a formula a branch is a term of the integers ([S4]): the term of
    // the conditional has no interval of its type, or `a + 1` could not be
    // 256 and the obligation below would be proved where it is false.
    done_and_accepted(
        "P1",
        "control past(a : u8) ■ { ok }
⊤ ▷ ⊢ (? a = 255 → a + 1 │ 0) ≤ 256
⊤ ▷ ■ ok

//! run past(255) => done ok
",
    );
    stuck_and_rejected(
        "P1",
        "control past(a : u8) ■ { ok }
⊤ ▷ ⊢ (? a = 255 → a + 1 │ 0) ≠ 256
⊤ ▷ ■ ok

//! run past(255) => stuck X7 E-Oblige
",
    );
    // A conditional of `bool` is `(c ∧ φ₁) ∨ (¬c ∧ φ₂)`.
    done_and_accepted(
        "P1",
        "control either(a : u32) ■ { ok }
⊤ ▷ ⊢ (? a > 3 → a > 2 │ a < 4)
⊤ ▷ ■ ok

//! run either(4) => done ok
",
    );
    stuck_and_rejected(
        "P1",
        "control either(a : u32) ■ { ok }
⊤ ▷ ⊢ (? a > 3 → a > 5 │ a < 4)
⊤ ▷ ■ ok

//! run either(4) => stuck X7 E-Oblige
",
    );
}

#[test]
fn a_select_owes_both_branches_wherever_it_is_evaluated_e_select_p7() {
    // The author's choice of 13 December 2026. Both branches of a select are
    // evaluated whatever the condition is, so each owes its division and
    // its overflow wherever the select is evaluated ([E-Select], [P7]).
    done_and_accepted(
        "P5",
        "control share(a : u32, b : u32) ■ { result {value : u32} }
⊤ ▷ ■ result {‽ b ≠ 0 → a ÷ (b +| 1) │ 0}

//! run share(9, 0) => done result {0}
//! run share(9, 3) => done result {2}
",
    );
    stuck_and_rejected(
        "P5",
        "control share(a : u32, b : u32) ■ { result {value : u32} }
⊤ ▷ ■ result {‽ b ≠ 0 → a ÷ b │ 0}

//! run share(9, 0) => stuck X7 E-Arith
",
    );
    done_and_accepted(
        "P5",
        "control doubled(delay : u32, limit : u32) ⊢ delay ≤ 1000 ■ { result {value : u32} }
⊤ ▷ next : u32 := ‽ delay ≥ limit ÷ 2 → delay * 2 │ limit
⊤ ▷ ■ result {next}

//! run doubled(1000, 4000000000) => done result {4000000000}
//! run doubled(1000, 10) => done result {2000}
",
    );
    stuck_and_rejected(
        "P5",
        "control doubled(delay : u32, limit : u32) ■ { result {value : u32} }
⊤ ▷ next : u32 := ‽ delay ≤ limit ÷ 2 → delay * 2 │ limit
⊤ ▷ ■ result {next}

//! run doubled(3000000000, 4000000000) => stuck X7 E-Arith
",
    );
    // A function body owes both branches too ([P8]).
    stuck_and_rejected(
        "P5",
        "function portion(a : u32, b : u32) : u32 := ‽ b ≠ 0 → a ÷ b │ 0

control portioned(a : u32, b : u32) ■ { result {value : u32} }
⊤ ▷ ■ result {portion(a, b)}

//! run portioned(9, 0) => stuck X7 E-Arith
",
    );
    // [I14]: the value is the first branch where the condition holds and
    // the second where it does not.
    done_and_accepted(
        "P1",
        "control larger(a : u32, b : u32) ■ { result {value : u32} }
⊤ ▷ x : u32 := ‽ a ≥ b → a │ b
⊤ ▷ ⊢ x ≥ a ∧ x ≥ b ∧ (x = a ∨ x = b)
⊤ ▷ ■ result {x}

//! run larger(1, 2) => done result {2}
",
    );
    stuck_and_rejected(
        "P1",
        "control larger(a : u32, b : u32) ■ { result {value : u32} }
⊤ ▷ x : u32 := ‽ a ≥ b → a │ b
⊤ ▷ ⊢ x = a
⊤ ▷ ■ result {x}

//! run larger(1, 2) => stuck X7 E-Oblige
",
    );
}
