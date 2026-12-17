/* Times the four workloads of the compiled Villanelle v2 kernel (maps.rails).
 *
 * Usage: driver OPERATION N REPETITIONS
 * OPERATION is `insert`, `lookup`, `scan` or `drain`. The keys are those of
 * ../src/main.rs: the eight header names for N = 8, and otherwise N settings
 * paths `settings/tenant/TT/property/IIIII`, shuffled by the same generator.
 * `insert` builds a map from the keys, each a clone with its index as the
 * value; `lookup` looks the keys up in a built map, the odd ones with `~`
 * appended so that they miss; `scan` visits a built map; `drain` removes the
 * smallest entry of a built map until it is empty. The maps that `lookup` and
 * `scan` read and those that `drain` consumes are built before the timer
 * starts, the maps that `insert` builds are read and freed after it. The
 * timer surrounds REPETITIONS calls of the module's exported control, each
 * through a pointer the compiler cannot see through. A separate call, outside
 * the timer, counts the allocations of one: the counted binary renames the
 * module's malloc, realloc and free to the counting functions below, which
 * keep the requested size of every live block, as the counting allocator of
 * the Rust baseline does.
 * Prints: nanoseconds per call, allocations, peak extra requested bytes and
 * requested bytes of the counted call, then the first call's alternative,
 * count, total and third field (the digest of the map for `insert`, the
 * bytes of the keys for `scan`, 0 otherwise), and the sum over all calls of
 * their digests (see `digest_of`), wrapping.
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

/* The requested size of each live block of the counted call: the keys of
 * two maps of 32,768 strings and their storage, for an insert. */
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

/* An entry of the module's map string ⇀ u32, which the host reads and drops
 * by the accessor functions of its type. */
typedef vn2_map_string_u32_entry entry;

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
        const entry *e = vn2_map_string_u32_entry_at(map, i);
        for (uint64_t b = 0; b < e->key.len; b++) {
            h = (h ^ (uint8_t)e->key.data[b]) * PRIME;
        }
        h = (h ^ e->value) * PRIME;
    }
    return h;
}

static uint64_t total_of(const vn2_map *map) {
    uint64_t total = 0;
    for (uint64_t i = 0; i < map->len; i++) {
        total += vn2_map_string_u32_entry_at(map, i)->value;
    }
    return total;
}

/* count * PRIME + total * 31 + third, wrapping: one number for a call. */
static uint64_t digest_of(const answer *a) {
    return (uint64_t)a->tag + a->count * PRIME + a->total * 31 + a->third;
}

static void release_map(vn2_map *map) { vn2_map_string_u32_drop(map); }

static vn2_string text(const char *s, const char *suffix) {
    size_t a = strlen(s), b = strlen(suffix);
    char *data = malloc(a + b + 1);
    memcpy(data, s, a);
    memcpy(data + a, suffix, b + 1);
    return (vn2_string){data, a + b, a + b};
}

/* The keys of ../src/main.rs, in its shuffled order. */
static vn2_vec make_keys(uint64_t n) {
    static const char *headers[] = {"host",       "origin",          "accept",
                                    "content-type", "content-length", "connection",
                                    "accept-encoding", "user-agent"};
    vn2_string *keys = malloc((n == 0 ? 1 : n) * sizeof(vn2_string));
    for (uint64_t i = 0; i < n; i++) {
        if (n == 8) {
            keys[i] = text(headers[i], "");
        } else {
            char buffer[64];
            snprintf(buffer, sizeof buffer, "settings/tenant/%02u/property/%05u",
                     (unsigned)(i % 32), (unsigned)i);
            keys[i] = text(buffer, "");
        }
    }
    uint32_t seed = 1729;
    for (uint64_t i = n; i-- > 1;) {
        seed = seed * 1664525u + 1013904223u;
        uint64_t j = seed % (i + 1);
        vn2_string swap = keys[i];
        keys[i] = keys[j];
        keys[j] = swap;
    }
    return (vn2_vec){keys, n, n};
}

/* The probes: the even keys as they are, the odd ones with `~` appended. */
static vn2_vec make_probes(const vn2_vec *keys) {
    const vn2_string *k = keys->data;
    vn2_string *probes = malloc((keys->len == 0 ? 1 : keys->len) * sizeof(vn2_string));
    for (uint64_t i = 0; i < keys->len; i++) {
        probes[i] = text(k[i].data, i % 2 == 0 ? "" : "~");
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
