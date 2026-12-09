/* A C host of `slice2_surface/tails_to_a_host.rails` (review finding RB15).
 * The module's requests go to a checking allocator: each block has guard
 * bytes after it, a free must name the start of a live block, and nothing is
 * live at the end. The host frees each vector the module gives it by its
 * storage, which for a tail is not its data, and reads and drops each map by
 * the accessor functions of its type. */
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include "tails.h"

#define GUARD 16
#define BLOCKS 64
static unsigned char *block[BLOCKS];
static size_t size[BLOCKS];
static int live;

static void fail(const char *what) {
    printf("FAIL %s\n", what);
    exit(1);
}
static void guard(unsigned char *p, size_t n) { memset(p + n, 0xA5, GUARD); }
static void check(int i) {
    for (int g = 0; g < GUARD; g++) {
        if (block[i][size[i] + g] != 0xA5) fail("a write past the end of a block");
    }
}
static int find(void *p) {
    for (int i = 0; i < BLOCKS; i++) {
        if (block[i] == p) return i;
    }
    fail("a free or realloc of a pointer that starts no live block");
    return -1;
}
void *t_malloc(uint64_t n) {
    for (int i = 0; i < BLOCKS; i++) {
        if (block[i] == NULL) {
            block[i] = malloc(n + GUARD);
            size[i] = n;
            guard(block[i], n);
            live++;
            return block[i];
        }
    }
    fail("too many blocks");
    return NULL;
}
void *t_realloc(void *old, uint64_t n) {
    if (old == NULL) return t_malloc(n);
    int i = find(old);
    check(i);
    block[i] = realloc(block[i], n + GUARD);
    size[i] = n;
    guard(block[i], n);
    return block[i];
}
void t_free(void *p) {
    if (p == NULL) return;
    int i = find(p);
    check(i);
    free(block[i]);
    block[i] = NULL;
    live--;
}

static vn2_vec make(uint32_t n, uint32_t first) {
    if (n == 0) return (vn2_vec){NULL, 0, 0};
    uint32_t *d = t_malloc(n * sizeof(uint32_t));
    for (uint32_t i = 0; i < n; i++) d[i] = first + i;
    return (vn2_vec){d, n, n};
}
/* Prints a vector the module gave, says what its storage is (with the
 * capacity of a buffer of its own), and frees it. */
static void show(const vn2_vec *v) {
    const uint32_t *d = v->data;
    printf("[");
    for (uint64_t i = 0; i < v->len; i++) printf(i ? ", %u" : "%u", d[i]);
    if (v->cap & VN2_VEC_TAIL) {
        printf("] tail\n");
    } else if (v->cap != 0) {
        printf("] own %llu\n", (unsigned long long)v->cap);
    } else {
        printf("] none\n");
    }
    t_free(vn2_vec_storage(v, sizeof(uint32_t)));
}

/* An entry of a map u32 ⇀ u32: the key, then the value. */
typedef vn2_map_u32_u32_entry entry;

/* A map of the keys 1..n, each with ten times its key as its value, given as
 * a sorted array of its entries. */
static vn2_map make_map(uint32_t n) {
    if (n == 0) return (vn2_map){NULL, 0, 0};
    entry *e = t_malloc(n * sizeof(entry));
    for (uint32_t i = 0; i < n; i++) e[i] = (entry){i + 1, 10 * (i + 1)};
    return (vn2_map){e, n, n};
}
/* Prints a map the module gave by its accessor functions, says what its
 * storage is, and drops it by them. A map of more than four entries is
 * printed as its first two, `..` and its last, with its length after, and
 * `wrong` where its keys do not ascend. What the storage is the test reads
 * from the representation, which a host need not know: a map of up to one
 * leaf is an array, which `pop_first` leaves a tail, and one that grows past
 * a leaf a tree (oracle section 16.47). */
static void show_map(vn2_map *m) {
    printf("{");
    for (uint64_t i = 0; i < m->len; i++) {
        const entry *e = vn2_map_u32_u32_entry_at(m, i);
        if (i > 0 && e->key <= vn2_map_u32_u32_entry_at(m, i - 1)->key) printf("wrong ");
        if (m->len <= 4 || i < 2 || i + 1 == m->len) {
            printf(i ? ", %u: %u" : "%u: %u", e->key, e->value);
        } else if (i == 2) {
            printf(", ..");
        }
    }
    printf("}");
    if (m->len > 4) printf(" %llu", (unsigned long long)m->len);
    if (m->cap == VN2_VEC_TAIL) {
        printf(" tree\n");
    } else if (m->cap & VN2_VEC_TAIL) {
        printf(" tail\n");
    } else if (m->cap != 0) {
        printf(" own %llu\n", (unsigned long long)m->cap);
    } else {
        printf(" none\n");
    }
    vn2_map_u32_u32_drop(m);
}

int main(void) {
    for (uint32_t n = 0; n <= 4; n++) {
        vn2_vec v = make(n, 1), tail = {0};
        uint32_t head = 0;
        int32_t tag = vn2_call_rest(&v, &head, &tail);
        printf("rest %u: %d %u ", n, tag, head);
        if (tag == VN2_REST_ITEM) show(&tail); else printf("\n");
    }
    for (uint32_t n = 2; n <= 4; n++) {
        vn2_vec v = make(n, 1), tail = {0};
        uint32_t first = 0, second = 0;
        int32_t tag = vn2_call_rest_twice(&v, &first, &second, &tail);
        printf("rest_twice %u: %d %u %u ", n, tag, first, second);
        show(&tail);
    }
    for (uint32_t n = 1; n <= 3; n++) {
        vn2_vec v = make(n, 1), tail = {0};
        uint32_t head = 0;
        int32_t tag = vn2_call_grow(&v, 9, &head, &tail);
        printf("grow %u: %d %u ", n, tag, head);
        show(&tail);
    }
    for (uint32_t n = 1; n <= 4; n++) {
        vn2_vec v = make(n, 1), other = make(2, 7), tail = {0};
        uint32_t head = 0;
        int32_t tag = vn2_call_join(&v, &other, &head, &tail);
        printf("join %u: %d %u ", n, tag, head);
        show(&tail);
    }
    for (uint32_t n = 0; n <= 3; n++) {
        vn2_map m = make_map(n), rest = {0};
        uint32_t key = 0, value = 0;
        int32_t tag = vn2_call_least(&m, &key, &value, &rest);
        printf("least %u: %d %u %u ", n, tag, key, value);
        if (tag == VN2_LEAST_ITEM) show_map(&rest); else printf("\n");
    }
    uint32_t keys[] = {9, 2, 5};
    uint32_t sizes[] = {3, 3, 1};
    for (int c = 0; c < 3; c++) {
        vn2_map m = make_map(sizes[c]), filled = {0}, replaced = {0};
        uint32_t first = 0, rfirst = 0, previous = 0;
        int32_t tag = vn2_call_refill(&m, keys[c], &first, &filled, &rfirst, &previous, &replaced);
        printf("refill %u %u: %d ", sizes[c], keys[c], tag);
        if (tag == VN2_REFILL_FILLED) {
            printf("%u ", first);
            show_map(&filled);
        } else {
            printf("%u %u ", rfirst, previous);
            show_map(&replaced);
        }
    }
    /* A static vector and a static map (capacity 0: storage the host keeps)
     * are copied into a buffer of their own on their first take and
     * pop_first, so what the module gives back is a tail of that copy, which
     * the host frees, and the static storage is as it was. */
    static uint32_t fixed[3] = {1, 2, 3};
    static entry fixed_entries[3] = {{1, 10}, {2, 20}, {3, 30}};
    for (uint32_t n = 1; n <= 3; n++) {
        vn2_vec v = {fixed, n, 0}, tail = {0};
        uint32_t head = 0;
        int32_t tag = vn2_call_rest(&v, &head, &tail);
        printf("rest static %u: %d %u ", n, tag, head);
        show(&tail);
    }
    for (uint32_t n = 1; n <= 3; n++) {
        vn2_map m = {fixed_entries, n, 0}, rest = {0};
        uint32_t key = 0, value = 0;
        int32_t tag = vn2_call_least(&m, &key, &value, &rest);
        printf("least static %u: %d %u %u ", n, tag, key, value);
        show_map(&rest);
    }
    /* A map longer than a leaf that a host gives stays an array through
     * `pop_first`, a static one copied first, and becomes a tree where an
     * insert adds a key to it; a replacement leaves it an array. */
    static entry long_entries[70];
    for (uint32_t i = 0; i < 70; i++) long_entries[i] = (entry){i + 1, 10 * (i + 1)};
    {
        vn2_map m = {long_entries, 70, 0}, rest = {0};
        uint32_t key = 0, value = 0;
        int32_t tag = vn2_call_least(&m, &key, &value, &rest);
        printf("least static 70: %d %u %u ", tag, key, value);
        show_map(&rest);
    }
    uint32_t long_keys[] = {200, 5, 200};
    for (int c = 0; c < 3; c++) {
        vn2_map m = c < 2 ? make_map(70) : (vn2_map){long_entries, 70, 0};
        vn2_map filled = {0}, replaced = {0};
        uint32_t first = 0, rfirst = 0, previous = 0;
        int32_t tag = vn2_call_refill(&m, long_keys[c], &first, &filled, &rfirst, &previous, &replaced);
        printf("refill %s70 %u: %d ", c < 2 ? "" : "static ", long_keys[c], tag);
        if (tag == VN2_REFILL_FILLED) {
            printf("%u ", first);
            show_map(&filled);
        } else {
            printf("%u %u ", rfirst, previous);
            show_map(&replaced);
        }
    }
    printf("fixed %u %u %u %u %u %u %u %u\n", fixed[0], fixed[1], fixed[2], fixed_entries[0].key,
           fixed_entries[1].value, fixed_entries[2].value, long_entries[0].key,
           long_entries[69].value);
    printf("live %d\n", live);
    return 0;
}
