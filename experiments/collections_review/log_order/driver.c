/* Allocation counters from ../tube_names/driver.c. */
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <time.h>

#include "module.h"

/* These wrappers run only in the separate counted binary. */
typedef union {
    max_align_t alignment;
    uint64_t size;
} Header;
static uint64_t live, peak, requested, calls;

static uint64_t copied, moved;
void observe_cpy(uint64_t n) { copied += n; }
void observe_move(uint64_t n) { moved += n; }

void *vn2_m_realloc(void *old, uint64_t n) {
    if (n > SIZE_MAX - sizeof(Header)) {
        abort();
    }
    Header *before = old ? (Header *)old - 1 : NULL;
    uint64_t gone = before ? before->size : 0;
    Header *p = realloc(before, sizeof(Header) + n);
    if (!p) {
        abort();
    }
    p->size = n;
    live = live - gone + n;
    if (live > peak) {
        peak = live;
    }
    requested += n;
    calls++;
    return p + 1;
}

void *vn2_m_malloc(uint64_t n) {
    return vn2_m_realloc(NULL, n);
}

void vn2_m_free(void *ptr) {
    if (ptr) {
        Header *p = (Header *)ptr - 1;
        live -= p->size;
        free(p);
    }
}

static uint64_t now(void) {
    struct timespec t;
    clock_gettime(CLOCK_MONOTONIC, &t);
    return (uint64_t)t.tv_sec * 1000000000 + (uint64_t)t.tv_nsec;
}

void prepare(uint32_t *, unsigned, unsigned, unsigned, const char *);
uint64_t attempts(void);
void finish(void);

int main(int argc, char **argv) {
    if (argc != 7)
        return 2;
    unsigned n = strtoul(argv[2], NULL, 10);
    unsigned stride = strtoul(argv[3], NULL, 10);
    unsigned order = strtoul(argv[4], NULL, 10);
    unsigned times = strtoul(argv[5], NULL, 10);
    uint32_t ids[4096];
    prepare(ids, n, stride, order, argv[6]);
    vn2_slice input = {ids, n};
    int32_t (*call)(const vn2_slice *, uint64_t *) =
        !strcmp(argv[1], "span") ? vn2_call_span :
        !strcmp(argv[1], "vector") ? vn2_call_vector :
        !strcmp(argv[1], "tree") ? vn2_call_tree : NULL;
    if (!call || !times)
        return 2;

    uint64_t first = 0, total = 0;
    if (call(&input, &first) != 0 || live)
        return 1;
    uint64_t allocations = calls, extra = peak, bytes = requested, count = attempts();
#ifdef COUNT_MOVEMENT
    fprintf(stderr, "%llu,%llu", (unsigned long long)copied, (unsigned long long)moved);
#endif
    uint64_t start = now();
    for (unsigned i = 0; i < times; i++) {
        uint64_t sum = 0;
        if (call(&input, &sum) != 0)
            return 1;
        total += sum;
    }
    uint64_t elapsed = now() - start;
    if (live || attempts() != count * ((uint64_t)times + 1))
        return 1;
    finish();
    printf("%.3f,%llu,%llu,%llu,%llu,%llu,%llu\n", (double)elapsed / times,
           (unsigned long long)allocations, (unsigned long long)extra, (unsigned long long)bytes,
           (unsigned long long)count, (unsigned long long)first, (unsigned long long)total);
}
