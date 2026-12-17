/* Times stable sorts of the compiled Villanelle v2 kernel (sort.rails).
 *
 * Usage: driver INPUT N REPETITIONS
 * An input holds N records {key, identity}; the identity is the record's
 * index, and the key is (index * 37 + 11) % 31 where INPUT is `mixed`, index
 * / 3 for `sorted`, (N - 1 - index) / 3 for `reverse`, 1 for `equal`, and a
 * value in 0..N drawn by the generator that sort.rs and measure.py use too
 * for `random`. REPETITIONS inputs are made before the timer starts (equal
 * ones, or each drawn anew where INPUT is `random`). The timer surrounds
 * REPETITIONS sorts, each a call of the module's exported control through a
 * pointer the compiler cannot see through, consuming one input and keeping
 * its result, as the Rust baseline calls its sort; the results are read and
 * freed after the timer. A separate sort, outside the timer, counts the
 * allocations of one call: the counted binary renames the module's malloc,
 * realloc and free to the counting functions below, which keep the requested
 * size of every live block, as the counting allocator of the Rust baseline
 * does.
 * Prints: nanoseconds per sort, allocations, peak extra requested bytes and
 * requested bytes of the counted call, the length of the first result, the
 * digest of the first result and the sum of the digests of all results (see
 * `digest`), wrapping.
 */
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <time.h>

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

typedef struct {
    uint32_t key, identity;
} record;

typedef int32_t (*sort_call)(const vn2_vec *, vn2_vec *);

/* FNV-1a over the keys and identities in order. */
static uint64_t digest(const vn2_vec *v) {
    const record *values = v->data;
    uint64_t h = 14695981039346656037ULL;
    for (uint64_t i = 0; i < v->len; i++) {
        h = (h ^ values[i].key) * 1099511628211ULL;
        h = (h ^ values[i].identity) * 1099511628211ULL;
    }
    return h;
}

enum pattern { MIXED, SORTED, REVERSE, EQUAL, RANDOM };

static vn2_vec input(uint64_t n, enum pattern pattern, uint64_t *state,
                     void *(*allocate)(uint64_t)) {
    if (n == 0) {
        return (vn2_vec){NULL, 0, 0};
    }
    record *values = allocate(n * sizeof(record));
    for (uint64_t i = 0; i < n; i++) {
        uint32_t key;
        switch (pattern) {
        case MIXED:
            key = (uint32_t)((i * 37 + 11) % 31);
            break;
        case SORTED:
            key = (uint32_t)(i / 3);
            break;
        case REVERSE:
            key = (uint32_t)((n - 1 - i) / 3);
            break;
        case EQUAL:
            key = 1;
            break;
        default:
            *state = *state * 6364136223846793005ULL + 1442695040888963407ULL;
            key = (uint32_t)((*state >> 33) % n);
            break;
        }
        values[i] = (record){key, (uint32_t)i};
    }
    return (vn2_vec){values, n, n};
}

static void *plain(uint64_t n) {
    return malloc(n);
}

int main(int argc, char **argv) {
    if (argc != 4) {
        fprintf(stderr, "usage: driver INPUT N REPETITIONS\n");
        return 2;
    }
    static const char *names[] = {"mixed", "sorted", "reverse", "equal", "random"};
    int pattern = -1;
    for (int p = 0; p < 5; p++) {
        if (strcmp(argv[1], names[p]) == 0) {
            pattern = p;
        }
    }
    if (pattern < 0) {
        return 2;
    }
    uint64_t n = strtoull(argv[2], NULL, 10);
    uint64_t repetitions = strtoull(argv[3], NULL, 10);
    if (repetitions == 0) {
        return 2;
    }
    sort_call volatile hidden = vn2_call_sort;

    /* The counted call, on an input of its own drawn as the first. */
    uint64_t state = 1;
    counting = 1;
    vn2_vec counted_input = input(n, (enum pattern)pattern, &state, vn2_m_malloc);
    calls = requested = 0;
    peak = live;
    uint64_t base = live;
    vn2_vec counted;
    if (hidden(&counted_input, &counted) != 0) {
        abort();
    }
    counting = 0;
    uint64_t counted_calls = calls, counted_peak = peak - base, counted_bytes = requested;

    state = 1;
    vn2_vec *inputs = malloc(repetitions * sizeof(vn2_vec));
    vn2_vec *results = malloc(repetitions * sizeof(vn2_vec));
    int32_t *tags = malloc(repetitions * sizeof(int32_t));
    for (uint64_t r = 0; r < repetitions; r++) {
        inputs[r] = input(n, (enum pattern)pattern, &state, plain);
    }
    uint64_t start = clock_gettime_nsec_np(CLOCK_UPTIME_RAW);
    for (uint64_t r = 0; r < repetitions; r++) {
        tags[r] = hidden(&inputs[r], &results[r]);
    }
    uint64_t elapsed = clock_gettime_nsec_np(CLOCK_UPTIME_RAW) - start;

    uint64_t sum = 0;
    for (uint64_t r = 0; r < repetitions; r++) {
        if (tags[r] != 0) {
            abort();
        }
        sum += digest(&results[r]);
    }
    uint64_t first = digest(&results[0]);
    if (digest(&counted) != first || counted.len != results[0].len) {
        fprintf(stderr, "the counted sort differs from the first timed one\n");
        return 1;
    }
    printf("%.3f,%llu,%llu,%llu,%llu,%llu,%llu\n", (double)elapsed / (double)repetitions,
           (unsigned long long)counted_calls, (unsigned long long)counted_peak,
           (unsigned long long)counted_bytes, (unsigned long long)results[0].len,
           (unsigned long long)first, (unsigned long long)sum);
    for (uint64_t r = 0; r < repetitions; r++) {
        free(vn2_vec_storage(&results[r], sizeof(record)));
    }
    free(inputs);
    free(results);
    free(tags);
    return 0;
}
