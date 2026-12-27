//! What the tests of the policy rules ask of each certificate of a policy.

use std::collections::BTreeSet;
use villanelle_v2::bdd;
use villanelle_v2::check::{CheckedProgram, Proved};
use villanelle_v2::flow::{self, Followed};
use villanelle_v2::kernel::{Kernel, Query, validate_followed, validate_policies, validate_policy};
use villanelle_v2::skeleton::{PolicyProof, Table};

/// The tables with one entry less, each with what is missing.
fn with_one_entry_less(table: &Table) -> Vec<(String, Table)> {
    let mut out = Vec::new();
    let mut less = |what: String, change: &dyn Fn(&mut Table)| {
        let mut table = table.clone();
        change(&mut table);
        out.push((what, table));
    };
    for turn in &table.turns.spawned {
        less(format!("turn of a member {turn:?}"), &|table| {
            table.turns.spawned.remove(turn);
        });
    }
    for turn in &table.turns.roots {
        less(format!("turn {turn:?}"), &|table| {
            table.turns.roots.remove(turn);
        });
    }
    for body in &table.silent {
        less(format!("silent {body}"), &|table| {
            table.silent.remove(body);
        });
    }
    for (at, beginning) in table.beginnings.iter().enumerate() {
        less(format!("beginning {at}"), &|table| {
            table.beginnings.remove(at);
        });
        for (block, head) in &beginning.heads {
            for state in head.keys() {
                less(
                    format!("beginning {at}, loop {block}, {state:?}"),
                    &|table| {
                        let heads = &mut table.beginnings[at].heads;
                        heads.get_mut(block).expect("a loop").remove(state);
                    },
                );
            }
        }
        for exit in &beginning.summary.exits {
            less(format!("beginning {at}, exit {exit:?}"), &|table| {
                table.beginnings[at].summary.exits.remove(exit);
            });
        }
        for state in &beginning.summary.on {
            less(format!("beginning {at}, on in {state:?}"), &|table| {
                table.beginnings[at].summary.on.remove(state);
            });
        }
        for state in &beginning.summary.faults {
            less(format!("beginning {at}, fault in {state:?}"), &|table| {
                table.beginnings[at].summary.faults.remove(state);
            });
        }
        for state in &beginning.summary.waits {
            less(format!("beginning {at}, wait in {state:?}"), &|table| {
                table.beginnings[at].summary.waits.remove(state);
            });
        }
    }
    out
}

/// The same of a policy that a type of resource keeps.
fn with_one_less(table: &flow::Table) -> Vec<(String, flow::Table)> {
    let mut out = Vec::new();
    let mut less = |what: String, change: &dyn Fn(&mut flow::Table)| {
        let mut table = table.clone();
        change(&mut table);
        out.push((what, table));
    };
    for state in &table.stores {
        less(format!("stores {state}"), &|table| {
            table.stores.remove(state);
        });
    }
    for (at, beginning) in table.beginnings.iter().enumerate() {
        let begins = format!("body {} with {:?}", beginning.body, beginning.gift);
        less(begins.clone(), &|table| {
            table.beginnings.remove(at);
        });
        for (block, head) in &beginning.heads {
            for held in head.keys() {
                less(format!("{begins}, loop {block}, {held:?}"), &|table| {
                    let heads = &mut table.beginnings[at].heads;
                    heads.get_mut(block).expect("a loop").remove(held);
                });
            }
        }
        let summary = &beginning.summary;
        for exit in &summary.exits {
            less(format!("{begins}, exit {exit:?}"), &|table| {
                table.beginnings[at].summary.exits.remove(exit);
            });
        }
        for state in &summary.faults {
            less(format!("{begins}, fault in {state}"), &|table| {
                table.beginnings[at].summary.faults.remove(state);
            });
        }
        for state in &summary.stops {
            less(format!("{begins}, stop in {state}"), &|table| {
                table.beginnings[at].summary.stops.remove(state);
            });
        }
        for kept in &summary.kept {
            less(format!("{begins}, kept in {kept:?}"), &|table| {
                table.beginnings[at].summary.kept.remove(kept);
            });
        }
        if summary.stored {
            less(format!("{begins}, stored"), &|table| {
                table.beginnings[at].summary.stored = false;
            });
        }
    }
    out
}

/// The tables of each body, and a kernel for each that has validated the
/// certificates that `takes` says.
fn kernels<'c>(
    checked: &'c CheckedProgram,
    takes: &dyn Fn(&Proved) -> bool,
) -> (Vec<Query<'c>>, Vec<Kernel>) {
    let bodies = checked.bodies.iter();
    let tables: Vec<Query> = bodies.map(|solver| solver.query(bdd::TRUE)).collect();
    let mut kernels: Vec<Kernel> = tables.iter().map(|_| Kernel::new()).collect();
    for proved in &checked.certificates {
        if takes(proved) {
            let query = checked.bodies[proved.body].query(proved.goal);
            let valid = kernels[proved.body].validate(&query, &proved.certificate);
            valid.expect("a valid certificate");
        }
    }
    (tables, kernels)
}

/// [V6]: the search gives the least table, so the kernel refuses it without
/// any of its entries.
#[track_caller]
pub fn every_entry_is_needed(checked: &CheckedProgram, code: &str) {
    let (tables, mut all) = kernels(checked, &|_| true);
    let policed = &checked.policies;
    let validate = |proof: &PolicyProof, kernels: &mut [Kernel]| {
        validate_policy(&policed.skeletons, proof, &tables, kernels)
    };
    let mut named = BTreeSet::new();
    for proof in &policed.proofs {
        named.extend(&proof.table.silent);
        named.extend(proof.table.beginnings.iter().map(|one| one.body));
        validate(proof, &mut all).expect("a valid table");
        for (what, table) in with_one_entry_less(&proof.table) {
            let less = PolicyProof {
                table,
                ..proof.clone()
            };
            assert!(validate(&less, &mut all).is_err(), "{what}\n{code}");
        }
    }
    // No other body is told of.
    let told: BTreeSet<usize> = policed.skeletons.keys().copied().collect();
    assert_eq!(told, named, "{code}");
    for followed in &policed.followed {
        validate_followed(followed, &tables, &mut all).expect("valid tables");
        for (at, proof) in followed.proofs.iter().enumerate() {
            for (what, table) in with_one_less(&proof.table) {
                let mut less: Followed = followed.clone();
                less.proofs[at].table = table;
                let verdict = validate_followed(&less, &tables, &mut all);
                assert!(verdict.is_err(), "{what}\n{code}");
            }
        }
    }
}

/// Whether the kernel refuses a policy without the entailments that the pass
/// over the policies had proved. Nothing, where that pass had to prove none.
/// The check of the body may have proved the same goal for another clause, and
/// that certificate is left out too.
pub fn rests_on_proofs(checked: &CheckedProgram) -> Option<bool> {
    let proved = checked.certificates.iter();
    let asked: BTreeSet<(usize, bdd::Formula)> = proved
        .filter(|proved| proved.clause.starts_with("PL"))
        .map(|proved| (proved.body, proved.goal))
        .collect();
    if asked.is_empty() {
        return None;
    }
    let is_another = |proved: &Proved| !asked.contains(&(proved.body, proved.goal));
    let (tables, mut without) = kernels(checked, &is_another);
    Some(validate_policies(&checked.policies, &tables, &mut without).is_err())
}
