#define _POSIX_C_SOURCE 200809L
#include "module.h"
#include <assert.h>
#include <inttypes.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <time.h>

typedef vn2_struct_row Row;
typedef vn2_struct_direction Direction;
typedef int32_t (*Combine)(const vn2_vec *, const vn2_vec *, const Direction *,
                           vn2_vec *);
extern int32_t rust_combine(const vn2_vec *, const vn2_vec *, const Direction *,
                            vn2_vec *);
typedef struct {
  size_t comparisons, merge_rows, join_rows, allocs, reallocs, requested, frees,
      relocated;
} Counts;
static Counts counts;
void compared(void) { ++counts.comparisons; }
void rows_moved(size_t n) { counts.merge_rows += n; }
void joined(size_t n) { counts.join_rows += n; }
void joined_bytes(size_t n) {
  assert(n % sizeof(Row) == 0);
  joined(n / sizeof(Row));
}

#ifdef COUNTS
static int active;
static uintptr_t left_base;
static size_t left_len;
extern void *__real_malloc(size_t);
extern void *__real_realloc(void *, size_t);
extern void __real_free(void *);
void *__wrap_malloc(size_t n) {
  if (active) {
    ++counts.allocs;
    counts.requested += n;
  }
  return __real_malloc(n);
}
void *__wrap_realloc(void *old, size_t n) {
  uintptr_t address = (uintptr_t)old;
  void *p = __real_realloc(old, n);
  if (active) {
    ++counts.reallocs;
    counts.requested += n;
    if (address == left_base && (uintptr_t)p != address)
      counts.relocated += left_len;
  }
  return p;
}
void __wrap_free(void *p) {
  if (active && p)
    ++counts.frees;
  __real_free(p);
}
#endif

static uint64_t now(void) {
  struct timespec t;
  assert(clock_gettime(CLOCK_MONOTONIC, &t) == 0);
  return (uint64_t)t.tv_sec * 1000000000 + (uint64_t)t.tv_nsec;
}
typedef struct {
  uint32_t key;
  size_t id;
} Expected;
static int compare_expected(const void *av, const void *bv) {
  const Expected *a = av, *b = bv;
  return a->key == b->key ? (a->id > b->id) - (a->id < b->id)
                          : (a->key > b->key) - (a->key < b->key);
}
typedef struct {
  vn2_vec left, right, result;
  unsigned char **owners;
} Sample;

static vn2_vec run_storage(size_t n, size_t cap) {
  return (vn2_vec){cap ? malloc(cap * sizeof(Row)) : NULL, n, cap};
}

static void trial(size_t n, size_t cut, unsigned pattern, int down, int spare,
                  unsigned round) {
  const char *names[] = {"interleaved", "opposite-blocks", "ties", "irregular"};
  Expected *order = calloc(n ? n : 1, sizeof(*order));
  uint32_t state = 15731, running = 0;
  for (size_t i = 0; i < n; ++i) {
    size_t local = i < cut ? i : i - cut;
    if (local == 0)
      running = 0;
    state = state * 1664525u + 1013904223u;
    running += state >> 28;
    uint32_t key = pattern == 0   ? (uint32_t)(2 * local + (i < cut))
                   : pattern == 1 ? (uint32_t)(local + (i < cut ? n : 0))
                   : pattern == 2 ? (uint32_t)(local / 3)
                                  : running;
    order[i] = (Expected){key, i};
  }
  size_t batch = n <= 64 ? 64 : 8;
#if defined(COUNTS) || defined(QUICK)
  batch = 1;
#endif
  for (unsigned k = 0; k < 2; ++k) {
    unsigned method = (k + round) % 2;
    Combine volatile combine = method ? rust_combine : vn2_call_combine;
    Sample *samples = calloc(batch, sizeof(*samples));
    for (size_t j = 0; j < batch; ++j) {
      Sample *s = &samples[j];
      s->left = run_storage(cut, spare ? n : cut);
      s->right = run_storage(n - cut, n - cut);
      s->owners = calloc(n ? n : 1, sizeof(*s->owners));
      for (size_t i = 0; i < n; ++i) {
        unsigned char *p = malloc(sizeof(uint64_t));
        uint64_t id = i;
        memcpy(p, &id, sizeof(id));
        uint32_t key = down ? UINT32_MAX - order[i].key : order[i].key;
        Row *row = i < cut ? &((Row *)s->left.data)[i]
                           : &((Row *)s->right.data)[i - cut];
        *row = (Row){key, {(const char *)p, sizeof(id), sizeof(id)}};
        s->owners[i] = p;
      }
    }
    Direction rule = {(uint8_t)down};
    counts = (Counts){0};
    uint64_t start = now();
    for (size_t j = 0; j < batch; ++j) {
      Sample *s = &samples[j];
#ifdef COUNTS
      left_base = (uintptr_t)s->left.data;
      left_len = s->left.len;
      active = 1;
#endif
      assert(combine(&s->left, &s->right, &rule, &s->result) == 0);
#ifdef COUNTS
      active = 0;
#endif
    }
    uint64_t elapsed = now() - start;
    Expected *sorted = malloc((n ? n : 1) * sizeof(*sorted));
    memcpy(sorted, order, n * sizeof(*sorted));
    qsort(sorted, n, sizeof(*sorted), compare_expected);
    for (size_t j = 0; j < batch; ++j) {
      Sample *s = &samples[j];
      assert(s->result.len == n);
      Row *rows = vn2_vec_storage(&s->result, sizeof(Row));
      for (size_t i = 0; i < n; ++i) {
        uint64_t id = sorted[i].id;
        assert(rows[i].rank ==
               (down ? UINT32_MAX - sorted[i].key : sorted[i].key));
        assert((const void *)rows[i].owner.data == s->owners[id]);
        assert(rows[i].owner.len == sizeof(id) &&
               rows[i].owner.cap == sizeof(id));
        assert(memcmp(rows[i].owner.data, &id, sizeof(id)) == 0);
        free((void *)rows[i].owner.data);
      }
      free(rows);
      free(s->owners);
    }
    free(sorted);
    free(samples);
    printf("%zu,%zu,%s,%d,%d,%s,%u,%zu,%" PRIu64
           ",%zu,%zu,%zu,%zu,%zu,%zu,%zu,%zu\n",
           n, cut, names[pattern], down, spare, method ? "rust" : "rails",
           round, batch, elapsed, counts.comparisons, counts.merge_rows,
           counts.join_rows, counts.relocated, counts.allocs, counts.reallocs,
           counts.requested, counts.frees);
  }
  free(order);
}

/* An empty input can still own an allocation. Disposing that input is part
 * of the public merge, including on an early-return path. */
static void allocated_empty(Combine combine, int left_empty) {
  char *identity = malloc(8);
  vn2_vec empty = run_storage(0, 3);
  vn2_vec populated = run_storage(1, 1);
  Row *original = populated.data;
  *original = (Row){7, {identity, 8, 8}};
  vn2_vec result = {0};
  Direction rule = {0};
  counts = (Counts){0};
#ifdef COUNTS
  active = 1;
#endif
  assert(combine(left_empty ? &empty : &populated,
                 left_empty ? &populated : &empty, &rule, &result) == 0);
#ifdef COUNTS
  active = 0;
  assert(counts.frees == 1 && counts.allocs == 0 && counts.reallocs == 0);
  assert(counts.comparisons == 0 && counts.merge_rows == 0 &&
         counts.join_rows == 0);
#endif
  assert(result.data == original && result.len == 1);
  assert(original->owner.data == identity && original->rank == 7);
  free(identity);
  free(result.data);
}

int main(void) {
  for (int left_empty = 0; left_empty != 2; ++left_empty) {
    allocated_empty(vn2_call_combine, left_empty);
    allocated_empty(rust_combine, left_empty);
  }
  puts("n,left,pattern,descending,left_spare,implementation,round,batch,ns,"
       "comparisons,merge_rows,join_rows,relocated_rows,allocations,"
       "reallocations,requested_bytes,frees");
#if defined(COUNTS) || defined(QUICK)
  const unsigned rounds = 1;
#else
  const unsigned rounds = 10;
#endif
  for (unsigned r = 0; r < rounds; ++r) {
    trial(0, 0, 0, 0, 0, r);
    for (size_t n = 64; n <= 4096; n *= 64) {
      size_t cuts[] = {0, n / 8, n / 2, 3 * n / 4, n - 1, n};
      for (unsigned i = 0; i < 6; ++i)
        for (unsigned p = 0; p < 4; ++p)
          for (int d = 0; d < 2; ++d)
            for (int s = 0; s < 2; ++s)
              trial(n, cuts[i], p, d, s, r);
    }
  }
}
