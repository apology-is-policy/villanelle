#define _POSIX_C_SOURCE 200809L
#include "module.h"
#include <assert.h>
#include <inttypes.h>
#include <limits.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <time.h>

typedef vn2_struct_row Row;
typedef vn2_struct_direction Direction;
typedef int32_t (*Sort)(const vn2_vec *, const Direction *, vn2_vec *);
extern int32_t rust_powersort(const vn2_vec *, const Direction *, vn2_vec *);
extern int32_t rust_standard(const vn2_vec *, const Direction *, vn2_vec *);
#ifdef JOIN_PREP
extern int32_t old_vn2_call_arrange(const vn2_vec *, const Direction *, vn2_vec *);
extern int32_t old_scan_stop_vn2_call_arrange(const vn2_vec *, const Direction *, vn2_vec *);
extern int32_t old_all_vn2_call_arrange(const vn2_vec *, const Direction *, vn2_vec *);
extern int32_t new_scan_vn2_call_arrange(const vn2_vec *, const Direction *, vn2_vec *);
extern int32_t new_fast_scan_vn2_call_arrange(const vn2_vec *, const Direction *, vn2_vec *);
extern int32_t new_scan_stop_vn2_call_arrange(const vn2_vec *, const Direction *, vn2_vec *);
extern int32_t new_all_vn2_call_arrange(const vn2_vec *, const Direction *, vn2_vec *);
extern int32_t rust_scan_vn2_call_arrange(const vn2_vec *, const Direction *, vn2_vec *);
extern int32_t rust_fastscan_vn2_call_arrange(const vn2_vec *, const Direction *, vn2_vec *);
static Sort const sorts[] = {vn2_call_arrange, rust_powersort, rust_standard,
    old_vn2_call_arrange,
    old_scan_stop_vn2_call_arrange,
    old_all_vn2_call_arrange,
    new_scan_vn2_call_arrange,
    new_fast_scan_vn2_call_arrange,
    new_scan_stop_vn2_call_arrange,
    new_all_vn2_call_arrange,
    rust_scan_vn2_call_arrange,
    rust_fastscan_vn2_call_arrange,
};
static const char *names[] = {"rails", "rust_powersort", "rust_std",
    "old",
    "old_scan_stop",
    "old_all",
    "new_scan",
    "new_fast_scan",
    "new_scan_stop",
    "new_all",
    "rust_scan",
    "rust_fastscan",
};
#elif defined(NATURAL_CONTROLS)
extern int32_t fast_vn2_call_arrange(const vn2_vec *, const Direction *, vn2_vec *);
extern int32_t scan_vn2_call_arrange(const vn2_vec *, const Direction *, vn2_vec *);
extern int32_t stop_vn2_call_arrange(const vn2_vec *, const Direction *, vn2_vec *);
extern int32_t fast_scan_vn2_call_arrange(const vn2_vec *, const Direction *, vn2_vec *);
extern int32_t fast_stop_vn2_call_arrange(const vn2_vec *, const Direction *, vn2_vec *);
extern int32_t scan_stop_vn2_call_arrange(const vn2_vec *, const Direction *, vn2_vec *);
extern int32_t all_vn2_call_arrange(const vn2_vec *, const Direction *, vn2_vec *);
static Sort const sorts[] = {vn2_call_arrange, rust_powersort, rust_standard,
    fast_vn2_call_arrange,
    scan_vn2_call_arrange,
    stop_vn2_call_arrange,
    fast_scan_vn2_call_arrange,
    fast_stop_vn2_call_arrange,
    scan_stop_vn2_call_arrange,
    all_vn2_call_arrange,
};
static const char *names[] = {"rails", "rust_powersort", "rust_std",
    "fast",
    "scan",
    "stop",
    "fast_scan",
    "fast_stop",
    "scan_stop",
    "all",
};
#elif defined(BORROW_CONTROLS)
extern int32_t dereference_vn2_call_arrange(const vn2_vec *, const Direction *, vn2_vec *);
extern int32_t alias_vn2_call_arrange(const vn2_vec *, const Direction *, vn2_vec *);
extern int32_t internal_vn2_call_arrange(const vn2_vec *, const Direction *, vn2_vec *);
extern int32_t wrapper_vn2_call_arrange(const vn2_vec *, const Direction *, vn2_vec *);
extern int32_t full_vn2_call_arrange(const vn2_vec *, const Direction *, vn2_vec *);
extern int32_t row_alias_vn2_call_arrange(const vn2_vec *, const Direction *, vn2_vec *);
extern int32_t split_vn2_call_arrange(const vn2_vec *, const Direction *, vn2_vec *);
extern int32_t split_full_vn2_call_arrange(const vn2_vec *, const Direction *, vn2_vec *);
extern int32_t split_internal_vn2_call_arrange(const vn2_vec *, const Direction *, vn2_vec *);
static Sort const sorts[] = {vn2_call_arrange, rust_powersort, rust_standard,
    dereference_vn2_call_arrange,
    alias_vn2_call_arrange,
    internal_vn2_call_arrange,
    wrapper_vn2_call_arrange,
    full_vn2_call_arrange,
    row_alias_vn2_call_arrange,
    split_vn2_call_arrange,
    split_full_vn2_call_arrange,
    split_internal_vn2_call_arrange,
};
static const char *names[] = {"rails", "rust_powersort", "rust_std",
    "dereference",
    "alias",
    "internal",
    "wrapper",
    "full",
    "row_alias",
    "split",
    "split_full",
    "split_internal",
};
#elif defined(SWAP_CONTROLS)
#define CONTROL(name)                                                                              \
    extern int32_t name##_vn2_call_arrange(const vn2_vec *, const Direction *, vn2_vec *);
CONTROL(split)
CONTROL(alias)
CONTROL(bytes)
CONTROL(bytes_split)
CONTROL(fixed_bytes)
CONTROL(fixed_plain)
CONTROL(fixed_split)
CONTROL(fixed_alias)
CONTROL(fixed_moves)
static Sort const sorts[] = {vn2_call_arrange,
                             rust_powersort,
                             rust_standard,
                             split_vn2_call_arrange,
                             alias_vn2_call_arrange,
                             bytes_vn2_call_arrange,
                             bytes_split_vn2_call_arrange,
                             fixed_bytes_vn2_call_arrange,
                             fixed_plain_vn2_call_arrange,
                             fixed_split_vn2_call_arrange,
                             fixed_alias_vn2_call_arrange,
                             fixed_moves_vn2_call_arrange};
static const char *names[] = {"rails",
                              "rust_powersort",
                              "rust_std",
                              "bounds_first",
                              "bounds_alias",
                              "bytes",
                              "bounds_bytes",
                              "fixed_bounds_bytes",
                              "fixed_plain",
                              "fixed_bounds_first",
                              "fixed_bounds_alias",
                              "fixed_bytes_only"};
#elif defined(VARIANTS)
extern int32_t direction_vn2_call_arrange(const vn2_vec *, const Direction *, vn2_vec *);
extern int32_t normalize_vn2_call_arrange(const vn2_vec *, const Direction *, vn2_vec *);
extern int32_t fixed_vn2_call_arrange(const vn2_vec *, const Direction *, vn2_vec *);
extern int32_t eq_powersort(const vn2_vec *, const Direction *, vn2_vec *);
static Sort const sorts[] = {
    vn2_call_arrange,           rust_powersort,         rust_standard, direction_vn2_call_arrange,
    normalize_vn2_call_arrange, fixed_vn2_call_arrange, eq_powersort};
static const char *names[] = {
    "rails",          "rust_powersort",  "rust_std",           "direction_first",
    "normalize_keys", "fixed_direction", "rust_equality_first"};
#else
static Sort const sorts[] = {vn2_call_arrange, rust_powersort, rust_standard};
static const char *names[] = {"rails", "rust_powersort", "rust_std"};
#endif
enum { METHODS = sizeof(sorts) / sizeof(*sorts) };
static const char *patterns[] = {"sorted", "reverse", "equal", "duplicates", "random", "runs"};

typedef struct {
    size_t comparisons, writes, stack_peak, last_depth, pushes, pops, scratch_rows;
    size_t calls, requested, frees, live, peak;
} Stats;
static Stats stats;
void bench_compared(void) { ++stats.comparisons; }
void bench_rows(size_t n) { stats.writes += n; }
void bench_stack(size_t depth) {
    if (depth > stats.last_depth) {
        assert(depth == stats.last_depth + 1);
        ++stats.pushes;
    }
    if (depth < stats.last_depth) {
        assert(depth + 1 == stats.last_depth);
        ++stats.pops;
    }
    stats.last_depth = depth;
    if (stats.stack_peak < depth)
        stats.stack_peak = depth;
}
void bench_scratch(size_t rows) {
    assert(!stats.scratch_rows);
    stats.scratch_rows = rows;
}

#ifdef COUNTS
static int active;
static struct {
    void *p;
    size_t n;
} live[32];
static void track(void *p, size_t n) {
    if (!active || !p)
        return;
    for (size_t i = 0; i < 32; ++i)
        if (!live[i].p) {
            live[i].p = p;
            live[i].n = n;
            ++stats.calls;
            stats.requested += n;
            stats.live += n;
            if (stats.peak < stats.live)
                stats.peak = stats.live;
            return;
        }
    abort();
}
static void untrack(void *p) {
    if (!active || !p)
        return;
    for (size_t i = 0; i < 32; ++i)
        if (live[i].p == p) {
            stats.live -= live[i].n;
            live[i].p = NULL;
            return;
        }
    abort();
}
extern void *__real_malloc(size_t);
extern void *__real_calloc(size_t, size_t);
extern void *__real_realloc(void *, size_t);
extern void __real_free(void *);
extern void *__real_aligned_alloc(size_t, size_t);
extern int __real_posix_memalign(void **, size_t, size_t);
void *__wrap_malloc(size_t n) {
    void *p = __real_malloc(n);
    track(p, n);
    return p;
}
void *__wrap_calloc(size_t n, size_t width) {
    void *p = __real_calloc(n, width);
    track(p, n * width);
    return p;
}
void *__wrap_realloc(void *old, size_t n) {
    untrack(old);
    void *p = __real_realloc(old, n);
    assert(p || n == 0);
    track(p, n);
    return p;
}
void __wrap_free(void *p) {
    if (active && p)
        ++stats.frees;
    untrack(p);
    __real_free(p);
}
void *__wrap_aligned_alloc(size_t alignment, size_t n) {
    void *p = __real_aligned_alloc(alignment, n);
    track(p, n);
    return p;
}
int __wrap_posix_memalign(void **p, size_t alignment, size_t n) {
    int rc = __real_posix_memalign(p, alignment, n);
    if (rc == 0)
        track(*p, n);
    return rc;
}
#endif

typedef struct {
    uint32_t key, id;
} Expected;
typedef struct {
    vn2_vec input, result;
    const char **owners;
} Sample;

static int compare_expected(const void *p, const void *q) {
    const Expected *a = p, *b = q;
    if (a->key != b->key)
        return a->key < b->key ? -1 : 1;
    return (a->id > b->id) - (a->id < b->id);
}
static uint32_t noise(uint64_t *state) {
    *state = *state * 6364136223846793005ULL + 1442695040888963407ULL;
    return (uint32_t)(*state >> 32);
}
static void ranks(uint32_t *r, size_t n, int pattern) {
    uint64_t seed = 0x9a704621ULL ^ n;
    // Alternating natural runs straddle the minrun threshold and vary in size.
    const size_t lengths[] = {17, 31, 32, 33, 65, 97, 128, 45, 9, 257};
    size_t block = 0, offset = 0;
    for (size_t i = 0; i < n; ++i) {
        switch (pattern) {
        case 0:
            r[i] = (uint32_t)i;
            break;
        case 1:
            r[i] = (uint32_t)(n - i);
            break;
        case 2:
            r[i] = 42;
            break;
        case 3:
            r[i] = noise(&seed) % 13;
            break;
        case 4:
            r[i] = noise(&seed);
            break;
        default: {
            size_t len = lengths[block % 10];
            size_t pos = block % 2 ? len - offset - 1 : offset;
            r[i] = (uint32_t)(3 * pos + block % 7);
            if (++offset == len) {
                ++block;
                offset = 0;
            }
        }
        }
    }
}
static void identity(char *bytes, size_t id) {
    static const char digits[] = "0123456789abcdef";
    for (size_t i = 0; i < 8; ++i) {
        bytes[7 - i] = digits[id & 15];
        id >>= 4;
    }
}
static uint64_t now(void) {
    struct timespec t;
    assert(clock_gettime(CLOCK_MONOTONIC, &t) == 0);
    return (uint64_t)t.tv_sec * 1000000000 + t.tv_nsec;
}
static void trial(size_t n, int pattern, int down, int round, int method) {
    size_t batch = n ? 16384 / n : 128;
    if (batch < 1)
        batch = 1;
    if (batch > 256)
        batch = 256;
#if defined(COUNTS) || defined(QUICK)
    batch = 1;
#endif
    uint32_t *keys = calloc(n ? n : 1, sizeof(*keys));
    Expected *order = calloc(n ? n : 1, sizeof(*order));
    assert(keys && order);
    ranks(keys, n, pattern);
    for (size_t i = 0; i < n; ++i)
        order[i] = (Expected){down ? UINT32_MAX - keys[i] : keys[i], (uint32_t)i};
    qsort(order, n, sizeof(*order), compare_expected);
    Sample *samples = calloc(batch, sizeof(*samples));
    assert(samples);
    for (size_t k = 0; k < batch; ++k) {
        Row *rows = n ? malloc(n * sizeof(*rows)) : NULL;
        const char **owners = n ? malloc(n * sizeof(*owners)) : NULL;
        assert(!n || (rows && owners));
        for (size_t i = 0; i < n; ++i) {
            char *token = malloc(8);
            assert(token);
            identity(token, i);
            owners[i] = token;
            rows[i] = (Row){keys[i], {token, 8, 8}};
        }
        samples[k] = (Sample){{rows, n, n}, {NULL, 0, 0}, owners};
    }
    Direction rule = {(uint8_t)down};
    Sort volatile call = sorts[method];
    stats = (Stats){0};
#ifdef COUNTS
    active = 1;
#endif
    uint64_t start = now();
    for (size_t k = 0; k < batch; ++k)
        assert(call(&samples[k].input, &rule, &samples[k].result) == 0);
    uint64_t elapsed = now() - start;
#ifdef COUNTS
    active = 0;
    assert(stats.live == 0 && stats.stack_peak <= sizeof(size_t) * CHAR_BIT);
    assert(stats.last_depth == 0 && stats.pushes == stats.pops);
    assert(!stats.scratch_rows || stats.scratch_rows == n / 2);
#endif
    for (size_t k = 0; k < batch; ++k) {
        Sample *s = &samples[k];
        Row *out = s->result.data;
        assert(s->result.len == n && s->result.cap == n && out == s->input.data);
        for (size_t i = 0; i < n; ++i) {
            size_t id = order[i].id;
            char token[8];
            identity(token, id);
            assert(out[i].rank == keys[id] && out[i].owner.data == s->owners[id]);
            assert(out[i].owner.len == 8 && out[i].owner.cap == 8 &&
                   !memcmp(out[i].owner.data, token, 8));
            free((void *)out[i].owner.data);
        }
        free(out);
        free(s->owners);
    }
    free(samples);
    free(keys);
    free(order);
    printf("%zu,%s,%d,%d,%s,%zu,%" PRIu64 ",%zu,%zu,%zu,%zu,%zu,%zu,%zu,%zu,%zu,%zu\n", n,
           patterns[pattern], down, round, names[method], batch, elapsed, stats.comparisons,
           stats.writes, stats.scratch_rows, stats.stack_peak, stats.pushes, stats.pops,
           stats.calls, stats.requested, stats.peak, stats.frees);
}
int main(int argc, char **argv) {
    if (argc == 5) {
        size_t n = strtoul(argv[1], NULL, 10);
        int p = atoi(argv[2]), down = atoi(argv[3]), method = atoi(argv[4]);
        assert(n <= 32768 && p >= 0 && p < 6 && down >= 0 && down <= 1 && method >= 0 &&
               method < METHODS);
        trial(n, p, down, 0, method);
        return 0;
    }
    assert(argc == 1);
    _Static_assert(sizeof(Row) == 32, "expected 32-byte owning row");
    puts("n,pattern,descending,round,implementation,batch,ns,comparisons,rows_written,scratch_rows,"
         "stack_peak,pushes,pops,allocations,requested_bytes,peak_live_bytes,frees");
    const size_t ns[] = {0, 1, 31, 32, 33, 63, 64, 65, 257, 4096, 32768};
#if defined(COUNTS) || defined(QUICK)
    const int rounds = 1;
#else
    const int rounds = 12;
#endif
    for (int r = 0; r < rounds; ++r)
        for (size_t i = 0; i < sizeof(ns) / sizeof(ns[0]); ++i) {
#if !defined(COUNTS) && !defined(QUICK)
            if (ns[i] < 2)
                continue;
#endif
#ifdef QUICK
            if (ns[i] > 257)
                continue;
#endif
            for (int p = 0; p < 6; ++p)
                for (int down = 0; down < 2; ++down)
                    for (int run = 0; run < METHODS; ++run) {
                        int method = (run + r + p + down) % METHODS;
                        trial(ns[i], p, down, r, method);
                    }
        }
}
