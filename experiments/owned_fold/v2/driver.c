/* Times one fold of the compiled Villanelle v2 kernel (fold.rails).
 *
 * Usage: driver N FIRST SECOND ZERO_AT TARGETS REPETITIONS
 * The readings are N ones; the first is FIRST and the second SECOND where
 * those are not 0, and the reading at ZERO_AT is 0 where ZERO_AT < N.
 * TARGETS is a number, the target of every fold, or `random`, a sequence of
 * targets in 1..=N+1 drawn by the generator that fold.rs and measure.py use
 * too. The targets are made before the timer starts. The timer surrounds
 * REPETITIONS folds, each a call of the module's exported control through a
 * pointer the compiler cannot see through, as the Rust baseline calls its
 * fold. A separate call, outside the timer, counts the allocations of the
 * first fold: measure.py renames the module's malloc, realloc and free to
 * the counting functions below.
 * Prints: nanoseconds per fold, allocations, peak extra bytes, requested
 * bytes, the first fold's alternative (0 exhausted, 1 reached, 2 offline,
 * 3 overflow) and total, and the sum over all folds of 4 * total +
 * alternative, wrapping.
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

typedef int32_t (*fold_call)(const vn2_slice *, uint32_t, uint32_t *, uint32_t *, uint32_t *,
                             uint32_t *);

/* One fold through `call`: its alternative, and its total in `total`. */
static int32_t fold(fold_call call, const vn2_slice *weights, uint32_t target, uint32_t *total) {
    /* The callee writes the slot of the alternative it takes. */
    uint32_t outs[4];
    int32_t tag = call(weights, target, &outs[0], &outs[1], &outs[2], &outs[3]);
    if (tag < 0 || tag > 3) {
        abort();
    }
    *total = outs[tag];
    return tag;
}

int main(int argc, char **argv) {
    if (argc != 7) {
        fprintf(stderr, "usage: driver N FIRST SECOND ZERO_AT TARGETS REPETITIONS\n");
        return 2;
    }
    uint64_t n = strtoull(argv[1], NULL, 10);
    uint32_t first = (uint32_t)strtoul(argv[2], NULL, 10);
    uint32_t second = (uint32_t)strtoul(argv[3], NULL, 10);
    uint64_t zero_at = strtoull(argv[4], NULL, 10);
    uint64_t repetitions = strtoull(argv[6], NULL, 10);
    if (repetitions == 0) {
        return 2;
    }
    uint32_t *targets = malloc(repetitions * sizeof(uint32_t));
    if (strcmp(argv[5], "random") == 0) {
        uint64_t state = 1;
        for (uint64_t r = 0; r < repetitions; r++) {
            state = state * 6364136223846793005ULL + 1442695040888963407ULL;
            targets[r] = (uint32_t)((state >> 33) % (n + 1) + 1);
        }
    } else {
        uint32_t target = (uint32_t)strtoul(argv[5], NULL, 10);
        for (uint64_t r = 0; r < repetitions; r++) {
            targets[r] = target;
        }
    }
    uint32_t *readings = malloc((n == 0 ? 1 : n) * sizeof(uint32_t));
    for (uint64_t i = 0; i < n; i++) {
        readings[i] = 1;
    }
    if (n > 0 && first != 0) {
        readings[0] = first;
    }
    if (n > 1 && second != 0) {
        readings[1] = second;
    }
    if (zero_at < n) {
        readings[zero_at] = 0;
    }
    vn2_slice weights = {readings, n};
    fold_call volatile hidden = vn2_call_fold;

    calls = requested = 0;
    peak = live;
    uint64_t base = live;
    uint32_t first_total = 0;
    int32_t first_tag = fold(hidden, &weights, targets[0], &first_total);
    uint64_t counted_calls = calls, counted_peak = peak - base, counted_bytes = requested;

    uint64_t sum = 0;
    uint64_t start = clock_gettime_nsec_np(CLOCK_UPTIME_RAW);
    for (uint64_t r = 0; r < repetitions; r++) {
        uint32_t total = 0;
        int32_t tag = fold(hidden, &weights, targets[r], &total);
        sum += 4 * (uint64_t)total + (uint64_t)tag;
    }
    uint64_t elapsed = clock_gettime_nsec_np(CLOCK_UPTIME_RAW) - start;
    printf("%.3f,%llu,%llu,%llu,%d,%u,%llu\n", (double)elapsed / (double)repetitions,
           (unsigned long long)counted_calls, (unsigned long long)counted_peak,
           (unsigned long long)counted_bytes, first_tag, first_total, (unsigned long long)sum);
    free(readings);
    free(targets);
    return 0;
}
