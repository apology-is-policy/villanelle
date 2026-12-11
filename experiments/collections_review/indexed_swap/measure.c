#define _POSIX_C_SOURCE 200809L
#include "exchange.h"
#include <assert.h>
#include <inttypes.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <time.h>

typedef vn2_struct_row Row;
typedef int32_t (*Swap)(vn2_vec *, uint64_t, uint64_t);
extern int32_t rust_checked_swap(vn2_vec *, uint64_t, uint64_t);
static Swap volatile implementations[] = {vn2_call_exchange, rust_checked_swap};

struct Indices { size_t left, right; };
enum { CALLS = 262144, TRIALS = 11 };
static int count_allocations;
static uint64_t allocations, requested, frees;
extern void *__real_malloc(size_t);
extern void *__real_calloc(size_t, size_t);
extern void *__real_realloc(void *, size_t);
extern void __real_free(void *);

void *__wrap_malloc(size_t n) {
    if (count_allocations) { ++allocations; requested += n; }
    return __real_malloc(n);
}
void *__wrap_calloc(size_t n, size_t width) {
    if (count_allocations) { ++allocations; requested += n * width; }
    return __real_calloc(n, width);
}
void *__wrap_realloc(void *old, size_t n) {
    if (count_allocations) { ++allocations; requested += n; }
    return __real_realloc(old, n);
}
void __wrap_free(void *block) {
    if (count_allocations) ++frees;
    __real_free(block);
}

static uint64_t ns(void) {
    struct timespec time;
    assert(clock_gettime(CLOCK_MONOTONIC, &time) == 0);
    return (uint64_t)time.tv_sec * UINT64_C(1000000000) + (uint64_t)time.tv_nsec;
}

static uint64_t next(uint64_t *state) {
    *state ^= *state >> 12;
    *state ^= *state << 25;
    *state ^= *state >> 27;
    return *state * UINT64_C(2685821657736338717);
}

enum Pattern { RANDOM, ADJACENT, MIXED, SELF, MISS };
static const char *names[] = {"random", "adjacent", "mixed", "self", "miss"};

static void measure(size_t n, enum Pattern pattern) {
    Row *storage = malloc(n * sizeof(*storage));
    Row *initial = malloc(n * sizeof(*initial));
    size_t *order = malloc(n * sizeof(*order));
    struct Indices *stream = malloc(CALLS * sizeof(*stream));
    assert(storage && initial && order && stream);
    for (size_t i = 0; i < n; ++i) {
        char *id = malloc(1);
        assert(id);
        *id = (char)(i % 97);
        initial[i] = (Row){i, {id, 1, 1}};
        order[i] = i;
    }
    uint64_t rng = UINT64_C(0xb10f271ba9e5), expected_tags = 0, swaps = 0;
    for (size_t i = 0; i < CALLS; ++i) {
        size_t a = next(&rng) % n, b = next(&rng) % n;
        if (pattern == ADJACENT) b = (a + 1) % n;
        if (pattern == SELF) b = a;
        if (pattern == MISS || (pattern == MIXED && i % 4 == 0)) {
            if (i & 4) a = n; else b = SIZE_MAX;
        } else if (pattern == MIXED && i % 4 == 1) {
            b = a;
        }
        stream[i] = (struct Indices){a, b};
        if (a >= n || b >= n) {
            expected_tags += i + 1;
        } else if (a != b) {
            ++swaps;
            size_t tmp = order[a]; order[a] = order[b]; order[b] = tmp;
        }
    }

    for (size_t trial = 0; trial <= TRIALS; ++trial) {
        for (size_t half = 0; half < 2; ++half) {
            size_t language = (trial + half) % 2;
            Swap operate = implementations[language];
            memcpy(storage, initial, n * sizeof(*storage));
            vn2_vec vector = {storage, n, n};
            uint64_t tags = 0;
            allocations = requested = frees = 0;
            count_allocations = 1;
            uint64_t start = ns();
            for (size_t i = 0; i < CALLS; ++i) {
                int32_t tag = operate(&vector, stream[i].left, stream[i].right);
                tags += (uint64_t)tag * (i + 1);
            }
            uint64_t elapsed = ns() - start;
            count_allocations = 0;
            assert(tags == expected_tags && vector.data == storage && vector.len == n && vector.cap == n);
            assert(allocations == 0 && requested == 0 && frees == 0);
            for (size_t i = 0; i < n; ++i) {
                const Row *wanted = &initial[order[i]];
                assert(storage[i].rank == wanted->rank && storage[i].id.data == wanted->id.data);
                assert(storage[i].id.len == 1 && storage[i].id.cap == 1);
                assert(*storage[i].id.data == (char)(order[i] % 97));
            }
            if (trial > 0) {
                printf("%zu,%s,%s,%zu,%d,%" PRIu64 ",%" PRIu64 ",%" PRIu64 ",%" PRIu64 ",%" PRIu64 "\n",
                       n, names[pattern], language ? "rust" : "rails", trial, CALLS, elapsed,
                       swaps, allocations, requested, frees);
            }
        }
    }
    for (size_t i = 0; i < n; ++i) free((void *)storage[i].id.data);
    free(storage); free(initial); free(order); free(stream);
}

int main(void) {
    _Static_assert(sizeof(Row) == 32, "both implementations exchange a 32-byte owning row");
    puts("rows,pattern,implementation,trial,calls,elapsed_ns,nontrivial_swaps,allocations,requested_bytes,frees");
    const size_t sizes[] = {128, 4096, 65536};
    for (size_t i = 0; i < sizeof(sizes) / sizeof(*sizes); ++i) {
        for (enum Pattern p = RANDOM; p <= MISS; ++p) measure(sizes[i], p);
    }
}
