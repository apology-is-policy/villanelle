/* Times one search of the compiled Villanelle v2 kernel (search.rails).
 *
 * Usage: driver OPERATION N LIMITS REPETITIONS
 * The values are 0, 1, ..., N-1 as u32. LIMITS is a number, the limit of
 * every search, or `random`, a sequence of limits in 0..=N+1 drawn by the
 * generator that search.rs and measure.py use too. The limits are made
 * before the timer starts. The timer surrounds REPETITIONS searches, each a
 * call of the module's exported control through a pointer the compiler
 * cannot see through, as the Rust baseline calls its search. A failure's
 * reason is released as the module releases a string (when its capacity is
 * not zero). A separate call, outside the timer, counts the allocations of
 * the first search: measure.py renames the module's malloc, realloc and free
 * to the counting functions below.
 * Prints: nanoseconds per search, allocations, peak extra bytes, requested
 * bytes, the first search's code and reason (`-` when there is none), and the
 * sum of the codes of all searches, wrapping. A code is the value + 1 for a
 * hit, 0 for a miss, and 1,000,000 + the length of the reason for a failure.
 */
#include <malloc/malloc.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <time.h>

#include "module.h"

static uint64_t calls, requested, live, peak;

static void allocated(void *p, uint64_t n) {
    if (p == NULL) {
        return;
    }
    calls += 1;
    requested += n;
    live += malloc_size(p);
    if (live > peak) {
        peak = live;
    }
}

void *vn2_m_malloc(uint64_t n) {
    void *p = malloc(n);
    allocated(p, n);
    return p;
}

void *vn2_m_realloc(void *old, uint64_t n) {
    uint64_t before = old == NULL ? 0 : malloc_size(old);
    void *p = realloc(old, n);
    if (p != NULL) {
        live -= before;
        allocated(p, n);
    }
    return p;
}

void vn2_m_free(void *p) {
    if (p != NULL) {
        live -= malloc_size(p);
    }
    free(p);
}

static void release(vn2_string *text) {
    if (text->cap != 0) {
        vn2_m_free((void *)text->data);
    }
}

typedef int32_t (*plain_search)(const vn2_slice *, uint32_t, const uint32_t **);
typedef int32_t (*valid_search)(const vn2_slice *, uint32_t, const uint32_t **, vn2_string *);

int main(int argc, char **argv) {
    if (argc != 5) {
        fprintf(stderr, "usage: driver OPERATION N LIMITS REPETITIONS\n");
        return 2;
    }
    int valid = 0;
    if (strcmp(argv[1], "find_valid") == 0) {
        valid = 1;
    } else if (strcmp(argv[1], "find") != 0) {
        fprintf(stderr, "unknown operation %s\n", argv[1]);
        return 2;
    }
    uint64_t n = strtoull(argv[2], NULL, 10);
    uint64_t repetitions = strtoull(argv[4], NULL, 10);
    if (repetitions == 0) {
        return 2;
    }
    uint32_t *limits = malloc(repetitions * sizeof(uint32_t));
    if (strcmp(argv[3], "random") == 0) {
        uint64_t state = 1;
        for (uint64_t r = 0; r < repetitions; r++) {
            state = state * 6364136223846793005ULL + 1442695040888963407ULL;
            limits[r] = (uint32_t)((state >> 33) % (n + 2));
        }
    } else {
        uint32_t limit = (uint32_t)strtoul(argv[3], NULL, 10);
        for (uint64_t r = 0; r < repetitions; r++) {
            limits[r] = limit;
        }
    }
    uint32_t *items = malloc((n == 0 ? 1 : n) * sizeof(uint32_t));
    for (uint64_t i = 0; i < n; i++) {
        items[i] = (uint32_t)i;
    }
    vn2_slice values = {items, n};
    plain_search volatile hidden_plain = vn2_call_find;
    valid_search volatile hidden_valid = vn2_call_find_valid;

    /* The first search, counted, outside the timer. */
    calls = requested = 0;
    peak = live;
    uint64_t base = live;
    const uint32_t *found = NULL;
    vn2_string reason = {NULL, 0, 0};
    int32_t tag = valid ? hidden_valid(&values, limits[0], &found, &reason)
                        : hidden_plain(&values, limits[0], &found);
    uint64_t counted_calls = calls, counted_peak = peak - base, counted_bytes = requested;
    uint64_t first_code = 0;
    char first_reason[64] = "-";
    if (tag == 0) {
        first_code = (uint64_t)*found + 1;
    } else if (tag == 2) {
        first_code = 1000000 + reason.len;
        snprintf(first_reason, sizeof first_reason, "%.*s", (int)reason.len, reason.data);
        release(&reason);
    } else if (tag != 1) {
        abort();
    }

    uint64_t sum = 0;
    uint64_t start = clock_gettime_nsec_np(CLOCK_UPTIME_RAW);
    if (valid) {
        for (uint64_t r = 0; r < repetitions; r++) {
            const uint32_t *hit = NULL;
            vn2_string why;
            switch (hidden_valid(&values, limits[r], &hit, &why)) {
            case VN2_FIND_VALID_FOUND:
                sum += (uint64_t)*hit + 1;
                break;
            case VN2_FIND_VALID_MISSING:
                break;
            case VN2_FIND_VALID_FAILED:
                sum += 1000000 + why.len;
                release(&why);
                break;
            default:
                abort();
            }
        }
    } else {
        for (uint64_t r = 0; r < repetitions; r++) {
            const uint32_t *hit = NULL;
            if (hidden_plain(&values, limits[r], &hit) == VN2_FIND_FOUND) {
                sum += (uint64_t)*hit + 1;
            }
        }
    }
    uint64_t elapsed = clock_gettime_nsec_np(CLOCK_UPTIME_RAW) - start;
    printf("%.3f,%llu,%llu,%llu,%llu,%s,%llu\n", (double)elapsed / (double)repetitions,
           (unsigned long long)counted_calls, (unsigned long long)counted_peak,
           (unsigned long long)counted_bytes, (unsigned long long)first_code, first_reason,
           (unsigned long long)sum);
    free(items);
    free(limits);
    return 0;
}
