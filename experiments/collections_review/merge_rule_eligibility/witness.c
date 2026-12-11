#include "module.h"
#include <assert.h>
#include <inttypes.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>

typedef vn2_struct_lot Row;
static const char *const methods[] = {"ordered", "observed", "forwarded", "escaping", "two_field"};
static const void *expected_rule;
static unsigned keys[8], sorted[8], pairs[8][2], pair_count, seen;
static char *owners[8];
static size_t requests, refuse_at;
static int active;
static char events[512];
static size_t used;

static void record(char kind, size_t detail) {
    int n = snprintf(events + used, sizeof(events) - used, "%c%zu,", kind, detail);
    assert(n > 0 && (size_t)n < sizeof(events) - used);
    used += (size_t)n;
}

// Link these three wrappers only around the compiled Rails allocations. Host
// construction and observation take place outside the measured call.
void *__real_malloc(size_t);
void *__real_realloc(void *, size_t);
void __real_free(void *);
static int refused(char kind, size_t bytes) {
    if (!active) return 0;
    record(kind, bytes);
    if (++requests != refuse_at) return 0;
    assert(seen == 0);
    fprintf(stderr, "refused %zu %s\n", requests, events);
    fflush(stderr);
    return 1;
}
void *__wrap_malloc(size_t n) { return refused('M', n) ? NULL : __real_malloc(n); }
void *__wrap_realloc(void *old, size_t n) { return refused('R', n) ? NULL : __real_realloc(old, n); }
void __wrap_free(void *p) {
    if (active && p) record('F', 0);
    __real_free(p);
}

static void observe(const void *rule, const Row *a, const Row *b) {
    assert(expected_rule == rule && seen < pair_count);
    unsigned lhs = pairs[seen][0], rhs = pairs[seen][1];
    assert(a->price == keys[lhs] && b->price == keys[rhs]);
    assert(a->owner.data == owners[lhs] && b->owner.data == owners[rhs]);
    assert(a->owner.len == 1 && b->owner.len == 1);
    assert(a->owner.data[0] == (char)('A' + lhs) && b->owner.data[0] == (char)('A' + rhs));
    record('C', 10 * lhs + rhs);
    ++seen;
}
int32_t vn2_ext_observe(const vn2_struct_audited *rule, const Row *a, const Row *b) {
    observe(rule, a, b);
    return VN2_OBSERVE_SEEN;
}
int32_t vn2_ext_host_compare(const vn2_struct_delegated *rule, const Row *a, const Row *b) {
    observe(rule, a, b);
    if (a->price == b->price) return VN2_HOST_COMPARE_EQUAL;
    int before = rule->falling ? a->price > b->price : a->price < b->price;
    return before ? VN2_HOST_COMPARE_BEFORE : VN2_HOST_COMPARE_AFTER;
}

static int before(unsigned a, unsigned b, unsigned down) {
    return down ? keys[a] > keys[b] : keys[a] < keys[b];
}

static void model(unsigned left, unsigned total, unsigned down) {
    // Insertion on IDs gives the stable reference order independently of the
    // two-way cursor model used to predict each observed comparator call.
    for (unsigned i = 0; i < total; ++i) {
        unsigned j = i;
        while (j && before(i, sorted[j-1], down)) { sorted[j] = sorted[j-1]; --j; }
        sorted[j] = i;
    }
    pair_count = 0;
    unsigned a = 0, b = left;
    if (left <= total - left) {
        while (a < left && b < total) {
            pairs[pair_count][0] = a; pairs[pair_count++][1] = b;
            if (before(b, a, down)) ++b; else ++a;
        }
    } else {
        a = left; b = total;
        while (a && b > left) {
            pairs[pair_count][0] = a-1; pairs[pair_count++][1] = b-1;
            if (before(b-1, a-1, down)) --a; else --b;
        }
    }
}

static int32_t invoke(unsigned method, uint8_t down, const vn2_vec *left, const vn2_vec *right, vn2_vec *out) {
    switch (method) {
    case 0: { vn2_struct_tariff rule = {down}; return vn2_call_ordered_rows(left, right, &rule, out); }
    case 1: { vn2_struct_audited rule = {down}; expected_rule = &rule; return vn2_call_observed_rows(left, right, &rule, out); }
    case 2: { vn2_struct_delegated rule = {down}; expected_rule = &rule; return vn2_call_forwarded_rows(left, right, &rule, out); }
    case 3: { vn2_struct_lent rule = {down}; return vn2_call_escaping_rows(left, right, &rule, out); }
    case 4: { vn2_struct_paired rule = {down, 1}; return vn2_call_two_field_rows(left, right, &rule, out); }
    }
    abort();
}

static void exercise(unsigned method, unsigned left, unsigned right, uint8_t down, int spare) {
    const unsigned left_keys[] = {1, 3, 3, 8}, right_keys[] = {2, 3, 3, 7};
    unsigned total = left + right, capacity = left && spare ? total : left;
    Row *l = capacity ? malloc(capacity * sizeof(*l)) : NULL;
    Row *r = right ? malloc(right * sizeof(*r)) : NULL;
    assert((l || !capacity) && (r || !right));
    for (unsigned i = 0; i < total; ++i) {
        unsigned rank = i < left ? left_keys[i] : right_keys[i-left];
        keys[i] = down ? 9-rank : rank;
        owners[i] = malloc(1);
        assert(owners[i]);
        *owners[i] = (char)('A' + i);
        Row entry = {keys[i], {owners[i], 1, 1}};
        if (i < left) l[i] = entry; else r[i-left] = entry;
    }
    model(left, total, down);
    vn2_vec first = {l, left, capacity}, second = {r, right, right}, out = {0};
    seen = 0; requests = 0; used = 0; events[0] = '\0';
    active = 1;
    int32_t result = invoke(method, down, &first, &second, &out);
    active = 0; expected_rule = NULL;
    assert(result == 0 && out.len == total && seen == ((method == 1 || method == 2) ? pair_count : 0));
    for (unsigned i = 0; i < total; ++i) {
        const Row *row = &((const Row *)out.data)[i];
        unsigned id = sorted[i];
        assert(row->price == keys[id] && row->owner.data == owners[id]);
        assert(row->owner.len == 1 && row->owner.cap == 1 && row->owner.data[0] == (char)('A' + id));
        free(owners[id]);
    }
    free(vn2_vec_storage(&out, sizeof(Row)));
    printf("%s %u %u %u %d %u %zu %s\n", methods[method], left, right, down, spare, seen, requests, events);
}

int main(int argc, char **argv) {
    if (argc == 4 && !strcmp(argv[1], "refuse")) {
        unsigned method = !strcmp(argv[2], "observed");
        assert(method || !strcmp(argv[2], "ordered"));
        refuse_at = strtoul(argv[3], NULL, 10);
        assert(refuse_at != 0);
        exercise(method, 3, 4, 0, 0);
        return 2; // The requested refusal must reach the native exhaustion trap.
    }
    assert(argc == 1);
    for (unsigned m = 0; m < sizeof(methods) / sizeof(*methods); ++m) {
        for (uint8_t down = 0; down < 2; ++down) {
            exercise(m, 3, 4, down, 0);
            exercise(m, 4, 3, down, 1);
            exercise(m, 0, 4, down, 0);
            exercise(m, 4, 0, down, 0);
            exercise(m, 0, 0, down, 0);
        }
    }
}
