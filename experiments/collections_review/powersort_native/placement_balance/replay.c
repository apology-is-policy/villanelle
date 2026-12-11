#define _POSIX_C_SOURCE 200809L
#include <inttypes.h>
#include <stddef.h>
#include <stdint.h>
static void balance_clock(uint64_t ns, size_t batch);
static void balance_capture(size_t sample, const void *rows,
                            const void *first_owner);
#include "recorded_driver.inc"

enum { RING = 6, MAX_BATCH = 4 };
typedef struct {
  size_t n, moves;
  uint32_t *keys, *swap_from, *swap_to;
  Expected *order;
} Fixture;
typedef struct {
  vn2_vec input, result;
  const char **owners;
} PoolItem;
static uint64_t measured;
static size_t observed_batch;
static uintptr_t vector_address[MAX_BATCH], owner_address[MAX_BATCH];

static void balance_clock(uint64_t ns, size_t batch) {
  assert(batch <= MAX_BATCH);
  measured = ns;
  observed_batch = batch;
}

static void balance_capture(size_t sample, const void *rows,
                            const void *first_owner) {
  assert(sample < observed_batch);
  vector_address[sample] = (uintptr_t)rows;
  owner_address[sample] = (uintptr_t)first_owner;
}

static size_t batch_for(size_t n) {
  assert(n == 4096 || n == 32768);
  return n == 4096 ? 4 : 1;
}

static void print_addresses(const uintptr_t *addresses) {
  for (size_t i = 0; i < observed_batch; ++i)
    printf("%s%" PRIxPTR, i ? "|" : "", addresses[i]);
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

static void pool_verify(const Fixture *f, PoolItem *item, size_t sample) {
  assert(item->result.data == item->input.data && item->result.len == f->n &&
         item->result.cap == f->n);
  item->input = item->result;
  Row *rows = item->input.data;
  balance_capture(sample, rows, item->owners[0]);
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

static void pool_trial(const Fixture *f, PoolItem *items, const Direction *rule,
                       int method) {
  size_t batch = batch_for(f->n);
  Sort volatile call = sorts[method];
  uint64_t start = now();
  for (size_t k = 0; k < batch; ++k)
    assert(call(&items[k].input, rule, &items[k].result) == VN2_ARRANGE_SORTED);
  balance_clock(now() - start, batch);
  for (size_t k = 0; k < batch; ++k)
    pool_verify(f, &items[k], k);
}

static void pool_end(Fixture *f, PoolItem *items) {
  for (size_t slot = 0; slot < RING * batch_for(f->n); ++slot) {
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
  PoolItem items[RING * MAX_BATCH] = {0};
  puts("mode,n,pattern,descending,schedule,repeat,phase,slot,predecessor,"
       "method,batch,vector_address,first_owner_address,ns");
  while (scanf("%d%zu%d%d%d%d%d%d%d", &mode, &n, &pattern, &down, &schedule,
               &repeat, &phase, &slot, &method) == 9) {
    assert((mode == 0 || mode == 1) && (n == 32768 || n == 4096) &&
           method >= 0 && method < METHODS);
    assert(slot >= -1 && slot < METHODS * METHODS && schedule >= 0 &&
           schedule <= 2);
    if (mode != previous_mode || n != previous_n ||
        pattern != previous_pattern || down != previous_down) {
      assert(slot == -1);
      if (previous_mode == 1)
        pool_end(&fixture, items);
      if (mode == 1) {
        fixture = fixture_make(n, pattern, down);
        for (size_t i = 0; i < RING * batch_for(n); ++i)
          pool_make(&fixture, &items[i]);
      }
    }
    Direction rule = {(uint8_t)down};
    if (mode == 1)
      pool_trial(&fixture, &items[((slot + RING) % RING) * batch_for(n)], &rule,
                 method);
    else
      trial(n, pattern, down, repeat, method);
    if (slot >= 0) {
      assert(predecessor >= 0 && measured > 0);
      assert(observed_batch == batch_for(n));
      printf("%s,%zu,%s,%d,%d,%d,%d,%d,%s,%s,%zu,", mode ? "pooled" : "fresh",
             n, patterns[pattern], down, schedule, repeat, phase, slot,
             names[predecessor], names[method], observed_batch);
      print_addresses(vector_address);
      putchar(',');
      print_addresses(owner_address);
      printf(",%" PRIu64 "\n", measured);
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
