/* Time the same script with and without setup and final observation. */
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <time.h>

#include "module.h"

static uint64_t calls, requested, live, peak;
static int counting;

enum { BLOCKS = 1 << 18 };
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
    uint64_t clients, active;
    uint8_t layout, mode;
    vn2_slice events;
    int full;
};

struct result {
    uint64_t elapsed, digest, remaining, allocations, high, bytes;
};

static struct result *current;
static uint64_t baseline, started;
static unsigned markers;

static void start(void) {
    calls = requested = 0;
    baseline = peak = live;
    started = now();
}

static void stop(void) {
    current->elapsed = now() - started;
    current->allocations = calls;
    current->high = peak - baseline;
    current->bytes = requested;
}

int32_t vn2_ext_request_meter(uint8_t phase) {
    if (phase != markers || phase > 1) {
        abort();
    }
    markers++;
    if (phase == 0) {
        start();
    } else {
        stop();
    }
    return 0;
}

/* No competing tasks or cancellation in this study. */
uint8_t vn2_should_cancel_root(uint64_t turn) {
    (void)turn;
    return 0;
}

uint64_t vn2_pick_turn(uint64_t ready_count) {
    if (ready_count != 1) {
        abort();
    }
    return 0;
}

static int run(const struct request *p, struct result *out) {
    current = out;
    markers = 0;
    if (p->full) {
        start();
    }
    int32_t tag = vn2_call_run_table(p->layout, p->clients, p->active, p->mode,
                                     &p->events, !p->full, &out->digest, &out->remaining);
    if (p->full) {
        stop();
    }
    if (tag < 0 || tag > 1 || (markers != (p->full ? 0u : 2u) && !(tag && !markers))) {
        abort();
    }
    current = NULL;
    return tag;
}

static uint64_t number(const char *s, uint64_t maximum) {
    char *end;
    uint64_t n = strtoull(s, &end, 10);
    if (*s < '0' || *s > '9' || *end || n > maximum) {
        exit(2);
    }
    return n;
}

int main(int argc, char **argv) {
    if (argc != 8) {
        fprintf(stderr, "usage: driver LAYOUT CLIENTS ACTIVE MODE PHASE FILE REPETITIONS\n");
        return 2;
    }
    struct request p = {
        .clients = number(argv[2], UINT32_MAX),
        .active = number(argv[3], UINT32_MAX),
        .mode = (uint8_t)number(argv[4], UINT8_MAX),
        .full = strcmp(argv[5], "full") == 0,
    };
    if (strcmp(argv[1], "direct") == 0) {
        p.layout = 0;
    } else if (strcmp(argv[1], "boxed") == 0) {
        p.layout = 1;
    } else if (strcmp(argv[1], "packed") == 0) {
        p.layout = 2;
    } else {
        return 2;
    }
    uint64_t repetitions = number(argv[7], UINT32_MAX);
    if (!repetitions || (!p.full && strcmp(argv[5], "cycle") != 0)) {
        return 2;
    }
    FILE *file = fopen(argv[6], "rb");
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
        fprintf(stderr, "request table was not released\n");
        free(words);
        return 1;
    }
    if (invalid) {
        fprintf(stderr, "invalid event\n");
        free(words);
        return 1;
    }
    uint64_t total = 0, final = 0, elapsed = 0;
    for (uint64_t r = 0; r < repetitions; r++) {
        struct result out = {0};
        if (run(&p, &out) || out.digest != first.digest || out.remaining != first.remaining) {
            fprintf(stderr, "inconsistent result\n");
            free(words);
            return 1;
        }
        total += out.digest;
        final += out.remaining;
        elapsed += out.elapsed;
    }
    free(words);
    printf("%.3f,%llu,%llu,%llu,0,%llu,%llu,%llu,%llu\n", (double)elapsed / (double)repetitions,
           (unsigned long long)first.allocations, (unsigned long long)first.high,
           (unsigned long long)first.bytes, (unsigned long long)first.digest,
           (unsigned long long)first.remaining, (unsigned long long)total,
           (unsigned long long)final);
    return 0;
}
