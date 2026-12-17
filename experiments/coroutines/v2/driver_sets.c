/* The host of the compiled Villanelle v2 specimen sets.rails: it times
 * REPETITIONS runs of the root `gather`, each a call through a pointer the
 * compiler cannot see through, with one schedule of the host.
 *
 * Usage: driver SCHEDULE REPETITIONS
 * SCHEDULE is the index of a directive of sets.rails, whose host this one
 * plays: the ticks answer `ticked` with the label and "!", and the host
 * completes the tick of member SCHEDULE first (`waiting [SCHEDULE]`). The
 * ready task is the first the module offers. Each event is hashed as it
 * happens, as measure.py and coroutines.rs hash it. A separate run, outside
 * the timer and after a first run, counts the allocations of one run: the
 * counted binary renames the module's malloc, realloc and free to the
 * counting functions below, which keep the requested size of every live
 * block, as the counting allocator of the Rust baseline does.
 * Prints: nanoseconds per run, allocations, peak extra requested bytes and
 * requested bytes of the counted run, its end (the index of the alternative,
 * or -1 for a fault), its number of events and digest, and the sum over all
 * runs of their digests, wrapping.
 */
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <time.h>

#include "module.h"

static uint64_t calls, requested, live, peak;
/* Whether the counted run is going on: the counting functions keep account
 * only then, and pass every request through otherwise. */
static int counting;

/* The requested size of each live block of the counted run. */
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

static void require(int valid, const char *what) {
    if (!valid) {
        fprintf(stderr, "host: %s\n", what);
        exit(1);
    }
}

/* The digest of the events of a run, as measure.py computes it. */
static uint64_t digest, events;

static void mix(uint64_t word) {
    digest = (digest ^ word) * 1099511628211ull;
}

static uint64_t text_word(const char *data, uint64_t len) {
    if (len == 0) {
        return 0;
    }
    const unsigned char *b = (const unsigned char *)data;
    return (len << 16) | ((uint64_t)b[0] << 8) | b[len - 1];
}

enum { TICK_TICKED = 1, EMIT_DONE = 2 };

static unsigned schedule, picks;
static int tokens[3];
static const char *const results[3] = {"a!", "b!", "c!"};

void vn2_builtin_emit(const struct vn2_string *text) {
    events += 1;
    mix(EMIT_DONE);
    mix(text_word(text->data, text->len));
}

uint8_t vn2_should_cancel_root(uint64_t turn) {
    (void)turn;
    return 0;
}

uint64_t vn2_pick_turn(uint64_t ready_count) {
    require(ready_count > 0, "no ready task");
    return 0;
}

uint64_t vn2_pick_waiting(void *const *states, uint64_t count) {
    require(picks == 0 && count == 3, "a choice the schedule does not make");
    require(states[schedule] == &tokens[schedule], "the operations out of spawn order");
    picks += 1;
    return schedule;
}

static unsigned label_of(const struct vn2_string *label) {
    require(label->len == 1 && label->data[0] >= 'a' && label->data[0] <= 'c', "a label");
    return (unsigned)(label->data[0] - 'a');
}

void vn2_start_tick(struct vn2_wait_tick *request) {
    unsigned i = label_of(request->in_label);
    require(request->host_state == NULL, "a request started twice");
    request->host_state = &tokens[i];
}

void vn2_withdraw_tick(struct vn2_wait_tick *request) {
    unsigned i = label_of(request->in_label);
    require(request->host_state == &tokens[i], "a withdrawal of no request");
}

int32_t vn2_complete_tick(struct vn2_wait_tick *request) {
    const struct vn2_string *label = request->in_label;
    unsigned i = label_of(label);
    require(request->host_state == &tokens[i], "a completion of no request");
    events += 1;
    mix(TICK_TICKED);
    mix(text_word(label->data, label->len));
    mix(text_word(results[i], 2));
    if (label->cap != 0) {
        free((void *)label->data);
    }
    *request->out_0_ticked_0 = (vn2_string){.data = results[i], .len = 2, .cap = 0};
    return VN2_TICK_TICKED;
}

static int32_t run_once(int32_t (*root)(void)) {
    digest = 14695981039346656037ull;
    events = 0;
    picks = 0;
    int32_t tag = root();
    require(picks == 1, "the choice of the schedule was not made");
    return tag;
}

int main(int argc, char **argv) {
    require(argc == 3, "usage: driver SCHEDULE REPETITIONS");
    schedule = (unsigned)strtoul(argv[1], NULL, 10);
    uint64_t repetitions = strtoull(argv[2], NULL, 10);
    require(schedule < 3 && repetitions > 0, "usage: driver SCHEDULE REPETITIONS");
    int32_t (*volatile root)(void) = vn2_call_gather;

    /* A run first, as the Rust baseline makes one to grow its executor's
     * tables before its counted run. */
    run_once(root);
    counting = 1;
    int32_t tag = run_once(root);
    counting = 0;
    require(blocks == 0, "a block of the counted run is still live");
    uint64_t first_events = events, first_digest = digest;

    uint64_t sum = 0;
    struct timespec start, end;
    clock_gettime(CLOCK_MONOTONIC, &start);
    for (uint64_t r = 0; r < repetitions; r++) {
        int32_t again = run_once(root);
        require(again == tag, "another end");
        sum += digest;
    }
    clock_gettime(CLOCK_MONOTONIC, &end);
    double nanos =
        (double)(end.tv_sec - start.tv_sec) * 1e9 + (double)(end.tv_nsec - start.tv_nsec);
    printf("%.3f,%llu,%llu,%llu,%d,%llu,%llu,%llu\n", nanos / (double)repetitions,
           (unsigned long long)calls, (unsigned long long)peak, (unsigned long long)requested,
           (int)tag, (unsigned long long)first_events, (unsigned long long)first_digest,
           (unsigned long long)sum);
    return 0;
}
