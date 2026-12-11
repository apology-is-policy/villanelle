//! Native indexed swap moves the original owners inside their vector, including a tail.
use std::process::Command;

use villanelle_v2::{
    check,
    codegen::{emit_c_header, emit_llvm, run_native_batch},
    differential::{Verdict, compare},
    host::Script,
    script,
};

const EXCHANGE: &str = "
struct row {marker : u8, name : string, payload : [u32]}

control exchange(values : &~[row], left : usize, right : usize)
    ■ { swapped {} │ out_of_bounds {} }
    ⊤ ▷ s : Δ swap(values, left, right) ▸ swapped {} │ out_of_bounds {}
    s.swapped ▷ ■ swapped {}
    ⊤ ▷ ■ out_of_bounds {}

control nested_operands(values : &~[[u8]], k : u8)
    ⊢ len(values) ≥ 4
    ■ { swapped {} │ out_of_bounds {} }
    ⊤ ▷ s : Δ swap(&~values[len([k, k, k])], len([k]), len([k, k])) ▸ swapped {} │ out_of_bounds {}
    s.swapped ▷ ■ swapped {}
    ⊤ ▷ ■ out_of_bounds {}

control bound_operands(values : &~[[u8]], k : u8)
    ⊢ len(values) ≥ 4
    ■ { swapped {} │ out_of_bounds {} }
    ⊤ ▷ row : &~[u8] := &~values[len([k, k, k])]
    ⊤ ▷ s : Δ swap(row, len([k]), len([k, k])) ▸ swapped {} │ out_of_bounds {}
    s.swapped ▷ ■ swapped {}
    ⊤ ▷ ■ out_of_bounds {}

control use_nested(input : [[u8]], k : u8)
    ⊢ len(input) ≥ 4
    ■ { done {output : [[u8]]} }
    ⊤ ▷ ~rows : [[u8]] := input
    ⊤ ▷ s : Δ nested_operands(&~rows, k) ▸ swapped {} │ out_of_bounds {}
    ⊤ ▷ ■ done {rows}

//! run use_nested([[], [], [], [2, 4, 9]], 7) => done done {[[], [], [], [2, 9, 4]]}
//! run use_nested([[], [], [], [2]], 7) => done done {[[], [], [], [2]]}
";

// Compare the addresses of BOTH owned fields in every row, including the hidden
// prefix of a tail. Any allocator call from the generated operation aborts.
const HOST: &str = r#"
#include "swap.h"
#include <assert.h>
#include <stddef.h>
#include <stdlib.h>
#include <stdio.h>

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

typedef vn2_struct_row row;
_Static_assert(offsetof(row, name) > sizeof(uint8_t), "test padding before an owning field");

static void check_call(vn2_vec *v, row *storage, const row originals[5],
                       unsigned order[5], unsigned offset, uint64_t a, uint64_t b) {
    vn2_vec before = *v;
    int32_t result = vn2_call_exchange(v, a, b);
    if (a < before.len && b < before.len) {
        assert(result == VN2_EXCHANGE_SWAPPED);
        unsigned tmp = order[offset + a];
        order[offset + a] = order[offset + b];
        order[offset + b] = tmp;
    } else {
        assert(result == VN2_EXCHANGE_OUT_OF_BOUNDS);
    }
    assert(v->data == before.data && v->len == before.len && v->cap == before.cap);
    for (unsigned i = 0; i < 5; ++i) {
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
    row fixed[5];
    row *storage = is_static ? fixed : malloc(5 * sizeof(row));
    assert(storage);
    row originals[5];
    unsigned order[5] = {0, 1, 2, 3, 4};
    for (unsigned i = 0; i < 5; ++i) {
        char *name = malloc(1);
        uint32_t *payload = malloc(sizeof(*payload));
        assert(name && payload);
        *name = (char)('a' + i);
        *payload = 100 + i;
        storage[i] = (row){(uint8_t)(20 + i), {name, 1, 1}, {payload, 1, 1}};
        originals[i] = storage[i];
    }
    vn2_vec v = {storage + offset, 5 - offset,
                 is_static ? 0 : offset ? VN2_VEC_TAIL | offset : 5};
    uint64_t max_index = VN2_VEC_TAIL | (VN2_VEC_TAIL - 1);
    check_call(&v, storage, originals, order, offset, 0, v.len - 1);
    check_call(&v, storage, originals, order, offset, 1, 1);
    check_call(&v, storage, originals, order, offset, v.len, 0);
    check_call(&v, storage, originals, order, offset, 0, v.len);
    check_call(&v, storage, originals, order, offset, max_index, max_index);
    assert(vn2_vec_storage(&v, sizeof(row)) == (is_static ? NULL : storage));
    for (unsigned i = 0; i < 5; ++i) {
        free((void *)storage[i].name.data);
        free(storage[i].payload.data);
    }
    if (!is_static) free(storage);
}

int main(void) {
    vn2_vec empty = {NULL, 0, 0};
    assert(vn2_call_exchange(&empty, 0, 0) == VN2_EXCHANGE_OUT_OF_BOUNDS);
    exercise(0, 0);
    exercise(2, 0);
    exercise(0, 1);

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
            assert(result == (len == 3 ? VN2_NESTED_OPERANDS_SWAPPED :
                VN2_NESTED_OPERANDS_OUT_OF_BOUNDS));
            assert(requests == 3 && releases == 3);
            assert(bytes[0] == 2 && bytes[1] == (len == 3 ? 9 : 4) &&
                   bytes[2] == (len == 3 ? 4 : 9));
        }
    }
}
"#;

#[test]
fn swap_retains_the_original_storage_and_owned_fields_without_allocator_calls() {
    let report = script::check(EXCHANGE);
    assert!(report.failures.is_empty(), "{:?}", report.failures);
    assert_eq!((report.runs, report.compared), (2, 2));
    let program = villanelle_v2::load(EXCHANGE).unwrap();
    check::check(&program).unwrap().revalidate().unwrap();
    let dir = std::env::temp_dir().join(format!("vn2_indexed_swap_{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("host.c"), HOST).unwrap();
    for bits in [32, 64] {
        let ir = emit_llvm(&program, bits)
            .unwrap()
            .replace("@malloc(", "@forbidden_malloc(")
            .replace("@realloc(", "@forbidden_realloc(")
            .replace("@free(", "@forbidden_free(");
        std::fs::write(dir.join("swap.ll"), ir).unwrap();
        std::fs::write(dir.join("swap.h"), emit_c_header(&program, bits)).unwrap();
        for opt in ["-O0", "-O2"] {
            let build = Command::new("clang")
                .current_dir(&dir)
                .args([
                    opt,
                    "-Wno-override-module",
                    "swap.ll",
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

control unwind(input : [token], left : usize, right : usize) ■ { done {} } faults
    ⊤ ▷ ~v : [token] := ▾input
    ⊤ ▷ s : Δ swap(&~v, left, right) ▸ swapped {} │ out_of_bounds {}
    ⊤ ▷ fault "stop"

//! run unwind([token#1, token#2, token#3], 0, 2) => faulted "stop" trace [token.release(token#3) -> released; token.release(token#2) -> released; token.release(token#1) -> released]
//! run unwind([token#1, token#2, token#3], 1, 1) => faulted "stop" trace [token.release(token#1) -> released; token.release(token#2) -> released; token.release(token#3) -> released]
//! run unwind([token#1, token#2, token#3], 3, 0) => faulted "stop" trace [token.release(token#1) -> released; token.release(token#2) -> released; token.release(token#3) -> released]
"#;

#[test]
fn a_fault_releases_each_swapped_resource_once_in_its_new_position() {
    let report = script::check(RELEASE);
    assert!(report.failures.is_empty(), "{:?}", report.failures);
    assert_eq!((report.runs, report.compared), (3, 3));
    let (typed, runs) = script::native_runs(RELEASE).unwrap();
    check::check(&typed).unwrap().revalidate().unwrap();
    for bits in [32, 64] {
        for opt in [0, 2] {
            let native = run_native_batch(&typed, &runs, bits, opt).unwrap();
            assert_eq!(native.len(), 3);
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
