/* Time name lookups separately from the extra work of building an index. */
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <time.h>

#include "module.h"

enum { QUERIES = 2048, LIMIT = 4096, WIDTH = 201 };

/* These wrappers run only in the separate counted binary. */
typedef union {
    max_align_t alignment;
    uint64_t size;
} Header;
static uint64_t live, peak, requested, calls;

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

static vn2_string tube(unsigned i, int wide) {
    char buf[WIDTH];
    int len = wide ? snprintf(buf, WIDTH, "t%0199u", i)
                   : snprintf(buf, WIDTH, "t%0*u", (int)(5 + i % 5), i);
    if (len <= 0 || len >= WIDTH) {
        abort();
    }
    size_t cap = (size_t)len + 1;
    char *data = malloc(cap);
    if (!data) abort();
    memcpy(data, buf, cap);
    return (vn2_string){data, (uint64_t)len, cap};
}

typedef struct {
    vn2_slice names, order, queries;
    vn2_map index;
} Input;

static int32_t linear(const Input *in, uint64_t *sum) {
    return vn2_call_linear(&in->names, &in->order, &in->queries, sum);
}

static int32_t tree(const Input *in, uint64_t *sum) {
    return vn2_call_lookup(&in->index, &in->queries, sum);
}

static int32_t front(const Input *in, uint64_t *sum) {
    uint64_t s = *(const uint64_t *)in->order.data;
    const vn2_string *names = in->names.data;
    return vn2_call_front(&in->index, &names[s], s, &in->queries, sum);
}

static int32_t build(const Input *in, uint64_t *count) {
    vn2_map index;
    if (vn2_call_build(&in->names, &in->order, &index) != 0) {
        return 1;
    }
    return vn2_call_dispose(&index, count);
}

int main(int argc, char **argv) {
    if (argc != 5) {
        return 2;
    }
    int32_t (*volatile call)(const Input *, uint64_t *) = NULL;
    if (!strcmp(argv[1], "scan")) call = linear;
    if (!strcmp(argv[1], "tree")) call = tree;
    if (!strcmp(argv[1], "front")) call = front;
    if (!strcmp(argv[1], "build")) call = build;
    uint64_t n = strtoull(argv[2], NULL, 10);
    uint64_t mode = strtoull(argv[3], NULL, 10);
    uint64_t times = strtoull(argv[4], NULL, 10);
    if (!call || !n || n > LIMIT || n % 17 == 0 || mode > 2 || !times) {
        return 2;
    }

    static vn2_string names[LIMIT], queries[QUERIES];
    static uint64_t order[LIMIT];
    for (unsigned i = 0; i < n; i++) {
        names[i] = tube(i, mode == 2);
        order[i] = i * 17 % n;
    }
    uint64_t state = 1729;
    for (unsigned i = 0; i < QUERIES; i++) {
        state = state * 6364136223846793005ull + 1442695040888963407ull;
        unsigned word = (unsigned)(state >> 32);
        unsigned id = (word >> 2) % n + (word % 4 == 0 ? n : 0);
        if (mode == 1 && i % 16 != 0) id = 0;
        queries[i] = tube(id, mode == 2);
    }
    Input in = {{names, n}, {order, n}, {queries, QUERIES}, {0}};
    int indexed = call == tree || call == front;
    if (indexed && vn2_call_build(&in.names, &in.order, &in.index) != 0) {
        return 1;
    }
    uint64_t base = live, first = 0, total = 0;
    peak = live;
    calls = requested = 0;
    int32_t tag = call(&in, &first);
    if (live != base || tag != 0) {
        return 1;
    }
    uint64_t allocations = calls, extra = peak - base, bytes = requested;
    uint64_t start = now();
    for (uint64_t i = 0; i < times; i++) {
        uint64_t sum = 0;
        tag |= call(&in, &sum);
        total += sum;
    }
    uint64_t elapsed = now() - start;
    if (indexed) {
        uint64_t size = 0;
        if (vn2_call_dispose(&in.index, &size) != 0 || size != n) {
            return 1;
        }
    }
    if (live != 0 || tag != 0) {
        return 1;
    }
    for (unsigned i = 0; i < n; i++) free((void *)names[i].data);
    for (unsigned i = 0; i < QUERIES; i++) free((void *)queries[i].data);
    printf("%.3f,%llu,%llu,%llu,%d,%llu,%llu\n", (double)elapsed / (double)times,
           (unsigned long long)allocations, (unsigned long long)extra, (unsigned long long)bytes,
           tag, (unsigned long long)first, (unsigned long long)total);
}
