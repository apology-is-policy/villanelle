//! An externally observed comparison is part of the public ordering operation.
use std::{fs, path::Path, process::Command};
use villanelle_v2::{check, codegen, load_surface_file};

const CONSUMER: &str = r#"
struct row {rank: u8, owner: string}
struct direction {down: bool}
extern control observation(a: &row, b: &row, down: bool) ■ before │ equal │ after
implement ordering.comparator for direction
│ type item := row
│ control compare(rule: &direction, a: &row, b: &row) ■ before │ equal │ after
│ │ forward observation(a, b, rule.down)
│ ╵
╵
control arrange(source: [row], rule: &direction) ■ sorted {values: [row]}
│ forward ordering.sort(source, rule)
╵
"#;

// The model counts each comparison and records both original owner identities.
// Equal values at a descending boundary must stop the run. The stateful host
// also changes selected answers by ordinal, so eliding or repeating a call
// can change the resulting order even when the two ranks are equal.
const HOST: &str = r#"
#include "sort.h"
#include <assert.h>
#include <stdlib.h>

enum { max_rows = 65, max_calls = 4096 };
static unsigned order[max_rows], ranks[max_rows], left[max_calls], right[max_calls];
static unsigned count, seen, stateful;
static int answer(unsigned a, unsigned b, unsigned down, unsigned ordinal) {
    if (stateful && ordinal % 7 == 4)
        return ordinal % 2 ? 2 : 0;
    if (ranks[a] == ranks[b])
        return 1;
    return (down ? ranks[a] > ranks[b] : ranks[a] < ranks[b]) ? 0 : 2;
}
static int compare(unsigned a, unsigned b, unsigned down) {
    assert(count < max_calls);
    left[count] = a;
    right[count] = b;
    return answer(a, b, down, count++);
}
int32_t vn2_ext_observation(const vn2_struct_row *a, const vn2_struct_row *b, uint8_t down) {
    unsigned ai = (unsigned char)a->owner.data[0], bi = (unsigned char)b->owner.data[0];
    assert(seen < count && left[seen] == ai && right[seen] == bi);
    assert(a->rank == ranks[ai] && b->rank == ranks[bi]);
    return answer(ai, bi, down, seen++);
}
static void swap(unsigned a, unsigned b) {
    unsigned x = order[a];
    order[a] = order[b];
    order[b] = x;
}
static unsigned prepare(unsigned start, unsigned n, unsigned down) {
    unsigned end = start + 1;
    if (end == n)
        return end;
    int falling = compare(order[end], order[start], down) == 0;
    for (++end; end < n; ++end)
        if ((compare(order[end], order[end - 1], down) == 0) != falling)
            break;
    if (falling)
        for (unsigned i = start, j = end; i < --j; ++i)
            swap(i, j);
    for (; end < n && end - start < 32; ++end)
        for (unsigned i = end; i > start && compare(order[i], order[i - 1], down) == 0; --i)
            swap(i, i - 1);
    return end;
}
static void model(unsigned n, unsigned down) {
    if (n < 2)
        return;
    unsigned split = prepare(0, n, down);
    if (split == n)
        return;
    assert(prepare(split, n, down) == n);
    unsigned i = 0, j = split, k = n;
    if (j <= n - j) {
        while (i != j && j != n) {
            if (compare(order[i], order[j], down) == 2) {
                for (unsigned t = j; t > i; --t)
                    swap(t, t - 1);
                ++j;
            }
            ++i;
        }
    } else {
        while (j != 0 && k != j) {
            if (compare(order[j - 1], order[k - 1], down) == 2) {
                for (unsigned t = j - 1; t + 1 < k; ++t)
                    swap(t, t + 1);
                --j;
            }
            --k;
        }
    }
}
static void exercise(unsigned n, unsigned shape, unsigned down) {
    vn2_struct_row *rows = calloc(n ? n : 1, sizeof(*rows));
    char *owners[max_rows];
    for (unsigned i = 0; i < n; ++i) {
        if (shape == 0)
            ranks[i] = i;
        else if (shape == 1)
            ranks[i] = n - i;
        else if (shape == 2)
            ranks[i] = 3;
        else if (shape == 3)
            ranks[i] = (i * 13 + i / 3) % 7;
        else
            ranks[i] = i == 0 ? 5 : i <= 2 ? 4 : 1;
        order[i] = i;
        owners[i] = malloc(1);
        *owners[i] = (char)i;
        rows[i] = (vn2_struct_row){ranks[i], {owners[i], 1, 1}};
    }
    count = 0;
    seen = 0;
    model(n, down);
    vn2_vec input = {rows, n, n}, output = {0};
    vn2_struct_direction rule = {(uint8_t)down};
    assert(vn2_call_arrange(&input, &rule, &output) == VN2_ARRANGE_SORTED);
    assert(seen == count);
    assert(output.data == rows && output.len == n);
    for (unsigned i = 0; i < n; ++i) {
        assert(rows[i].owner.data == owners[order[i]] && rows[i].rank == ranks[order[i]]);
        free((void *)rows[i].owner.data);
    }
    free(rows);
}
int main(void) {
    const unsigned lengths[] = {0, 1, 2, 3, 7, 31, 32, 33, 63, 64, 65};
    for (unsigned i = 0; i < sizeof(lengths) / sizeof(*lengths); ++i)
        for (unsigned shape = 0; shape < 5; ++shape)
            for (unsigned down = 0; down < 2; ++down)
                for (stateful = 0; stateful < 2; ++stateful)
                    if (lengths[i] <= 64 || (shape <= 2 && !stateful))
                        exercise(lengths[i], shape, down);
}
"#;

#[test]
fn the_public_sort_preserves_observed_comparisons_and_owners() {
    let dir = std::env::temp_dir().join(format!("vn2_sort_comparisons_{}", std::process::id()));
    fs::create_dir_all(&dir).unwrap();
    let library = Path::new(env!("CARGO_MANIFEST_DIR")).join("library/ordering.rails");
    let caller = dir.join("caller.rails");
    let source = format!("import \"{}\" as ordering\n{CONSUMER}", library.display());
    fs::write(&caller, source).unwrap();
    let program = load_surface_file(caller.to_str().unwrap()).unwrap();
    check::check(&program).unwrap().revalidate().unwrap();
    fs::write(dir.join("host.c"), HOST).unwrap();
    for bits in [32, 64] {
        let ir = codegen::emit_llvm(&program, bits).unwrap();
        assert!(ir.contains("merge.reserve:"));
        fs::write(dir.join("sort.ll"), ir).unwrap();
        fs::write(dir.join("sort.h"), codegen::emit_c_header(&program, bits)).unwrap();
        for opt in ["-O0", "-O3"] {
            let build = Command::new("clang")
                .current_dir(&dir)
                .args([
                    opt,
                    "-Wno-override-module",
                    "sort.ll",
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
            let run = Command::new(dir.join("host")).output().unwrap();
            assert!(
                run.status.success(),
                "{}",
                String::from_utf8_lossy(&run.stderr)
            );
        }
    }
    fs::remove_dir_all(dir).unwrap();
}
