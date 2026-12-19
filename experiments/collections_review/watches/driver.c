/* Time the same script with and without setup and final observation. */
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

struct request {
    uint64_t clients, tubes, fan;
    uint8_t shared;
    vn2_slice events;
    int full;
};

struct result {
    uint64_t elapsed, sum, allocations, high, bytes;
};

static uint64_t begin(void) {
    calls = requested = 0;
    peak = live;
    return now();
}

static void finish(struct result *out, uint64_t base, uint64_t start) {
    out->elapsed = now() - start;
    out->allocations = calls;
    out->high = peak - base;
    out->bytes = requested;
}

/* The split path must also consume the built state after a rejected step.
 * Keep allocation accounting active across the lifetime of the state but
 * report changes only inside the same interval as the timer. */
#define MEASURE(NAME, STATE)                                                               \
    static int NAME(const struct request *p, struct result *out) {                          \
        if (p->full) {                                                                     \
            uint64_t start = begin();                                                      \
            int tag = vn2_call_##NAME(p->clients, p->tubes, p->fan, p->shared,             \
                                       &p->events, &out->sum);                              \
            finish(out, 0, start);                                                         \
            return tag;                                                                    \
        }                                                                                  \
        STATE q;                                                                            \
        if (vn2_call_##NAME##_start(p->clients, p->tubes, p->fan, p->shared, &q)) {        \
            return 1;                                                                      \
        }                                                                                  \
        uint64_t digest = 0, base = live, start = begin();                                  \
        int tag = vn2_call_##NAME##_step(&q, &p->events, &digest);                         \
        finish(out, base, start);                                                          \
        int end = vn2_call_##NAME##_end(&q, digest, &out->sum);                            \
        return tag || end;                                                                 \
    }

MEASURE(scan, vn2_struct_line__state)
MEASURE(direct, vn2_struct_positions__state)
MEASURE(linked, vn2_struct_watch__state)

static uint64_t number(const char *s, uint64_t maximum) {
    char *end;
    uint64_t n = strtoull(s, &end, 10);
    if (*s < '0' || *s > '9' || *end || n > maximum) {
        exit(2);
    }
    return n;
}

int main(int argc, char **argv) {
    if (argc != 9) {
        fprintf(stderr, "usage: driver LAYOUT CLIENTS TUBES FAN SHARED PHASE FILE REPETITIONS\n");
        return 2;
    }
    int (*volatile run)(const struct request *, struct result *);
    if (strcmp(argv[1], "scan") == 0) {
        run = scan;
    } else if (strcmp(argv[1], "direct") == 0) {
        run = direct;
    } else if (strcmp(argv[1], "linked") == 0) {
        run = linked;
    } else {
        return 2;
    }
    struct request p = {
        .clients = number(argv[2], UINT32_MAX),
        .tubes = number(argv[3], UINT32_MAX),
        .fan = number(argv[4], UINT32_MAX),
        .shared = (uint8_t)number(argv[5], 1),
        .full = strcmp(argv[6], "full") == 0,
    };
    uint64_t repetitions = number(argv[8], UINT32_MAX);
    if (!repetitions || (!p.full && strcmp(argv[6], "cycle") != 0)) {
        return 2;
    }
    FILE *file = fopen(argv[7], "rb");
    if (!file) {
        return 2;
    }
    uint64_t n;
    uint32_t *words = read_words(file, &n);
    if (fclose(file) != 0 || !words) {
        free(words);
        return 2;
    }
    p.events = (vn2_slice){words, n};

    struct result first = {0};
    counting = 1;
    int invalid = run(&p, &first);
    counting = 0;
    if (live != 0 || blocks != 0) {
        fprintf(stderr, "waiting set was not released\n");
        free(words);
        return 1;
    }
    if (invalid) {
        fprintf(stderr, "invalid event\n");
        free(words);
        return 1;
    }
    uint64_t total = 0, elapsed = 0;
    for (uint64_t r = 0; r < repetitions; r++) {
        struct result out = {0};
        if (run(&p, &out) || out.sum != first.sum) {
            fprintf(stderr, "inconsistent result\n");
            free(words);
            return 1;
        }
        total += out.sum;
        elapsed += out.elapsed;
    }
    free(words);
    printf("%.3f,%llu,%llu,%llu,0,%llu,%llu\n", (double)elapsed / (double)repetitions,
           (unsigned long long)first.allocations, (unsigned long long)first.high,
           (unsigned long long)first.bytes, (unsigned long long)first.sum,
           (unsigned long long)total);
    return 0;
}
