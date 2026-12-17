/* Times the four workloads of the compiled Villanelle v2 kernel maps_u32.rails,
 * as driver.c times those of maps.rails, over u32 keys held in the entry.
 *
 * Usage: driver OPERATION N REPETITIONS
 * The keys are those of maps_u32.rs: i times 2654435769, wrapping, for i
 * below N, shuffled by the generator of driver.c, each with its index in
 * that order as its value. The probes of `lookup` are the even keys as they
 * are and, in place of the odd ones, (N + i) times 2654435769, which no key
 * is. `scan` adds the keys, wrapping, as its third field; `insert`'s third
 * field is the digest of the map, FNV-1a over the four bytes of each key,
 * least first, and then its value. The rest is as in driver.c.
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

/* An entry of the module's map u32 ⇀ u32, which the host reads and drops by
 * the accessor functions of its type. */
typedef vn2_map_u32_u32_entry entry;

typedef int32_t (*insert_call)(const vn2_slice *, vn2_map *);
typedef int32_t (*lookup_call)(const vn2_map *, const vn2_slice *, uint64_t *, uint32_t *);
typedef int32_t (*scan_call)(const vn2_map *, uint64_t *, uint32_t *, uint64_t *);
typedef int32_t (*drain_call)(const vn2_map *, uint64_t *, uint32_t *);

/* What one call gives back. */
typedef struct {
    int32_t tag;
    uint64_t count, total, third;
} answer;

static const uint64_t PRIME = 1099511628211ULL;

/* FNV-1a over the bytes of each key and then its value, in order. */
static uint64_t map_digest(const vn2_map *map) {
    uint64_t h = 14695981039346656037ULL;
    for (uint64_t i = 0; i < map->len; i++) {
        const entry *e = vn2_map_u32_u32_entry_at(map, i);
        for (int b = 0; b < 4; b++) {
            h = (h ^ (uint8_t)(e->key >> (8 * b))) * PRIME;
        }
        h = (h ^ e->value) * PRIME;
    }
    return h;
}

static uint64_t total_of(const vn2_map *map) {
    uint64_t total = 0;
    for (uint64_t i = 0; i < map->len; i++) {
        total += vn2_map_u32_u32_entry_at(map, i)->value;
    }
    return total;
}

/* count * PRIME + total * 31 + third, wrapping: one number for a call. */
static uint64_t digest_of(const answer *a) {
    return (uint64_t)a->tag + a->count * PRIME + a->total * 31 + a->third;
}

static void release_map(vn2_map *map) { vn2_map_u32_u32_drop(map); }

static const uint32_t SPREAD = 2654435769u;

/* The keys of maps_u32.rs, in its shuffled order. */
static vn2_vec make_keys(uint64_t n) {
    uint32_t *keys = malloc((n == 0 ? 1 : n) * sizeof(uint32_t));
    for (uint64_t i = 0; i < n; i++) {
        keys[i] = (uint32_t)i * SPREAD;
    }
    uint32_t seed = 1729;
    for (uint64_t i = n; i-- > 1;) {
        seed = seed * 1664525u + 1013904223u;
        uint64_t j = seed % (i + 1);
        uint32_t swap = keys[i];
        keys[i] = keys[j];
        keys[j] = swap;
    }
    return (vn2_vec){keys, n, n};
}

/* The probes: the even keys as they are, and keys that are not there for the
 * odd ones. */
static vn2_vec make_probes(const vn2_vec *keys) {
    const uint32_t *k = keys->data;
    uint32_t *probes = malloc((keys->len == 0 ? 1 : keys->len) * sizeof(uint32_t));
    for (uint64_t i = 0; i < keys->len; i++) {
        probes[i] = i % 2 == 0 ? k[i] : (uint32_t)(keys->len + i) * SPREAD;
    }
    return (vn2_vec){probes, keys->len, keys->len};
}

static vn2_map build(const vn2_slice *keys) {
    vn2_map map;
    if (vn2_call_insert_all(keys, &map) != 0) {
        abort();
    }
    return map;
}

int main(int argc, char **argv) {
    if (argc != 4) {
        fprintf(stderr, "usage: driver OPERATION N REPETITIONS\n");
        return 2;
    }
    const char *operation = argv[1];
    uint64_t n = strtoull(argv[2], NULL, 10);
    uint64_t repetitions = strtoull(argv[3], NULL, 10);
    if (repetitions == 0) {
        return 2;
    }
    vn2_vec keys = make_keys(n);
    vn2_vec probes = make_probes(&keys);
    /* The controls borrow the keys and the probes as slices. */
    vn2_slice key_slice = {keys.data, keys.len};
    vn2_slice probe_slice = {probes.data, probes.len};
    insert_call volatile insert_hidden = vn2_call_insert_all;
    lookup_call volatile lookup_hidden = vn2_call_lookup_all;
    scan_call volatile scan_hidden = vn2_call_scan;
    drain_call volatile drain_hidden = vn2_call_drain;
    int kind;
    if (strcmp(operation, "insert") == 0) {
        kind = 0;
    } else if (strcmp(operation, "lookup") == 0) {
        kind = 1;
    } else if (strcmp(operation, "scan") == 0) {
        kind = 2;
    } else if (strcmp(operation, "drain") == 0) {
        kind = 3;
    } else {
        return 2;
    }

    /* One call of the operation through the counting functions, on a map
     * built through them too, so that they know its blocks. */
    counting = 1;
    vn2_map counted_map = build(&key_slice);
    answer counted = {0, 0, 0, 0};
    uint32_t total32 = 0;
    calls = requested = 0;
    peak = live;
    uint64_t base = live;
    vn2_map made;
    switch (kind) {
    case 0:
        counted.tag = insert_hidden(&key_slice, &made);
        break;
    case 1:
        counted.tag = lookup_hidden(&counted_map, &probe_slice, &counted.count, &total32);
        break;
    case 2:
        counted.tag = scan_hidden(&counted_map, &counted.count, &total32, &counted.third);
        break;
    default:
        counted.tag = drain_hidden(&counted_map, &counted.count, &total32);
        break;
    }
    counting = 0;
    uint64_t counted_calls = calls, counted_peak = peak - base, counted_bytes = requested;
    counted.total = total32;
    if (kind == 0) {
        counted.count = made.len;
        counted.total = total_of(&made);
        counted.third = map_digest(&made);
        release_map(&made);
    }
    if (kind != 3) {
        release_map(&counted_map);
    }

    vn2_map *maps = malloc(repetitions * sizeof(vn2_map));
    answer *answers = malloc(repetitions * sizeof(answer));
    vn2_map shared = {NULL, 0, 0};
    if (kind == 1 || kind == 2) {
        shared = build(&key_slice);
    } else if (kind == 3) {
        for (uint64_t r = 0; r < repetitions; r++) {
            maps[r] = build(&key_slice);
        }
    }
    for (uint64_t r = 0; r < repetitions; r++) {
        answers[r] = (answer){0, 0, 0, 0};
    }
    uint64_t start = clock_gettime_nsec_np(CLOCK_UPTIME_RAW);
    switch (kind) {
    case 0:
        for (uint64_t r = 0; r < repetitions; r++) {
            answers[r].tag = insert_hidden(&key_slice, &maps[r]);
        }
        break;
    case 1:
        for (uint64_t r = 0; r < repetitions; r++) {
            uint32_t total;
            answers[r].tag = lookup_hidden(&shared, &probe_slice, &answers[r].count, &total);
            answers[r].total = total;
        }
        break;
    case 2:
        for (uint64_t r = 0; r < repetitions; r++) {
            uint32_t total;
            answers[r].tag = scan_hidden(&shared, &answers[r].count, &total, &answers[r].third);
            answers[r].total = total;
        }
        break;
    default:
        for (uint64_t r = 0; r < repetitions; r++) {
            uint32_t total;
            answers[r].tag = drain_hidden(&maps[r], &answers[r].count, &total);
            answers[r].total = total;
        }
        break;
    }
    uint64_t elapsed = clock_gettime_nsec_np(CLOCK_UPTIME_RAW) - start;

    if (kind == 0) {
        for (uint64_t r = 0; r < repetitions; r++) {
            if (answers[r].tag != 0) {
                abort();
            }
            answers[r].count = maps[r].len;
            answers[r].total = total_of(&maps[r]);
            answers[r].third = map_digest(&maps[r]);
            release_map(&maps[r]);
        }
    }
    if (kind == 1 || kind == 2) {
        release_map(&shared);
    }
    uint64_t sum = 0;
    for (uint64_t r = 0; r < repetitions; r++) {
        sum += digest_of(&answers[r]);
    }
    if (digest_of(&counted) != digest_of(&answers[0])) {
        fprintf(stderr, "the counted call differs from the first timed one\n");
        return 1;
    }
    printf("%.3f,%llu,%llu,%llu,%d,%llu,%llu,%llu,%llu\n", (double)elapsed / (double)repetitions,
           (unsigned long long)counted_calls, (unsigned long long)counted_peak,
           (unsigned long long)counted_bytes, answers[0].tag, (unsigned long long)answers[0].count,
           (unsigned long long)answers[0].total, (unsigned long long)answers[0].third,
           (unsigned long long)sum);
    return 0;
}
