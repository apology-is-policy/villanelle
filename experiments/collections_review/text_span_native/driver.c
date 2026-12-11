#define _POSIX_C_SOURCE 200809L
#include "module.h"
#include <assert.h>
#include <inttypes.h>
#include <stdio.h>
#include <stdlib.h>
#include <time.h>

enum { N = 8192, REPEATS = 64, BYTES = 4096 };
#ifdef COMPARE_PREVIOUS
enum { ROUNDS = 18 };
#else
enum { ROUNDS = 17 };
#endif
struct positions { uint64_t a, b; };
static struct positions positions[N];
static unsigned char data[BYTES];
static uint64_t state = UINT64_C(0xa6e012d48bf1975c);
static volatile uint64_t allocation_calls, allocation_bytes, free_calls;
extern void *__real_malloc(size_t);
extern void *__real_realloc(void *, size_t);
extern void __real_free(void *);
void *__wrap_malloc(size_t bytes) {
    ++allocation_calls;
    allocation_bytes += bytes;
    return __real_malloc(bytes);
}
void *__wrap_realloc(void *ptr, size_t bytes) {
    ++allocation_calls;
    allocation_bytes += bytes;
    return __real_realloc(ptr, bytes);
}
void __wrap_free(void *ptr) {
    ++free_calls;
    __real_free(ptr);
}
extern int32_t rust_checked(const vn2_string *, uint64_t, uint64_t, vn2_text_span *);
extern int32_t rust_predicate(const vn2_string *, uint64_t, uint8_t *);
typedef int32_t (*checked)(const vn2_string *, uint64_t, uint64_t, vn2_text_span *);
typedef int32_t (*predicate)(const vn2_string *, uint64_t, uint8_t *);
#ifdef COMPARE_PREVIOUS
extern int32_t previous_vn2_call_range(const vn2_string *, uint64_t, uint64_t, vn2_text_span *);
extern int32_t previous_vn2_call_at_boundary(const vn2_string *, uint64_t, uint8_t *);
#endif
static const struct { const char *name; checked slice; predicate boundary; } methods[] = {
    {"rails", vn2_call_range, vn2_call_at_boundary}, {"rust", rust_checked, rust_predicate},
#ifdef COMPARE_PREVIOUS
    {"previous", previous_vn2_call_range, previous_vn2_call_at_boundary},
#endif
};
static uint64_t next(void) {
    state ^= state << 13;
    state ^= state >> 7;
    return state ^= state << 17;
}
static uint64_t ns(void) {
    struct timespec time;
    assert(clock_gettime(CLOCK_MONOTONIC, &time) == 0);
    return (uint64_t)time.tv_sec * UINT64_C(1000000000) + (uint64_t)time.tv_nsec;
}
static uint64_t boundary(void) {
    static const unsigned offsets[] = {0, 1, 3, 7};
    return (next() % (BYTES / 8)) * 8 + offsets[next() % 4];
}
static vn2_string prepare(unsigned workload) {
    static const unsigned char scalars[] = {'a', 0xc3, 0xa9, 0xf0, 0x9f, 0xa6, 0x8a, 0};
    for (unsigned i = 0; i < BYTES; ++i)
        data[i] = workload == 0 ? (unsigned char)('a' + i % 23) : scalars[i % 8];
    for (unsigned i = 0; i < N; ++i) {
        uint64_t a, b;
        switch (workload) {
        case 0:
            a = next() % BYTES;
            b = a + next() % (BYTES + 1 - a);
            break;
        case 1:
            a = boundary();
            b = boundary();
            if (a > b) { uint64_t tmp = a; a = b; b = tmp; }
            break;
        case 2:
            a = next() % (BYTES + 32);
            b = next() % (BYTES + 32);
            break;
        default:
            a = i % 3 == 0 ? UINT64_MAX : i % 3 == 1 ? 1 : 0;
            b = i % 2;
            break;
        }
        positions[i] = (struct positions){a, b};
    }
    return (vn2_string){(const char *)data, workload == 3 ? 0 : BYTES, 0};
}
static uint64_t exercise(const vn2_string *text, checked slice, predicate boundary_test) {
    uint64_t checksum = 0;
    for (unsigned repeat = 0; repeat < REPEATS; ++repeat) {
        for (unsigned i = 0; i < N; ++i) {
            uint64_t a = positions[i].a;
            if (slice) {
                vn2_text_span out;
                if (slice(text, a, positions[i].b, &out) == VN2_RANGE_SLICE)
                    checksum += UINT64_C(13) + out.len + (uintptr_t)out.data - (uintptr_t)text->data;
            } else {
                uint8_t yes;
                int32_t tag = boundary_test(text, a, &yes);
                checksum += yes + (uint64_t)tag;
            }
        }
    }
    return checksum;
}
int main(void) {
    const char *names[] = {"ascii_valid", "utf8_valid", "utf8_mixed", "empty_edges"};
    puts("workload,operation,implementation,trial,calls,valid_per_8192,ns,allocations,requested_bytes,frees,checksum");
    for (unsigned workload = 0; workload < 4; ++workload) {
        vn2_string text = prepare(workload);
        unsigned hits[2] = {0};
        for (unsigned i = 0; i < N; ++i) {
            uint64_t a = positions[i].a, b = positions[i].b;
            uint8_t boundary, expected_boundary;
            vn2_text_span actual, expected;
            assert(vn2_call_at_boundary(&text, a, &boundary) == rust_predicate(&text, a, &expected_boundary));
            assert(boundary == expected_boundary);
            hits[1] += boundary;
            int32_t tag = vn2_call_range(&text, a, b, &actual);
            assert(tag == rust_checked(&text, a, b, &expected));
#ifdef COMPARE_PREVIOUS
            vn2_text_span prior;
            uint8_t prior_boundary;
            assert(previous_vn2_call_at_boundary(&text, a, &prior_boundary) == VN2_AT_BOUNDARY_RESULT);
            assert(prior_boundary == boundary && previous_vn2_call_range(&text, a, b, &prior) == tag);
            if (tag == VN2_RANGE_SLICE) assert(prior.len == actual.len && prior.data == actual.data);
#endif
            if (tag == VN2_RANGE_SLICE) {
                assert(actual.len == b-a && actual.len == expected.len);
                assert(actual.data == text.data+a && actual.data == expected.data);
                ++hits[0];
            }
        }
        for (unsigned operation = 0; operation < 2; ++operation) {
            uint64_t expected_sum = 0;
            for (unsigned trial = 0; trial <= ROUNDS; ++trial) {
                unsigned n = sizeof methods/sizeof methods[0];
                for (unsigned pass = 0; pass < n; ++pass) {
                    unsigned method = (trial + pass) % n;
                    checked s = operation == 0 ? methods[method].slice : NULL;
                    predicate p = operation == 1 ? methods[method].boundary : NULL;
                    allocation_calls = allocation_bytes = free_calls = 0;
                    uint64_t start = ns();
                    uint64_t sum = exercise(&text, s, p);
                    uint64_t elapsed = ns() - start;
                    assert(!allocation_calls && !allocation_bytes && !free_calls);
                    if (trial == 0 && pass == 0) expected_sum = sum;
                    assert(sum == expected_sum);
                    if (trial)
                        printf("%s,%s,%s,%u,%u,%u,%" PRIu64 ",0,0,0,%" PRIu64 "\n",
                               names[workload], operation ? "boundary" : "slice", methods[method].name,
                               trial, N*REPEATS, hits[operation], elapsed, sum);
                }
            }
        }
    }
}
