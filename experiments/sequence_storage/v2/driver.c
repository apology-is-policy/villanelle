/* Times consuming rotations of the compiled Villanelle v2 kernel
 * (rotate.rails).
 *
 * Usage: driver OPERATION N REPETITIONS
 * OPERATION is `rotate` (split and join by `take`), `indexed` (by index) or
 * `bulk` (by `split_off` and `append`).
 * An input holds the N values 0..N; it is split before N / 3 and the suffix
 * joined with the prefix. REPETITIONS equal inputs are made before the timer
 * starts. The timer surrounds REPETITIONS rotations, each a call of the
 * module's exported control through a pointer the compiler cannot see
 * through, consuming one input and keeping its result, as the Rust baseline
 * calls its rotation; the results are read and freed after the timer. A
 * separate rotation, outside the timer, counts the allocations of one call:
 * the counted binary renames the module's malloc, realloc and free to the
 * counting functions below, which keep the requested size of every live
 * block, as the counting allocator of the Rust baseline does.
 * Prints: nanoseconds per rotation, allocations, peak extra requested bytes
 * and requested bytes of the counted call, the alternative (0 rotated) and
 * length of the first result, its digest and the sum of the digests of all
 * results (see `digest`), wrapping.
 */
#include "host.h"

#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>

#include "module.h"

static uint64_t calls, requested, live, peak;
/* Whether the counted call is running: the counting functions keep account
 * only then, and pass every request through otherwise. */
static int counting;

/* The requested size of each live block of the counted call. */
enum { BLOCKS = 4096 };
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

typedef int32_t (*rotate_call)(const vn2_vec *, uint64_t, vn2_vec *, vn2_vec *);

/* The outputs of one rotation: `tag` says which slot was written. */
typedef struct {
    int32_t tag;
    vn2_vec rotated, original;
} result;

/* FNV-1a over the values in order. */
static uint64_t digest(const vn2_vec *v) {
    const uint32_t *values = v->data;
    uint64_t h = 14695981039346656037ULL;
    for (uint64_t i = 0; i < v->len; i++) {
        h = (h ^ values[i]) * 1099511628211ULL;
    }
    return h;
}

static vn2_vec input(uint64_t n, void *(*allocate)(uint64_t)) {
    if (n == 0) {
        return (vn2_vec){NULL, 0, 0};
    }
    uint32_t *values = allocate(n * sizeof(uint32_t));
    for (uint64_t i = 0; i < n; i++) {
        values[i] = (uint32_t)i;
    }
    return (vn2_vec){values, n, n};
}

static void *plain(uint64_t n) {
    return malloc(n);
}

int main(int argc, char **argv) {
    if (argc != 4) {
        fprintf(stderr, "usage: driver OPERATION N REPETITIONS\n");
        return 2;
    }
    rotate_call chosen;
    if (strcmp(argv[1], "rotate") == 0) {
        chosen = vn2_call_rotate;
    } else if (strcmp(argv[1], "indexed") == 0) {
        chosen = vn2_call_rotate_indexed;
    } else if (strcmp(argv[1], "bulk") == 0) {
        chosen = vn2_call_rotate_bulk;
    } else {
        return 2;
    }
    uint64_t n = strtoull(argv[2], NULL, 10);
    uint64_t repetitions = strtoull(argv[3], NULL, 10);
    if (repetitions == 0) {
        return 2;
    }
    uint64_t at = n / 3;
    rotate_call volatile hidden = chosen;

    counting = 1;
    vn2_vec counted_input = input(n, vn2_m_malloc);
    calls = requested = 0;
    peak = live;
    uint64_t base = live;
    result counted;
    counted.tag = hidden(&counted_input, at, &counted.rotated, &counted.original);
    counting = 0;
    uint64_t counted_calls = calls, counted_peak = peak - base, counted_bytes = requested;

    vn2_vec *inputs = malloc(repetitions * sizeof(vn2_vec));
    result *results = malloc(repetitions * sizeof(result));
    /* Its pages are touched before the timer, as the baseline's are. */
    memset(results, 0xff, repetitions * sizeof(result));
    for (uint64_t r = 0; r < repetitions; r++) {
        inputs[r] = input(n, plain);
    }
    uint64_t start = nanoseconds();
    for (uint64_t r = 0; r < repetitions; r++) {
        results[r].tag = hidden(&inputs[r], at, &results[r].rotated, &results[r].original);
    }
    uint64_t elapsed = nanoseconds() - start;

    uint64_t sum = 0;
    for (uint64_t r = 0; r < repetitions; r++) {
        if (results[r].tag != 0) {
            abort();
        }
        sum += digest(&results[r].rotated);
    }
    const result *first = &results[0];
    if (counted.tag != 0 || digest(&counted.rotated) != digest(&first->rotated)) {
        fprintf(stderr, "the counted rotation differs from the first timed one\n");
        return 1;
    }
    printf("%.3f,%llu,%llu,%llu,%d,%llu,%llu,%llu\n", (double)elapsed / (double)repetitions,
           (unsigned long long)counted_calls, (unsigned long long)counted_peak,
           (unsigned long long)counted_bytes, first->tag,
           (unsigned long long)first->rotated.len, (unsigned long long)digest(&first->rotated),
           (unsigned long long)sum);
    for (uint64_t r = 0; r < repetitions; r++) {
        free(vn2_vec_storage(&results[r].rotated, sizeof(uint32_t)));
    }
    free(inputs);
    free(results);
    return 0;
}
