//! Exercise the private specialization reached by an ordinary import of sort.
//! The C observer sees the original owners and the order of every comparison.
use std::path::Path;
use std::process::Command;
use villanelle_v2::{check, codegen, load_surface_file};

const CALLER: &str = r#"
struct row {rank: u8, id: string}
struct by_rank {descending: bool}
extern control observe(left: &row, right: &row, descending: bool) ■ before │ equal │ after
implement ordering.comparator for by_rank
│ type item := row
│ control compare(rule: &by_rank, a: &row, b: &row) ■ before │ equal │ after
│ │ forward observe(a, b, rule.descending)
│ ╵
╵
struct by_length {}
implement ordering.comparator for by_length
│ type item := [u8]
│ control compare(rule: &by_length, a: &[u8], b: &[u8]) ■ before │ equal │ after
│ │ ? len(a) < len(b) → ■ before
│ │ ? len(a) = len(b) → ■ equal
│ │ ■ after
│ ╵
╵
control arrange_nested(source: [[u8]]) ■ sorted {values: [[u8]]}
│ rule := by_length {}
│ forward ordering.sort(source, &rule)
╵
control arrange(source: [row], descending: bool) ■ sorted {values: [row]}
│ rule := by_rank {descending}
│ forward ordering.sort(source, &rule)
╵
"#;

// The independent model moves an entire selected owner by rotating its
// intervening neighbors, as the checked reference does. A wrong tie or a
// comparator called with reversed operands changes the observed owner IDs.
const HOST: &str = r#"
#include "merge.h"
#include <assert.h>
#include <stdlib.h>
#include <string.h>

typedef vn2_struct_row row;
static row original[12];
static unsigned ids[12], lhs[24], rhs[24], comparisons, seen, fail_at;
static unsigned allocs, reallocs, frees;
static size_t requested;
void *tracked_malloc(size_t n) { ++allocs; requested += n; return malloc(n); }
void *tracked_realloc(void *p, size_t n) { ++reallocs; requested += n; return realloc(p, n); }
void tracked_free(void *p) { ++frees; free(p); }

static int order(unsigned a, unsigned b, int down) {
    unsigned l = original[a].rank, r = original[b].rank;
    return l == r ? 1 : (down ? l > r : l < r) ? 0 : 2;
}
static void model(unsigned first, unsigned mid, unsigned end, int down) {
    unsigned i = first, j = mid, k = end;
    int front = mid - first <= end - mid;
    comparisons = 0;
    while (front ? i != j && j != end : j != first && k != j) {
        unsigned a = ids[front ? i : j - 1], b = ids[front ? j : k - 1];
        lhs[comparisons] = a; rhs[comparisons] = b;
        if (++comparisons == fail_at) break;
        if (front) {
            if (order(a, b, down) == 2) {
                unsigned saved = ids[j];
                memmove(ids+i+1, ids+i, (j-i) * sizeof(*ids));
                ids[i] = saved; ++j;
            }
            ++i;
        } else {
            if (order(a, b, down) == 2) {
                unsigned saved = ids[j-1];
                memmove(ids+j-1, ids+j, (k-j) * sizeof(*ids));
                ids[k-1] = saved; --j;
            }
            --k;
        }
    }
}

static int id_of(const row *r) {
    for (unsigned i=0; i<12; ++i) if (r->id.data == original[i].id.data) return (int)i;
    abort();
}
int32_t vn2_ext_observe(const row *a, const row *b, uint8_t down) {
    assert(seen < comparisons);
    unsigned l = (unsigned)id_of(a), r = (unsigned)id_of(b);
    assert(l == lhs[seen] && r == rhs[seen]);
    ++seen;
    return order(l, r, down);
}
// Faulting is forbidden by the current comparator trait. Only the separate
// IR-injection binary may return this status at a comparison boundary.
int32_t injected_compare(const vn2_struct_by_rank *rule, const row *a, const row *b) {
    int32_t result = vn2_ext_observe(a, b, rule->descending);
    return seen == fail_at ? -1 : result;
}

static void exercise(unsigned split, unsigned stop, int down, unsigned scratch_kind) {
    row storage[12];
    unsigned first = 2, end = 10, tail = 1;
    const unsigned left[] = {1, 2, 2, 4, 6, 8, 9, 10};
    const unsigned right[] = {0, 2, 3, 5, 6, 7, 9, 10};
    for (unsigned i = 0; i < 12; ++i) {
        char *owner = malloc(1);
        assert(owner); *owner = (char)i;
        unsigned rank = i < first || i >= end ? 99 :
            i < split ? left[i-first] : right[i-split];
        storage[i] = original[i] = (row){down ? 100-rank : rank, {owner, 1, 1}};
        ids[i] = i;
    }
    vn2_vec values = {storage+tail, 12-tail, VN2_VEC_TAIL | tail};
    vn2_vec scratch = {NULL, 0, 0};
    if (scratch_kind) {
        // An empty owned buffer, or an empty tail with one preceding slot.
        row *space = malloc(sizeof(*space));
        assert(space); scratch = (vn2_vec){space+(scratch_kind==2), 0,
            scratch_kind==2 ? VN2_VEC_TAIL | 1 : 1};
    }
    fail_at = stop; seen = allocs = reallocs = frees = 0; requested = 0;
    model(first, split, end, down);
    vn2_struct_by_rank rule = {(uint8_t)down};
    int empty = split==first || split==end;
    int32_t result = MERGE(&values, &scratch, first-tail, split-tail, end-tail, &rule);
    assert(result == (stop && seen==stop ? -1 : 0));
    assert(seen == comparisons);
    assert(scratch.len == 0 && values.len == 12-tail && values.data == storage+tail);
    assert(values.cap == (VN2_VEC_TAIL | tail));
    if (!empty) {
        assert(scratch.cap == 5 && requested == 5 * sizeof(row));
        assert(allocs == !scratch_kind && reallocs == !!scratch_kind && frees == 0);
    } else assert(allocs + reallocs + frees == 0);
    for (unsigned i=0; i<12; ++i) {
        assert(storage[i].id.data == original[ids[i]].id.data);
        assert(storage[i].rank == original[ids[i]].rank);
        assert(storage[i].id.len == 1 && storage[i].id.cap == 1);
    }
    if (!stop && !empty) {
        // A later merge on the same vector and scratch uses the original buffer.
        seen = 0; model(first, split, end, down);
        void *before = scratch.data; size_t bytes = requested;
        assert(MERGE(&values, &scratch, first-tail, split-tail, end-tail, &rule) == 0);
        assert(scratch.data == before && scratch.cap == 5 && requested == bytes);
        assert(seen == comparisons && allocs + reallocs == 1 && !frees);
    }
    for (unsigned i = 0; i < 12; ++i) free((void*)storage[i].id.data);
    free(vn2_vec_storage(&scratch, sizeof(row)));
}
// Shared borrows of vector elements cross the native comparator ABI as slices.
static void nested(void) {
    const unsigned lens[] = {1, 3, 5, 1, 2, 4};
    const unsigned expected[] = {0, 3, 4, 1, 5, 2};
    vn2_vec owners[6]; void *identity[6];
    for (unsigned i=0; i<6; ++i) {
        identity[i] = malloc(lens[i]);
        owners[i] = (vn2_vec){identity[i], lens[i], lens[i]};
    }
    vn2_vec values = {owners, 6, 0}, scratch = {NULL, 0, 0};
    vn2_struct_by_length rule = {};
    assert(NESTED(&values, &scratch, 0, 3, 6, &rule) == 0);
    for (unsigned i=0; i<6; ++i) {
        assert(owners[i].data == identity[expected[i]] && owners[i].len == lens[expected[i]]);
        free(owners[i].data);
    }
    free(scratch.data);
}
int main(void) {
    nested();
    for (unsigned s=2; s<=10; ++s) for (int down=0; down<=1; ++down) {
        for (unsigned kind=0; kind<3; ++kind) exercise(s,0,down,kind);
#ifdef INJECT
        for (unsigned stop=1; stop<=8; ++stop) exercise(s,stop,down,0);
#endif
    }
}
"#;

fn run_host(dir: &Path, opt: &str, inject: bool) {
    let mut build = Command::new("clang");
    build.current_dir(dir).args([opt, "-Wno-override-module"]);
    if inject {
        build.arg("-DINJECT");
    }
    let built = build
        .args(["merge.ll", "host.c", "-o", "host"])
        .output()
        .unwrap();
    assert!(
        built.status.success(),
        "{}",
        String::from_utf8_lossy(&built.stderr)
    );
    let ran = Command::new(dir.join("host")).output().unwrap();
    assert!(
        ran.status.success(),
        "{}",
        String::from_utf8_lossy(&ran.stderr)
    );
}

#[test]
fn the_guard_preserves_every_owner_and_pair_and_reuses_one_half_buffer() {
    let dir = std::env::temp_dir().join(format!("vn2_guarded_merge_{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let library = Path::new(env!("CARGO_MANIFEST_DIR")).join("library/ordering.rails");
    let caller = dir.join("caller.rails");
    std::fs::write(
        &caller,
        format!("import \"{}\" as ordering\n{CALLER}", library.display()),
    )
    .unwrap();
    let program = load_surface_file(caller.to_str().unwrap()).unwrap();
    check::check(&program).unwrap().revalidate().unwrap();
    let (id, merge) = program
        .controls
        .iter()
        .enumerate()
        .find(|(_, c)| c.name.contains("merge_adjacent⟨") && c.name.contains("by_rank"))
        .unwrap();
    let nested = program
        .controls
        .iter()
        .find(|c| c.name.contains("merge_adjacent⟨") && c.name.contains("by_length"))
        .unwrap();
    let host = format!(
        "#define MERGE vn2_call_{}\n#define NESTED vn2_call_{}\n{HOST}",
        codegen::symbol_name(&merge.name),
        codegen::symbol_name(&nested.name)
    );
    std::fs::write(dir.join("host.c"), host).unwrap();
    for bits in [32, 64] {
        let ir = codegen::emit_llvm(&program, bits)
            .unwrap()
            .replace("@malloc(", "@tracked_malloc(")
            .replace("@realloc(", "@tracked_realloc(")
            .replace("@free(", "@tracked_free(");
        std::fs::write(dir.join("merge.h"), codegen::emit_c_header(&program, bits)).unwrap();
        let start = ir
            .find(&format!("define internal fastcc i32 @vn2_ctrl_{id}("))
            .unwrap();
        let body = &ir[start..start + ir[start..].find("\n}").unwrap()];
        assert!(
            body.contains("merge.reserve:"),
            "expected compiler-selected specialization"
        );
        for inject in [false, true] {
            let code = if inject {
                let call = body
                    .lines()
                    .find(|line| line.contains("%front.tag = call "))
                    .unwrap();
                let target = call
                    .split(" = call ")
                    .nth(1)
                    .unwrap()
                    .split('(')
                    .next()
                    .unwrap();
                assert_eq!(body.matches(target).count(), 2);
                format!(
                    "declare i32 @injected_compare(ptr, ptr, ptr)\n{}",
                    ir.replacen(body, &body.replace(target, "i32 @injected_compare"), 1)
                )
            } else {
                ir.clone()
            };
            std::fs::write(dir.join("merge.ll"), code).unwrap();
            for opt in ["-O0", "-O2"] {
                run_host(&dir, opt, inject);
            }
        }
    }
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn the_sorted_resources_unwind_once_in_stable_order() {
    use villanelle_v2::{differential, host, script, surface};
    let text = r#"
extern resource token on fault release
struct parcel {rank: u8, ticket: token}
struct ascending {}
implement ordering.comparator for ascending
│ type item := parcel
│ control compare(rule: &ascending, a: &parcel, b: &parcel) ■ before │ equal │ after
│ │ ? a.rank < b.rank → ■ before
│ │ ? a.rank = b.rank → ■ equal
│ │ ■ after
│ ╵
╵
control unwind(input: [parcel]) ■ done faults
│ rule := ascending {}
│ Δ ordering.sort(▾input, &rule): sorted {values}
│ fault "stop"
╵
"#;
    let library = Path::new(env!("CARGO_MANIFEST_DIR")).join("library");
    let source = format!("import \"ordering.rails\" as ordering\n{text}");
    let elaborated = surface::elaborate_with_files("app.rails", &mut |path| match path {
        "app.rails" => Ok(source.clone()),
        "ordering.rails" | "powersort_schedule.rails" => {
            std::fs::read_to_string(library.join(path)).map_err(|error| error.to_string())
        }
        _ => Err(format!("unknown module {path}")),
    })
    .unwrap();
    let program = elaborated.resolve().unwrap();
    check::check(&program).unwrap().revalidate().unwrap();
    // Two individually ascending runs with ties across their boundary. Each
    // run exceeds the minimum length, so the complete public sort must merge.
    let mut keys: Vec<_> = (0..35).map(|i| i / 2).collect();
    keys.extend((0..35).map(|i| i / 3));
    let input = keys
        .iter()
        .enumerate()
        .map(|(i, k)| format!("parcel {{{k}, token#{}}}", i + 1))
        .collect::<Vec<_>>()
        .join(", ");
    let mut stable = (0..keys.len()).collect::<Vec<_>>();
    stable.sort_by_key(|i| keys[*i]);
    let release = stable
        .iter()
        .map(|i| format!("token.release(token#{}) -> released", i + 1))
        .collect::<Vec<_>>()
        .join("; ");
    let core = format!(
        "{}\n//! run unwind([{input}]) => faulted \"stop\" trace [{release}]\n",
        elaborated.closed_program().unwrap().print()
    );
    let report = script::check(&core);
    assert!(report.failures.is_empty(), "{:?}", report.failures);
    let (_, runs) = script::native_runs(&core).unwrap();
    let run = &runs[0];
    for bits in [32, 64] {
        assert!(
            codegen::emit_llvm(&program, bits)
                .unwrap()
                .contains("merge.reserve:")
        );
        let specification = differential::compare(
            &program,
            &run.entry,
            run.arguments.clone(),
            &mut host::Script::default(),
            &run.config(bits),
        );
        assert_eq!(specification.verdict, differential::Verdict::Same);
        assert_eq!(specification.oracle.trace.len(), keys.len());
        for opt in [0, 2] {
            let native = codegen::run_native_batch(&program, &runs, bits, opt).unwrap();
            assert_eq!(native.len(), 1);
            assert_eq!(native[0].0.to_string(), r#"faulted "stop""#);
            assert_eq!(native[0].1, specification.oracle.trace);
        }

        // The frame-refusal profile can observe a reference movement call.
        // Exhaustion ends immediately, before any resource is released.
        let slide = program
            .controls
            .iter()
            .find(|c| c.name.contains("slide_owner⟨"))
            .unwrap();
        let mut config = run.config(bits);
        config.frame_refusal = Some(villanelle_v2::oracle::FrameRefusal {
            callee: slide.name.clone(),
            after: 1,
        });
        let denied = differential::compare(
            &program,
            &run.entry,
            run.arguments.clone(),
            &mut host::Script::default(),
            &config,
        );
        assert_eq!(denied.verdict, differential::Verdict::Same);
        assert_eq!(denied.oracle.end.to_string(), "exhausted");
        assert!(denied.oracle.trace.is_empty());
        let ir = codegen::emit_native_harness_with_frame_refusal(
            &program,
            &runs,
            bits,
            config.frame_refusal.as_ref(),
        )
        .unwrap();
        assert!(!ir.contains("merge.reserve:"));
        for opt in [0, 2] {
            let native = codegen::run_native_ir(&program, &runs, &ir, opt).unwrap();
            assert_eq!(native.runs[0].0.to_string(), denied.oracle.end.to_string());
            assert_eq!(native.runs[0].1, denied.oracle.trace);
        }
    }
}
