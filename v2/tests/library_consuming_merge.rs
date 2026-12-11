//! The public merge consumes two sorted inputs and returns every original owner.
use std::fmt::Write;
use villanelle_v2::{check, codegen, load_surface_file, script, surface};

const SOURCE: &str = include_str!("library_support/consuming_merge.rails");
const FILE: &str = concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/tests/library_support/consuming_merge.rails"
);

fn rows(items: &[(u8, String)]) -> String {
    let fields = items
        .iter()
        .map(|(rank, id)| format!("row {{{rank}, {id:?}}}"))
        .collect::<Vec<_>>();
    format!("[{}]", fields.join(", "))
}

#[test]
fn the_two_input_merge_preserves_all_owners_and_left_first_ties() {
    let inputs: &[&[u8]] = &[
        &[],
        &[0],
        &[1],
        &[2, 2],
        &[0, 0, 2],
        &[0, 1, 2],
        &[1, 1, 2, 2],
    ];
    let mut cases = String::new();
    let mut native = String::new();
    let mut expected = Vec::new();
    for down in [false, true] {
        for (i, left) in inputs.iter().enumerate() {
            for (j, right) in inputs.iter().enumerate() {
                let identify = |ranks: &[u8], side: &str| {
                    let mut ranks = ranks.to_vec();
                    if down {
                        ranks.reverse();
                    }
                    ranks
                        .into_iter()
                        .enumerate()
                        .map(|(n, rank)| (rank, format!("{side}{n}")))
                        .collect::<Vec<_>>()
                };
                let left = identify(left, "left");
                let right = identify(right, "right");
                let args = format!("combine({}, {}, {down})", rows(&left), rows(&right));
                let mut all = left;
                all.extend(right);
                all.sort_by(|(a, _), (b, _)| if down { b.cmp(a) } else { a.cmp(b) });
                let want = format!("done merged {{{}}}", rows(&all));
                writeln!(cases, "//! run {args} => {want}").unwrap();
                // Include empty inputs, equal sizes and both shorter-run choices.
                if (i + j) % 3 == 0 {
                    writeln!(native, "//! run {args} => {want}").unwrap();
                    expected.push(want);
                }
            }
        }
    }
    let report = script::check_surface_entry(FILE, &format!("{SOURCE}\n//! check\n{cases}"));
    assert!(report.failures.is_empty(), "{:?}", report.failures);
    assert_eq!((report.runs, report.compared), (98, 98));
    let imported = load_surface_file(FILE).unwrap();
    check::check(&imported).unwrap().revalidate().unwrap();
    let core = surface::elaborate_file(FILE)
        .unwrap()
        .closed_program()
        .unwrap()
        .print();
    let (reference, specs) = script::native_runs(&format!("{core}\n{native}")).unwrap();
    for (program, specialized) in [(&imported, true), (&reference, false)] {
        assert_eq!(
            (0..program.controls.len()).any(|i| program.guarded_merge_comparator(i).is_some()),
            specialized
        );
        for bits in [32, 64] {
            for level in [0, 2] {
                let results = codegen::run_native_batch(program, &specs, bits, level).unwrap();
                assert_eq!(results.len(), expected.len());
                for ((end, trace), want) in results.iter().zip(&expected) {
                    assert_eq!(&end.to_string(), want, "usize {bits} -O{level}");
                    assert!(trace.is_empty());
                }
            }
        }
    }
}

#[test]
fn each_ticket_is_discharged_in_merge_order_and_neither_input_can_be_moved_twice() {
    let args = "discharge([parcel {1, ticket#1}, parcel {2, ticket#2}, parcel {2, ticket#3}], [parcel {1, ticket#4}, parcel {2, ticket#5}])";
    let replies = ["close -> closed"; 5].join("; ");
    let expected: Vec<_> = [1, 4, 2, 3, 5]
        .iter()
        .map(|id| format!("close(ticket#{id}) -> closed {{}}"))
        .collect();
    let directive = format!(
        "//! run {args} with [{replies}] => done closed trace [{}]",
        expected.join("; ")
    );
    let report = script::check_surface_entry(FILE, &format!("{SOURCE}\n{directive}\n"));
    assert!(report.failures.is_empty(), "{:?}", report.failures);
    assert_eq!((report.runs, report.compared), (1, 1));
    let core = surface::elaborate_file(FILE)
        .unwrap()
        .closed_program()
        .unwrap()
        .print();
    let (_, runs) = script::native_runs(&format!("{core}\n{directive}\n")).unwrap();
    let program = load_surface_file(FILE).unwrap();
    for bits in [32, 64] {
        for opt in [0, 2] {
            let results = codegen::run_native_batch(&program, &runs, bits, opt).unwrap();
            assert_eq!(results.len(), 1);
            let (end, trace) = &results[0];
            assert_eq!(end.to_string(), "done closed {}");
            assert_eq!(
                trace.iter().map(ToString::to_string).collect::<Vec<_>>(),
                expected
            );
        }
    }
    for inputs in ["▾left, ▾left", "▾right, ▾right"] {
        let wrong = SOURCE.replace("▾left, ▾right", inputs);
        let source = format!("{wrong}\n//! run {args} => stuck X2 E-Var\n");
        let report = script::check_surface_entry(FILE, &source);
        assert!(report.failures.is_empty(), "{:?}", report.failures);
        assert_eq!(report.runs, 1);
        assert!(report.stuck_in.contains_key("discharge"));
        let elaborated = surface::elaborate_with_files(FILE, &mut |path| {
            if path == FILE {
                Ok(wrong.clone())
            } else {
                std::fs::read_to_string(path).map_err(|e| e.to_string())
            }
        })
        .unwrap();
        let err = check::check(&elaborated.resolve().unwrap()).unwrap_err();
        assert_eq!((err.control.as_str(), err.clause), ("discharge", "O2"));
    }
}

#[test]
fn empty_runs_return_without_entering_the_guard_and_free_every_consumed_buffer() {
    // Use the ordinary importing caller from the suite with only its row comparator.
    let (caller, _) = SOURCE.split_once("\nextern resource ticket").unwrap();
    let source = surface::elaborate_with_files(FILE, &mut |path| {
        if path == FILE {
            Ok(caller.to_owned())
        } else {
            std::fs::read_to_string(path).map_err(|error| error.to_string())
        }
    })
    .unwrap();
    let program = source.resolve().unwrap();
    check::check(&program).unwrap().revalidate().unwrap();
    let merges: Vec<_> = (0..program.controls.len())
        .filter(|&id| program.guarded_merge_comparator(id).is_some())
        .collect();
    let [id] = merges.as_slice() else {
        panic!("expected one guarded adjacent merge")
    };
    let dir = std::env::temp_dir().join(format!("vn2_consuming_empty_{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("host.c"), EMPTY_HOST).unwrap();
    for bits in [32, 64] {
        let ir = codegen::emit_llvm(&program, bits).unwrap();
        let start = ir
            .find(&format!("define internal fastcc i32 @vn2_ctrl_{id}("))
            .unwrap();
        let body = &ir[start..start + ir[start..].find("\n}").unwrap()];
        assert!(body.contains("merge.reserve:"));
        assert_eq!(body.matches("\nentry:\n").count(), 1);
        let probe = body.replacen("\nentry:\n", "\nentry:\n  call void @entered()\n", 1);
        let ir = ir
            .replacen(body, &probe, 1)
            .replace("@malloc(", "@watched_malloc(")
            .replace("@realloc(", "@watched_realloc(")
            .replace("@free(", "@watched_free(");
        std::fs::write(
            dir.join("merge.ll"),
            format!("declare void @entered()\n{ir}"),
        )
        .unwrap();
        std::fs::write(dir.join("merge.h"), codegen::emit_c_header(&program, bits)).unwrap();
        for opt in ["-O0", "-O2"] {
            let build = std::process::Command::new("clang")
                .current_dir(&dir)
                .args([
                    opt,
                    "-Wno-override-module",
                    "merge.ll",
                    "host.c",
                    "-o",
                    "host",
                ])
                .output()
                .unwrap();
            assert!(
                build.status.success(),
                "{}",
                String::from_utf8_lossy(&build.stderr)
            );
            let run = std::process::Command::new(dir.join("host"))
                .output()
                .unwrap();
            assert!(
                run.status.success(),
                "usize {bits} {opt}: {}",
                String::from_utf8_lossy(&run.stderr)
            );
        }
    }
    std::fs::remove_dir_all(dir).unwrap();
}

const EMPTY_HOST: &str = r#"
#include "merge.h"
#include <assert.h>
#include <stdint.h>
#include <stdlib.h>

typedef vn2_struct_row row;
static unsigned visits, allocations, frees;
static uintptr_t released[4];
void entered(void) { ++visits; }
void *watched_malloc(size_t n) { ++allocations; return malloc(n); }
void *watched_realloc(void *old, size_t n) { ++allocations; return realloc(old,n); }
void watched_free(void *p) {
    if (p) { assert(frees < 4); released[frees++] = (uintptr_t)p; }
    free(p);
}

static void trial(unsigned l, unsigned r) {
    /* Both buffers own capacity even when their length is zero. */
    vn2_vec left = {malloc(3 * sizeof(row)), l, 3};
    vn2_vec right = {malloc(3 * sizeof(row)), r, 3};
    row *a = left.data, *b = right.data;
    const char *x = l ? malloc(1) : NULL, *y = r ? malloc(1) : NULL;
    if (l) a[0] = (row){7, {x, 1, 1}};
    if (r) b[0] = (row){7, {y, 1, 1}};
    uintptr_t consumed = (uintptr_t)((!l && r) ? a : b);
    void *retained = (!l && r) ? right.data : left.data;
    vn2_vec out = {0};
    visits = allocations = frees = 0;
    assert(vn2_call_combine(&left, &right, 0, &out) == 0);
    assert(out.data == retained && out.len == l + r && out.cap == 3);
    assert(released[0] == consumed);
    if (!l || !r) {
        assert(visits == 0 && allocations == 0 && frees == 1);
    } else {
        /* Same imported specialization, both runs populated and tied. */
        assert(visits == 1 && allocations == 1 && frees == 2);
    }
    row *rows = out.data;
    if (l) assert(rows[0].id.data == x && rows[0].rank == 7);
    if (r) assert(rows[l].id.data == y && rows[l].rank == 7);
    for (unsigned i=0; i<out.len; ++i) free((void*)rows[i].id.data);
    free(out.data);
}
int main(void) {
    trial(0,0); trial(1,0); trial(0,1); trial(1,1);
}
"#;
