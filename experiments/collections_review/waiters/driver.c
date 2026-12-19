/* Time one tube on a prepared sequence of registrations, departures and takes. */
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <time.h>

#include "module.h"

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

typedef int32_t (*line_call)(const vn2_slice *, uint64_t, uint64_t *);

static uint64_t now(void) {
    struct timespec t;
    clock_gettime(CLOCK_MONOTONIC, &t);
    return (uint64_t)t.tv_sec * 1000000000ull + (uint64_t)t.tv_nsec;
}

/* The same little-endian event file goes to both implementations.
 * Decode and allocate it before measurement. */
static uint32_t *read_words(FILE *file, uint64_t *n) {
    if (fseek(file, 0, SEEK_END) != 0) {
        return NULL;
    }
    long size = ftell(file);
    if (size < 0 || size % 4 != 0 || fseek(file, 0, SEEK_SET) != 0) {
        return NULL;
    }
    *n = (uint64_t)size / 4;
    uint32_t *words = malloc(size ? (size_t)size : sizeof(uint32_t));
    if (!words) {
        return NULL;
    }
    for (uint64_t i = 0; i < *n; i++) {
        unsigned char b[4];
        if (fread(b, 1, 4, file) != 4) {
            free(words);
            return NULL;
        }
        words[i] = (uint32_t)b[0] | (uint32_t)b[1] << 8 |
                   (uint32_t)b[2] << 16 | (uint32_t)b[3] << 24;
    }
    return words;
}

int main(int argc, char **argv) {
    if (argc != 5) {
        fprintf(stderr, "usage: driver LAYOUT LIMIT FILE REPETITIONS\n");
        return 2;
    }
    line_call volatile hidden;
    if (strcmp(argv[1], "scan") == 0) {
        hidden = vn2_call_scan;
    } else if (strcmp(argv[1], "direct") == 0) {
        hidden = vn2_call_direct;
    } else if (strcmp(argv[1], "ordered") == 0) {
        hidden = vn2_call_ordered;
    } else {
        return 2;
    }
    char *end;
    uint64_t limit = strtoull(argv[2], &end, 10);
    if (!argv[2][0] || *end || limit > 2147483648ull) {
        return 2;
    }
    uint64_t repetitions = strtoull(argv[4], &end, 10);
    if (!repetitions || *end || repetitions > UINT32_MAX) {
        return 2;
    }
    FILE *file = fopen(argv[3], "rb");
    if (!file) {
        return 2;
    }
    uint64_t n;
    uint32_t *words = read_words(file, &n);
    if (fclose(file) != 0 || !words) {
        free(words);
        return 2;
    }
    vn2_slice slice = {words, n};

    counting = 1;
    calls = requested = 0;
    peak = live;
    uint64_t base = live;
    uint64_t counted_sum = 0;
    int32_t counted_tag = hidden(&slice, limit, &counted_sum);
    counting = 0;
    if (live != base || blocks != 0) {
        fprintf(stderr, "waiting set was not released\n");
        free(words);
        return 1;
    }
    uint64_t counted_calls = calls, counted_peak = peak - base, counted_bytes = requested;

    uint64_t total = 0;
    int32_t tag = 0;
    uint64_t start = now();
    for (uint64_t r = 0; r < repetitions; r++) {
        uint64_t sum = 0;
        tag |= hidden(&slice, limit, &sum);
        total += sum;
    }
    uint64_t elapsed = now() - start;
    free(words);
    if (tag != 0 || counted_tag != 0) {
        fprintf(stderr, "invalid event\n");
        return 1;
    }
    printf("%.3f,%llu,%llu,%llu,%d,%llu,%llu\n", (double)elapsed / (double)repetitions,
           (unsigned long long)counted_calls, (unsigned long long)counted_peak,
           (unsigned long long)counted_bytes, counted_tag, (unsigned long long)counted_sum,
           (unsigned long long)total);
    return 0;
}
