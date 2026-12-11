#define _POSIX_C_SOURCE 200809L
#include <inttypes.h>
#include <stdint.h>
static void balance_capture(uint64_t ns, const void *rows,
                            const void *first_owner);
#include "recorded_driver.inc"

enum { RING = 6 };
typedef struct {
  size_t n, moves;
  uint32_t *keys, *swap_from, *swap_to;
  Expected *order;
} Fixture;
typedef struct {
  vn2_vec input;
  const char **owners;
} PoolItem;
static uint64_t measured;
static uintptr_t vector_address, owner_address;

static void balance_capture(uint64_t ns, const void *rows,
                            const void *first_owner) {
  measured = ns;
  vector_address = (uintptr_t)rows;
  owner_address = (uintptr_t)first_owner;
}

static Fixture fixture_make(size_t n, int pattern, int down) {
  Fixture f = {.n = n,
               .keys = malloc(n * sizeof(*f.keys)),
               .order = malloc(n * sizeof(*f.order)),
               .swap_from = malloc(n * sizeof(*f.swap_from)),
               .swap_to = malloc(n * sizeof(*f.swap_to))};
  uint8_t *visited = calloc(n, 1);
  assert(f.keys && f.order && f.swap_from && f.swap_to && visited);
  ranks(f.keys, n, pattern);
  for (size_t i = 0; i < n; ++i)
    f.order[i] =
        (Expected){down ? UINT32_MAX - f.keys[i] : f.keys[i], (uint32_t)i};
  qsort(f.order, n, sizeof(*f.order), compare_expected);
  for (size_t head = 0; head < n; ++head) {
    if (visited[head])
      continue;
    size_t index = head;
    do {
      visited[index] = 1;
      index = f.order[index].id;
      if (index != head) {
        f.swap_from[f.moves] = (uint32_t)head;
        f.swap_to[f.moves++] = (uint32_t)index;
      }
    } while (index != head);
  }
  free(visited);
  return f;
}

static void pool_make(const Fixture *f, PoolItem *item) {
  Row *rows = malloc(f->n * sizeof(*rows));
  item->owners = malloc(f->n * sizeof(*item->owners));
  assert(rows && item->owners);
  for (size_t i = 0; i < f->n; ++i) {
    char *token = malloc(8);
    assert(token);
    identity(token, i);
    item->owners[i] = token;
    rows[i] = (Row){f->keys[i], {token, 8, 8}};
  }
  item->input = (vn2_vec){rows, f->n, f->n};
}

static void pool_trial(const Fixture *f, PoolItem *item, const Direction *rule,
                       int method) {
  Sort volatile call = sorts[method];
  vn2_vec result = {0};
  uint64_t start = now();
  assert(call(&item->input, rule, &result) == VN2_ARRANGE_SORTED);
  uint64_t elapsed = now() - start;
  assert(result.data == item->input.data && result.len == f->n &&
         result.cap == f->n);
  item->input = result;
  Row *rows = result.data;
  balance_capture(elapsed, rows, item->owners[0]);
  for (size_t i = 0; i < f->n; ++i) {
    size_t id = f->order[i].id;
    char expected[8];
    identity(expected, id);
    assert(rows[i].rank == f->keys[id] &&
           rows[i].owner.data == item->owners[id]);
    assert(rows[i].owner.len == 8 && rows[i].owner.cap == 8);
    assert(memcmp(rows[i].owner.data, expected, 8) == 0);
  }
  // Restore the owned rows by swapping the returned rows along permutation
  // cycles. The address table is nonowning and never supplies a replacement
  // row.
  for (size_t i = 0; i < f->moves; ++i) {
    uint32_t left = f->swap_from[i], right = f->swap_to[i];
    Row saved = rows[left];
    rows[left] = rows[right];
    rows[right] = saved;
  }
  for (size_t i = 0; i < f->n; ++i)
    assert(rows[i].rank == f->keys[i] && rows[i].owner.data == item->owners[i]);
}

static void pool_end(Fixture *f, PoolItem *items) {
  for (size_t slot = 0; slot < RING; ++slot) {
    Row *rows = items[slot].input.data;
    for (size_t i = 0; i < f->n; ++i)
      free((void *)rows[i].owner.data);
    free(rows);
    free(items[slot].owners);
  }
  free(f->keys);
  free(f->order);
  free(f->swap_from);
  free(f->swap_to);
}

int main(void) {
  int mode, pattern, down, schedule, repeat, phase, slot, method;
  int previous_mode = -1, previous_pattern = -1, previous_down = -1,
      predecessor = -1;
  size_t n = 0, previous_n = 0;
  Fixture fixture = {0};
  PoolItem items[RING] = {0};
  puts("mode,n,pattern,descending,schedule,repeat,phase,slot,predecessor,"
       "method,vector_address,first_owner_address,ns");
  while (scanf("%d%zu%d%d%d%d%d%d%d", &mode, &n, &pattern, &down, &schedule,
               &repeat, &phase, &slot, &method) == 9) {
    assert((mode == 0 || mode == 1) && n == 32768 && method >= 0 &&
           method < METHODS);
    assert(slot >= -1 && slot < METHODS * METHODS && schedule >= 0 &&
           schedule <= 2);
    if (mode != previous_mode || n != previous_n ||
        pattern != previous_pattern || down != previous_down) {
      assert(slot == -1);
      if (previous_mode == 1)
        pool_end(&fixture, items);
      if (mode == 1) {
        fixture = fixture_make(n, pattern, down);
        for (int i = 0; i < RING; ++i)
          pool_make(&fixture, &items[i]);
      }
    }
    Direction rule = {(uint8_t)down};
    if (mode == 1)
      pool_trial(&fixture, &items[(slot + RING) % RING], &rule, method);
    else
      trial(n, pattern, down, repeat, method);
    if (slot >= 0) {
      assert(predecessor >= 0 && measured > 0);
      printf("%s,%zu,%s,%d,%d,%d,%d,%d,%s,%s,%" PRIxPTR ",%" PRIxPTR ",%" PRIu64
             "\n",
             mode ? "pooled" : "fresh", n, patterns[pattern], down, schedule,
             repeat, phase, slot, names[predecessor], names[method],
             vector_address, owner_address, measured);
    }
    previous_mode = mode;
    previous_n = n;
    previous_pattern = pattern;
    previous_down = down;
    predecessor = method;
  }
  assert(feof(stdin));
  if (previous_mode == 1)
    pool_end(&fixture, items);
}
