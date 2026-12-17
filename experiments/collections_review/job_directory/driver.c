/* Live job directory, using the driver and allocation accounting of job_queue.
 * Usage: driver LAYOUT PROBES STEADY REPETITIONS
 * The record owns a four-byte body. Every replacement reuses the oldest slot.
 */
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <time.h>

#include "module.h"

enum { CHURN = 16384 };

static uint64_t calls, requested, live, peak;
static int counting;

enum { BLOCKS = 1 << 16 };
static void *block_at[BLOCKS];
static uint64_t block_size[BLOCKS];
static size_t blocks;

static size_t index_of(void *p) {
    for (size_t i = 0; i < blocks; i++) {
        if (block_at[i] == p) {
            return i;
        }
    }
    abort();
}

static void forget(size_t i) {
    live -= block_size[i];
    blocks -= 1;
    if (i != blocks) {
        block_at[i] = block_at[blocks];
        block_size[i] = block_size[blocks];
    }
}

static void allocated(void *p, uint64_t n) {
    if (p == NULL) {
        return;
    }
    if (blocks == BLOCKS) {
        abort();
    }
    calls += 1;
    requested += n;
    live += n;
    block_at[blocks] = p;
    block_size[blocks] = n;
    blocks += 1;
    if (live > peak) {
        peak = live;
    }
}

void *vn2_m_malloc(uint64_t n) {
    void *p = malloc(n);
    if (counting) {
        allocated(p, n);
    }
    return p;
}

void *vn2_m_realloc(void *old, uint64_t n) {
    /* A successful resize ends the lifetime of the old pointer. */
    size_t i = counting && old != NULL ? index_of(old) : blocks;
    void *p = realloc(old, n);
    if (counting && p != NULL) {
        if (i != blocks) {
            forget(i);
        }
        allocated(p, n);
    }
    return p;
}

void vn2_m_free(void *p) {
    if (counting && p != NULL) {
        forget(index_of(p));
    }
    free(p);
}

typedef int32_t (*churn_call)(const vn2_slice *, uint64_t, uint64_t, uint64_t *);

static uint64_t now(void) {
    struct timespec t;
    clock_gettime(CLOCK_MONOTONIC, &t);
    return (uint64_t)t.tv_sec * 1000000000ull + (uint64_t)t.tv_nsec;
}

int main(int argc, char **argv) {
    if (argc != 5) {
        fprintf(stderr, "usage: driver LAYOUT PROBES STEADY REPETITIONS\n");
        return 2;
    }
    churn_call volatile hidden;
    if (strcmp(argv[1], "inline") == 0) {
        hidden = vn2_call_inline_rows;
    } else if (strcmp(argv[1], "indexed") == 0) {
        hidden = vn2_call_indexed_rows;
    } else if (strcmp(argv[1], "boxed") == 0) {
        hidden = vn2_call_boxed_rows;
    } else {
        return 2;
    }
    uint64_t probes = strtoull(argv[2], NULL, 10);
    uint64_t steady = strtoull(argv[3], NULL, 10);
    uint64_t repetitions = strtoull(argv[4], NULL, 10);
    if (steady == 0 || steady > 8192 || repetitions == 0) {
        return 2;
    }
    uint64_t n = steady + CHURN;
    uint32_t *pris = malloc(n * sizeof(uint32_t));
    uint64_t state = 1729;
    for (uint64_t i = 0; i < n; i++) {
        state = state * 6364136223846793005ull + 1442695040888963407ull;
        pris[i] = (uint32_t)(state >> 32);
    }
    vn2_slice slice = {pris, n};

    counting = 1;
    calls = requested = 0;
    peak = live;
    uint64_t base = live;
    uint64_t counted_sum = 0;
    int32_t counted_tag = hidden(&slice, steady, probes, &counted_sum);
    counting = 0;
    if (live != base || blocks != 0) {
        fprintf(stderr, "job storage was not released\n");
        return 1;
    }
    uint64_t counted_calls = calls, counted_peak = peak - base, counted_bytes = requested;

    uint64_t total = 0;
    int32_t tag = 0;
    uint64_t start = now();
    for (uint64_t r = 0; r < repetitions; r++) {
        uint64_t sum = 0;
        tag |= hidden(&slice, steady, probes, &sum);
        total += sum;
    }
    uint64_t elapsed = now() - start;
    if (tag != 0 || counted_tag != 0) {
        fprintf(stderr, "a call ended broken\n");
        return 1;
    }
    printf("%.3f,%llu,%llu,%llu,%d,%llu,%llu\n", (double)elapsed / (double)repetitions,
           (unsigned long long)counted_calls, (unsigned long long)counted_peak,
           (unsigned long long)counted_bytes, counted_tag, (unsigned long long)counted_sum,
           (unsigned long long)total);
    free(pris);
    return 0;
}
