//! The native block move keeps the original owners inside their vector,
//! including a tail, and moves those between the two indices by one.
use std::process::Command;

use villanelle_v2::{
    check,
    codegen::{emit_c_header, emit_llvm, run_native_batch},
    differential::{Verdict, compare},
    host::Script,
    script,
};

const RELOCATE: &str = "
struct row {marker : u8, name : string, payload : [u32]}

control relocate(values : &~[row], from : usize, to : usize)
    ■ { moved {} │ out_of_bounds {} }
    ⊤ ▷ s : Δ slide(values, from, to) ▸ moved {} │ out_of_bounds {}
    s.moved ▷ ■ moved {}
    ⊤ ▷ ■ out_of_bounds {}

control bytes(values : &~[u8], from : usize, to : usize)
    ■ { moved {} │ out_of_bounds {} }
    ⊤ ▷ s : Δ slide(values, from, to) ▸ moved {} │ out_of_bounds {}
    s.moved ▷ ■ moved {}
    ⊤ ▷ ■ out_of_bounds {}

control nested_operands(values : &~[[u8]], k : u8)
    ⊢ len(values) ≥ 4
    ■ { moved {} │ out_of_bounds {} }
    ⊤ ▷ s : Δ slide(&~values[len([k, k, k])], len([k]), len([k, k])) ▸ moved {} │ out_of_bounds {}
    s.moved ▷ ■ moved {}
    ⊤ ▷ ■ out_of_bounds {}

control bound_operands(values : &~[[u8]], k : u8)
    ⊢ len(values) ≥ 4
    ■ { moved {} │ out_of_bounds {} }
    ⊤ ▷ row : &~[u8] := &~values[len([k, k, k])]
    ⊤ ▷ s : Δ slide(row, len([k]), len([k, k])) ▸ moved {} │ out_of_bounds {}
    s.moved ▷ ■ moved {}
    ⊤ ▷ ■ out_of_bounds {}

control use_nested(input : [[u8]], k : u8)
    ⊢ len(input) ≥ 4
    ■ { done {output : [[u8]]} }
    ⊤ ▷ ~rows : [[u8]] := input
    ⊤ ▷ s : Δ nested_operands(&~rows, k) ▸ moved {} │ out_of_bounds {}
    ⊤ ▷ ■ done {rows}

//! run use_nested([[], [], [], [2, 4, 9]], 7) => done done {[[], [], [], [2, 9, 4]]}
//! run use_nested([[], [], [], [2]], 7) => done done {[[], [], [], [2]]}
";

// Compare the addresses of BOTH owned fields in every row, including the hidden
// prefix of a tail, after every pair of indices of a vector of six and of a
// tail of four. Any allocator call from the generated operation aborts.
const HOST: &str = r#"
#include "slide.h"
#include <assert.h>
#include <stddef.h>
#include <stdlib.h>
#include <stdio.h>
#include <string.h>

static unsigned observing, requests, releases;
static const unsigned allocation_order[2][3] = {{1, 2, 3}, {3, 1, 2}};
void *forbidden_malloc(size_t n) {
    if (!observing) abort();
    // Distinguish an exclusive borrow taken during the call from one already bound.
    ++requests;
    if (requests > 3 || n != allocation_order[observing - 1][requests - 1]) {
        fprintf(stderr, "operand allocation %u requested %zu bytes\n", requests, n);
        abort();
    }
    return malloc(n);
}
void *forbidden_realloc(void *p, size_t n) { (void)p; (void)n; abort(); }
void forbidden_free(void *p) {
    if (!observing || !p) abort();
    ++releases;
    free(p);
}

enum { ROWS = 6 };
typedef vn2_struct_row row;
_Static_assert(offsetof(row, name) > sizeof(uint8_t), "test padding before an owning field");

// The model: the entry at `from` goes to `to`, and those between go one
// index toward `from`.
static void model(unsigned *order, uint64_t from, uint64_t to) {
    unsigned moved = order[from];
    if (from < to)
        for (uint64_t i = from; i < to; ++i) order[i] = order[i + 1];
    else
        for (uint64_t i = from; i > to; --i) order[i] = order[i - 1];
    order[to] = moved;
}

static void check_call(vn2_vec *v, row *storage, const row originals[ROWS],
                       unsigned order[ROWS], unsigned offset, uint64_t a, uint64_t b) {
    vn2_vec before = *v;
    int32_t result = vn2_call_relocate(v, a, b);
    if (a < before.len && b < before.len) {
        assert(result == VN2_RELOCATE_MOVED);
        model(order + offset, a, b);
    } else {
        assert(result == VN2_RELOCATE_OUT_OF_BOUNDS);
    }
    assert(v->data == before.data && v->len == before.len && v->cap == before.cap);
    for (unsigned i = 0; i < ROWS; ++i) {
        const row *expected = &originals[order[i]];
        assert(storage[i].marker == expected->marker);
        assert(storage[i].name.data == expected->name.data);
        assert(storage[i].name.len == expected->name.len && storage[i].name.cap == expected->name.cap);
        assert(storage[i].payload.data == expected->payload.data);
        assert(storage[i].payload.len == expected->payload.len && storage[i].payload.cap == expected->payload.cap);
        assert(storage[i].name.data[0] == (char)('a' + order[i]));
        assert(*(uint32_t *)storage[i].payload.data == 100 + order[i]);
    }
}

static void exercise(unsigned offset, int is_static) {
    row fixed[ROWS];
    row *storage = is_static ? fixed : malloc(ROWS * sizeof(row));
    assert(storage);
    row originals[ROWS];
    unsigned order[ROWS];
    for (unsigned i = 0; i < ROWS; ++i) {
        char *name = malloc(1);
        uint32_t *payload = malloc(sizeof(*payload));
        assert(name && payload);
        *name = (char)('a' + i);
        *payload = 100 + i;
        storage[i] = (row){(uint8_t)(20 + i), {name, 1, 1}, {payload, 1, 1}};
        originals[i] = storage[i];
        order[i] = i;
    }
    vn2_vec v = {storage + offset, ROWS - offset,
                 is_static ? 0 : offset ? VN2_VEC_TAIL | offset : ROWS};
    uint64_t max_index = VN2_VEC_TAIL | (VN2_VEC_TAIL - 1);
    // Every pair of indices, the first index past the end included.
    for (uint64_t a = 0; a <= v.len; ++a)
        for (uint64_t b = 0; b <= v.len; ++b)
            check_call(&v, storage, originals, order, offset, a, b);
    check_call(&v, storage, originals, order, offset, max_index, 0);
    check_call(&v, storage, originals, order, offset, 0, max_index);
    check_call(&v, storage, originals, order, offset, max_index, max_index);
    assert(vn2_vec_storage(&v, sizeof(row)) == (is_static ? NULL : storage));
    for (unsigned i = 0; i < ROWS; ++i) {
        free((void *)storage[i].name.data);
        free(storage[i].payload.data);
    }
    if (!is_static) free(storage);
}

// Bytes on both sides of the vector stay as they were, whatever the block.
static void guard_bytes(void) {
    enum { N = 40, PAD = 8 };
    uint8_t memory[PAD + N + PAD], expected[N];
    for (uint64_t from = 0; from < N; from += 3)
        for (uint64_t to = 0; to < N; to += 5) {
            memset(memory, 0xA5, sizeof memory);
            for (unsigned i = 0; i < N; ++i) memory[PAD + i] = expected[i] = (uint8_t)i;
            vn2_vec v = {memory + PAD, N, 0};
            assert(vn2_call_bytes(&v, from, to) == VN2_BYTES_MOVED);
            uint8_t moved = expected[from];
            if (from < to) memmove(expected + from, expected + from + 1, to - from);
            else memmove(expected + to + 1, expected + to, from - to);
            expected[to] = moved;
            assert(memcmp(memory + PAD, expected, N) == 0);
            for (unsigned i = 0; i < PAD; ++i)
                assert(memory[i] == 0xA5 && memory[PAD + N + i] == 0xA5);
        }
}

int main(void) {
    vn2_vec empty = {NULL, 0, 0};
    assert(vn2_call_relocate(&empty, 0, 0) == VN2_RELOCATE_OUT_OF_BOUNDS);
    exercise(0, 0);
    exercise(2, 0);
    exercise(0, 1);
    guard_bytes();

    for (unsigned mode = 1; mode <= 2; ++mode) {
        uint8_t bytes[] = {2, 4, 9};
        vn2_vec rows[4] = {{0}, {0}, {0}, {bytes, 3, 0}};
        vn2_vec outer = {rows, 4, 0};
        for (unsigned len = 1; len <= 3; len += 2) {
            rows[3].len = len;
            requests = releases = 0;
            observing = mode;
            int32_t result = mode == 1 ? vn2_call_nested_operands(&outer, 7) :
                vn2_call_bound_operands(&outer, 7);
            observing = 0;
            assert(result == (len == 3 ? VN2_NESTED_OPERANDS_MOVED :
                VN2_NESTED_OPERANDS_OUT_OF_BOUNDS));
            assert(requests == 3 && releases == 3);
            assert(bytes[0] == 2 && bytes[1] == (len == 3 ? 9 : 4) &&
                   bytes[2] == (len == 3 ? 4 : 9));
        }
    }
}
"#;

#[test]
fn slide_retains_the_original_storage_and_owned_fields_without_allocator_calls() {
    let report = script::check(RELOCATE);
    assert!(report.failures.is_empty(), "{:?}", report.failures);
    assert_eq!((report.runs, report.compared), (2, 2));
    let program = villanelle_v2::load(RELOCATE).unwrap();
    check::check(&program).unwrap().revalidate().unwrap();
    let dir = std::env::temp_dir().join(format!("vn2_block_move_{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("host.c"), HOST).unwrap();
    for bits in [32, 64] {
        let ir = emit_llvm(&program, bits)
            .unwrap()
            .replace("@malloc(", "@forbidden_malloc(")
            .replace("@realloc(", "@forbidden_realloc(")
            .replace("@free(", "@forbidden_free(");
        assert_eq!(ir.matches("call void @llvm.memmove.p0.p0.i64(").count(), 8);
        std::fs::write(dir.join("slide.ll"), ir).unwrap();
        std::fs::write(dir.join("slide.h"), emit_c_header(&program, bits)).unwrap();
        for opt in ["-O0", "-O2"] {
            let build = Command::new("clang")
                .current_dir(&dir)
                .args([
                    opt,
                    "-Wno-override-module",
                    "slide.ll",
                    "host.c",
                    "-o",
                    "host",
                ])
                .output()
                .unwrap();
            assert!(
                build.status.success(),
                "usize {bits} {opt}: {}",
                String::from_utf8_lossy(&build.stderr)
            );
            let run = Command::new(dir.join("host")).output().unwrap();
            assert!(
                run.status.success(),
                "usize {bits} {opt}: {}",
                String::from_utf8_lossy(&run.stderr)
            );
        }
    }
    std::fs::remove_dir_all(dir).unwrap();
}

const RELEASE: &str = r#"
extern resource token on fault release

control unwind(input : [token], from : usize, to : usize) ■ { done {} } faults
    ⊤ ▷ ~v : [token] := ▾input
    ⊤ ▷ s : Δ slide(&~v, from, to) ▸ moved {} │ out_of_bounds {}
    ⊤ ▷ fault "stop"

//! run unwind([token#1, token#2, token#3], 0, 2) => faulted "stop" trace [token.release(token#2) -> released; token.release(token#3) -> released; token.release(token#1) -> released]
//! run unwind([token#1, token#2, token#3], 2, 0) => faulted "stop" trace [token.release(token#3) -> released; token.release(token#1) -> released; token.release(token#2) -> released]
//! run unwind([token#1, token#2, token#3], 1, 1) => faulted "stop" trace [token.release(token#1) -> released; token.release(token#2) -> released; token.release(token#3) -> released]
//! run unwind([token#1, token#2, token#3], 3, 0) => faulted "stop" trace [token.release(token#1) -> released; token.release(token#2) -> released; token.release(token#3) -> released]
"#;

#[test]
fn a_fault_releases_each_moved_resource_once_in_its_new_position() {
    check_native(RELEASE, 4);
}

// Built-in decisions and captured outcomes share the public contract.
const DECISIONS: &str = "
control deferred(source: [u8], i: usize, j: usize, early: bool)
    ■ { changed {v: [u8]} │ missed {v: [u8]} │ other {v: [u8]} }
    ⊤ ▷ ~v: [u8] := source
    ⊤ ▷ d : Δ slide(&~v, i, j) ▸ out_of_bounds {} │ moved {}
    ⊤ ▷ t : ? early
    t.true ▷ ■ other {v}
    d.out_of_bounds ▷ ■ missed {v}
    d.moved ▷ ■ changed {v}

control captured(source: [u8], i: usize, j: usize)
    ■ { changed {v: [u8]} │ missed {v: [u8]} }
    ⊤ ▷ ~v: [u8] := source
    ⊤ ▷ result := capture slide(&~v, i, j)
    ⊤ ▷ d : Δ outcome(result) ▸ out_of_bounds {} │ moved {}
    d.out_of_bounds ▷ ■ missed {v}
    d.moved ▷ ■ changed {v}

//! run deferred([2,4,6], 0, 2, false) => done changed {[4,6,2]}
//! run deferred([2,4,6], 3, 0, false) => done missed {[2,4,6]}
//! run deferred([2,4,6], 2, 0, true) => done other {[6,2,4]}
//! run deferred([2,4,6], 3, 0, true) => done other {[2,4,6]}
//! run captured([2,4,6], 2, 0) => done changed {[6,2,4]}
//! run captured([2,4,6], 0, 0) => done changed {[2,4,6]}
//! run captured([2,4,6], 0, 3) => done missed {[2,4,6]}
";

const GUARDED: &str = "
control bounded(source: [u8], i: usize, j: usize)
    ■ { changed {v: [u8]} │ missed {v: [u8]} }
    ⊤ ▷ ~v: [u8] := source
    ⊤ ▷ t : ? i < len(v) ∧ j < len(v)
    t.false ▷ ■ missed {v}
    ⊤ ▷ d : Δ slide(&~v, i, j) ▸ moved {} │ out_of_bounds {}
    d.out_of_bounds ▷ ⊥
    ⊤ ▷ ■ changed {v}

//! run bounded([2,4,6], 0, 2) => done changed {[4,6,2]}
//! run bounded([2,4,6], 2, 1) => done changed {[2,6,4]}
//! run bounded([2,4,6], 1, 1) => done changed {[2,4,6]}
//! run bounded([], 0, 0) => done missed {[]}
";

#[test]
fn immediate_misses_keep_their_disposition_and_other_slides_keep_the_result_tag() {
    check_native(DECISIONS, 7);
    check_native(GUARDED, 4);

    let checked_ir = |source| {
        let program = villanelle_v2::load(source).unwrap();
        emit_llvm(&program, 64).unwrap()
    };
    let guarded = checked_ir(GUARDED);
    let mut lines = guarded.lines();
    lines
        .find(|line| line.starts_with("slide_out_of_bounds_") && line.ends_with(':'))
        .unwrap();
    let target = lines
        .next()
        .unwrap()
        .trim()
        .strip_prefix("br label %")
        .unwrap();
    assert!(guarded.contains(&format!("{target}:\n  unreachable\n")));
    assert!(!guarded.contains("phi i32 [ 1, %slide_out_of_bounds_"));
    assert_eq!(
        checked_ir(DECISIONS)
            .matches("phi i32 [ 1, %slide_out_of_bounds_")
            .count(),
        2
    );
}

fn check_native(source: &str, count: usize) {
    let report = script::check(source);
    assert!(report.failures.is_empty(), "{:?}", report.failures);
    assert_eq!((report.runs, report.compared), (count, count));
    let (typed, runs) = script::native_runs(source).unwrap();
    check::check(&typed).unwrap().revalidate().unwrap();
    for bits in [32, 64] {
        for opt in [0, 2] {
            let native = run_native_batch(&typed, &runs, bits, opt).unwrap();
            assert_eq!(native.len(), count);
            for (spec, (end, trace)) in runs.iter().zip(native) {
                let observed = compare(
                    &typed,
                    &spec.entry,
                    spec.arguments.clone(),
                    &mut Script::default(),
                    &spec.config(bits),
                );
                assert_eq!(observed.verdict, Verdict::Same);
                assert_eq!(
                    (end.to_string(), trace),
                    (observed.oracle.end.to_string(), observed.oracle.trace),
                    "usize {bits} -O{opt}"
                );
            }
        }
    }
}
