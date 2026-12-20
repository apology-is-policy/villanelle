/* Link with the module and header emitted for held.rails. */
#include <stdio.h>
#include <stdlib.h>
#include "module.h"

typedef vn2_struct_deadlines__entry entry;
typedef vn2_struct_ledger ledger;

#define EMPTY_HEAD (VN2_VEC_TAIL | (VN2_VEC_TAIL - 1))
#define REQUIRE(test) do { if (!(test)) { \
    fprintf(stderr, "line %d, size %u: %s\n", __LINE__, n, #test); \
    exit(1); \
} } while (0)

static void check(const ledger *book, uintptr_t storage, unsigned n) {
    vn2_vec v = book->due.items;
    REQUIRE(book->owner == 71 && book->due.next == n);
    REQUIRE(book->head == (n ? 0 : EMPTY_HEAD));
    REQUIRE((uintptr_t)vn2_vec_storage(&v, sizeof(entry)) == storage);
    REQUIRE(v.len == n && v.cap == n + 7);
    const entry *items = v.data;
    for (unsigned i = 0; i < n; ++i) {
        REQUIRE(items[i].until == 500 + i);
        REQUIRE(items[i].order == i);
        REQUIRE(items[i].slot == i);
    }
}

static void empty(const ledger *book, unsigned n) {
    REQUIRE(book->owner == 0 && book->head == EMPTY_HEAD);
    REQUIRE(book->due.next == 0);
    REQUIRE(book->due.items.len == 0 && book->due.items.cap == 0);
    REQUIRE(vn2_vec_storage(&book->due.items, sizeof(entry)) == NULL);
}

static void trip(unsigned n) {
    entry *items = malloc((n + 7) * sizeof(*items));
    REQUIRE(items != NULL);
    for (unsigned i = 0; i < n; ++i)
        items[i] = (entry){500 + i, i, i};
    uintptr_t storage = (uintptr_t)items;
    ledger q = {71, n ? 0 : EMPTY_HEAD, {{items, n, n + 7}, n}};
    ledger parked, back, unused;
    REQUIRE(vn2_call_park(&q, &parked) == VN2_PARK_PARKED);
    empty(&q, n);
    check(&parked, storage, n);
    REQUIRE(vn2_call_reclaim(&q, 72, &parked, &back) == VN2_RECLAIM_REFUSED);
    empty(&q, n);
    check(&back, storage, n);
    REQUIRE(vn2_call_reclaim(&q, 71, &back, &unused) == VN2_RECLAIM_RESUMED);
    check(&q, storage, n);
    free(vn2_vec_storage(&q.due.items, sizeof(entry)));
}

int main(void) {
    const unsigned sizes[] = {0, 1, 3, 1024, 4096};
    for (unsigned i = 0; i < sizeof(sizes) / sizeof(*sizes); ++i) trip(sizes[i]);
    puts("5 ledger transfers kept storage, capacity and entries");
    return 0;
}
