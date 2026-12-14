/* Times one ordered query of the compiled Villanelle v2 kernel (bounds.rails).
 *
 * Usage: driver OPERATION N NEEDLES REPETITIONS
 * The source is the sorted vector i / 3 for i in 0..N. NEEDLES is a number,
 * the needle of every query, or `random`, a sequence of needles in
 * 0..=N/3+1 drawn by the generator that bounds.rs and measure.py use too.
 * The needles are made before the timer starts. The timer surrounds
 * REPETITIONS queries, each a call of the module's exported control through
 * a pointer the compiler cannot see through, as the Rust baseline calls its
 * query; building the source and printing are outside it. A separate call,
 * outside the timer, counts the allocations of the first query: measure.py
 * renames the module's malloc, realloc and free to the counting functions
 * below. Prints: nanoseconds per query, allocations, peak extra bytes,
 * requested bytes, the first query's index and value (-1 when there is
 * none), and the sum over all queries of index + value + 1, wrapping.
 */
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <time.h>

/* The usable size of an allocation and a monotonic clock, on macOS and on
 * Linux (the x86-64 measurement of oracle section 16.203). */
#ifdef __APPLE__
#include <malloc/malloc.h>
#define usable_size malloc_size
static uint64_t now(void) { return clock_gettime_nsec_np(CLOCK_UPTIME_RAW); }
#else
#include <malloc.h>
#define usable_size malloc_usable_size
static uint64_t now(void) {
    struct timespec t;
    clock_gettime(CLOCK_MONOTONIC, &t);
    return (uint64_t)t.tv_sec * 1000000000u + (uint64_t)t.tv_nsec;
}
#endif

#include "module.h"

static uint64_t calls, requested, live, peak;

static void allocated(void *p, uint64_t n) {
    if (p == NULL) {
        return;
    }
    calls += 1;
    requested += n;
    live += usable_size(p);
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
    uint64_t before = old == NULL ? 0 : usable_size(old);
    void *p = realloc(old, n);
    if (p != NULL) {
        live -= before;
        allocated(p, n);
    }
    return p;
}

void vn2_m_free(void *p) {
    if (p != NULL) {
        live -= usable_size(p);
    }
    free(p);
}

typedef int32_t (*position_query)(const vn2_slice *, uint32_t, uint64_t *);
typedef int32_t (*equal_query)(const vn2_slice *, uint32_t, uint64_t *, const uint32_t **,
                               uint64_t *);

/* One query: its index, and its value or -1. */
static uint64_t ask(position_query volatile position, equal_query volatile equal,
                    const vn2_slice *source, uint32_t needle, int64_t *value) {
    uint64_t index = 0;
    if (position != NULL) {
        if (position(source, needle, &index) != 0) {
            abort();
        }
        *value = -1;
        return index;
    }
    uint64_t insertion = 0;
    const uint32_t *found = NULL;
    switch (equal(source, needle, &index, &found, &insertion)) {
    case VN2_FIRST_EQUAL_FOUND:
        *value = *found;
        return index;
    case VN2_FIRST_EQUAL_MISSING:
        *value = -1;
        return insertion;
    default:
        abort();
    }
}

int main(int argc, char **argv) {
    if (argc != 5) {
        fprintf(stderr, "usage: driver OPERATION N NEEDLES REPETITIONS\n");
        return 2;
    }
    position_query position = NULL;
    equal_query equal = NULL;
    if (strcmp(argv[1], "lower_bound") == 0) {
        position = vn2_call_lower_bound;
    } else if (strcmp(argv[1], "upper_bound") == 0) {
        position = vn2_call_upper_bound;
    } else if (strcmp(argv[1], "first_equal") == 0) {
        equal = vn2_call_first_equal;
    } else if (strcmp(argv[1], "library_lower_bound") == 0) {
        position = vn2_call_library_lower_bound;
    } else {
        fprintf(stderr, "unknown operation %s\n", argv[1]);
        return 2;
    }
    uint64_t n = strtoull(argv[2], NULL, 10);
    uint64_t repetitions = strtoull(argv[4], NULL, 10);
    if (repetitions == 0) {
        return 2;
    }
    uint32_t *needles = malloc(repetitions * sizeof(uint32_t));
    if (strcmp(argv[3], "random") == 0) {
        uint64_t state = 1;
        for (uint64_t r = 0; r < repetitions; r++) {
            state = state * 6364136223846793005ULL + 1442695040888963407ULL;
            needles[r] = (uint32_t)((state >> 33) % (n / 3 + 2));
        }
    } else {
        uint32_t needle = (uint32_t)strtoul(argv[3], NULL, 10);
        for (uint64_t r = 0; r < repetitions; r++) {
            needles[r] = needle;
        }
    }
    uint32_t *values = malloc((n == 0 ? 1 : n) * sizeof(uint32_t));
    for (uint64_t i = 0; i < n; i++) {
        values[i] = (uint32_t)(i / 3);
    }
    vn2_slice source = {values, n};

    calls = requested = 0;
    peak = live;
    uint64_t base = live;
    int64_t value = -1;
    uint64_t index = ask(position, equal, &source, needles[0], &value);
    uint64_t counted_calls = calls, counted_peak = peak - base, counted_bytes = requested;

    /* One loop for each kind of query, so that each query reads its pointer
     * once, as the Rust baseline reads its `black_box`ed one. */
    position_query volatile hidden_position = position;
    equal_query volatile hidden_equal = equal;
    uint64_t sum = 0;
    uint64_t start = now();
    if (position != NULL) {
        for (uint64_t r = 0; r < repetitions; r++) {
            uint64_t i = 0;
            if (hidden_position(&source, needles[r], &i) != 0) {
                abort();
            }
            sum += i;
        }
    } else {
        for (uint64_t r = 0; r < repetitions; r++) {
            uint64_t i = 0, insertion = 0;
            const uint32_t *found = NULL;
            if (hidden_equal(&source, needles[r], &i, &found, &insertion) ==
                VN2_FIRST_EQUAL_FOUND) {
                sum += i + (uint64_t)*found + 1;
            } else {
                sum += insertion;
            }
        }
    }
    uint64_t elapsed = now() - start;
    printf("%.3f,%llu,%llu,%llu,%llu,%lld,%llu\n", (double)elapsed / (double)repetitions,
           (unsigned long long)counted_calls, (unsigned long long)counted_peak,
           (unsigned long long)counted_bytes, (unsigned long long)index, (long long)value,
           (unsigned long long)sum);
    free(values);
    free(needles);
    return 0;
}
