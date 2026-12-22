/* Times consuming partitions of the compiled Villanelle v2 kernel
 * (partition.rails).
 *
 * Usage: driver OPERATION N STOP VALUES REPETITIONS
 * OPERATION is `partition` (the source consumed by `take`), `indexed` (read
 * by index) or `bulk` (read by index, the rest after a stop taken by
 * `split_off`). An input holds N values: 1..=N in order where VALUES is
 * `ascending`, or values in 1..=N drawn by the generator that partition.rs
 * and measure.py use too where it is `random`; the value at STOP is 0 where
 * STOP < N. The limit is N / 2 + 1. REPETITIONS inputs are made before the
 * timer starts (equal ones where VALUES is `ascending`, each drawn anew where
 * it is `random`). The timer surrounds REPETITIONS partitions, each a call of
 * the module's exported control through a pointer the compiler cannot see
 * through, consuming one input and keeping its results, as the Rust baseline
 * calls its partition; the results are read and freed after the timer. A
 * separate partition, outside the timer, counts the allocations of one call:
 * the counted binary renames the module's malloc, realloc and free to the
 * counting functions below, which keep the requested size of every live
 * block, as the counting allocator of the Rust baseline does.
 * Prints: nanoseconds per partition, allocations, peak extra requested bytes
 * and requested bytes of the counted call, the first partition's
 * alternative (0 split, 1 stopped), the lengths of its left, right and
 * remaining values and its current value, and the sum over all partitions of
 * their digests (see `digest`), wrapping.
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

typedef int32_t (*partition_call)(const vn2_vec *, uint32_t, vn2_vec *, vn2_vec *, vn2_vec *,
                                  vn2_vec *, uint32_t *, vn2_vec *);

/* The outputs of one partition: `tag` says which slots were written. */
typedef struct {
    int32_t tag;
    vn2_vec split_left, split_right, left, right, remaining;
    uint32_t current;
} result;

/* One partition through `call`: the callee writes the slots of the
 * alternative it takes. */
static void partition(partition_call call, const vn2_vec *source, uint32_t limit, result *out) {
    out->tag = call(source, limit, &out->split_left, &out->split_right, &out->left, &out->right,
                    &out->current, &out->remaining);
}

/* After the timer: the slots of a split moved to those of a stop. */
static void normalize(result *out) {
    if (out->tag == 0) {
        out->left = out->split_left;
        out->right = out->split_right;
        out->remaining = (vn2_vec){NULL, 0, 0};
        out->current = 0;
    } else if (out->tag != 1) {
        abort();
    }
}

static uint64_t hash(const vn2_vec *v) {
    const uint32_t *values = v->data;
    uint64_t h = 14695981039346656037ULL;
    for (uint64_t i = 0; i < v->len; i++) {
        h = (h ^ values[i]) * 1099511628211ULL;
    }
    return h;
}

/* tag + 3 h(left) + 5 h(right) + 7 current + 11 h(remaining), wrapping. */
static uint64_t digest(const result *r) {
    return (uint64_t)r->tag + 3 * hash(&r->left) + 5 * hash(&r->right) +
           7 * (uint64_t)r->current + 11 * hash(&r->remaining);
}

static void release(vn2_vec *v) {
    free(vn2_vec_storage(v, sizeof(uint32_t)));
}

/* One input: N values, made by `allocate`. */
static vn2_vec input(uint64_t n, uint64_t stop, int random, uint64_t *state,
                     void *(*allocate)(uint64_t)) {
    if (n == 0) {
        return (vn2_vec){NULL, 0, 0};
    }
    uint32_t *values = allocate(n * sizeof(uint32_t));
    for (uint64_t i = 0; i < n; i++) {
        if (random) {
            *state = *state * 6364136223846793005ULL + 1442695040888963407ULL;
            values[i] = (uint32_t)((*state >> 33) % n + 1);
        } else {
            values[i] = (uint32_t)(i + 1);
        }
    }
    if (stop < n) {
        values[stop] = 0;
    }
    return (vn2_vec){values, n, n};
}

static void *plain(uint64_t n) {
    return malloc(n);
}

int main(int argc, char **argv) {
    if (argc != 6) {
        fprintf(stderr, "usage: driver OPERATION N STOP VALUES REPETITIONS\n");
        return 2;
    }
    partition_call chosen;
    if (strcmp(argv[1], "partition") == 0) {
        chosen = vn2_call_partition;
    } else if (strcmp(argv[1], "indexed") == 0) {
        chosen = vn2_call_partition_indexed;
    } else if (strcmp(argv[1], "bulk") == 0) {
        chosen = vn2_call_partition_bulk;
    } else {
        return 2;
    }
    uint64_t n = strtoull(argv[2], NULL, 10);
    uint64_t stop = strtoull(argv[3], NULL, 10);
    int random = strcmp(argv[4], "random") == 0;
    if (!random && strcmp(argv[4], "ascending") != 0) {
        return 2;
    }
    uint64_t repetitions = strtoull(argv[5], NULL, 10);
    if (repetitions == 0) {
        return 2;
    }
    uint32_t limit = (uint32_t)(n / 2 + 1);
    partition_call volatile hidden = chosen;

    /* The counted call, on an input of its own drawn as the first. */
    uint64_t state = 1;
    counting = 1;
    vn2_vec counted_input = input(n, stop, random, &state, vn2_m_malloc);
    calls = requested = 0;
    peak = live;
    uint64_t base = live;
    result counted;
    partition(hidden, &counted_input, limit, &counted);
    counting = 0;
    normalize(&counted);
    uint64_t counted_calls = calls, counted_peak = peak - base, counted_bytes = requested;

    state = 1;
    vn2_vec *inputs = malloc(repetitions * sizeof(vn2_vec));
    result *results = malloc(repetitions * sizeof(result));
    /* Its pages are touched before the timer, as the baseline's are. */
    memset(results, 0xff, repetitions * sizeof(result));
    for (uint64_t r = 0; r < repetitions; r++) {
        inputs[r] = input(n, stop, random, &state, plain);
    }
    uint64_t start = nanoseconds();
    for (uint64_t r = 0; r < repetitions; r++) {
        partition(hidden, &inputs[r], limit, &results[r]);
    }
    uint64_t elapsed = nanoseconds() - start;
    for (uint64_t r = 0; r < repetitions; r++) {
        normalize(&results[r]);
    }

    const result *first = &results[0];
    if (counted.tag != first->tag || digest(&counted) != digest(first)) {
        fprintf(stderr, "the counted partition differs from the first timed one\n");
        return 1;
    }
    printf("%.3f,%llu,%llu,%llu,%d,%llu,%llu,%llu,%u,", (double)elapsed / (double)repetitions,
           (unsigned long long)counted_calls, (unsigned long long)counted_peak,
           (unsigned long long)counted_bytes, first->tag, (unsigned long long)first->left.len,
           (unsigned long long)first->right.len, (unsigned long long)first->remaining.len,
           first->current);
    uint64_t sum = 0;
    for (uint64_t r = 0; r < repetitions; r++) {
        sum += digest(&results[r]);
        release(&results[r].left);
        release(&results[r].right);
        release(&results[r].remaining);
    }
    printf("%llu\n", (unsigned long long)sum);
    free(inputs);
    free(results);
    return 0;
}
