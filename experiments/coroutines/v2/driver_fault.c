/* The host of the compiled Villanelle v2 specimens fault.rails and
 * nested-fault.rails, which have the same host: it times REPETITIONS runs of
 * the root `startup`, each a call through a pointer the compiler cannot see
 * through, with one schedule of the host.
 *
 * Usage: driver SCHEDULE REPETITIONS
 * SCHEDULE is the index of a directive of the specimen, whose host this one
 * plays: 0 completes the tick of the member `step` first, with "one!", and
 * then the pause of the member `failing`, which then faults (`waiting [0, 0]`);
 * 1 completes the pause first, so `failing` faults while the tick is pending,
 * and the tick is withdrawn with no event (`waiting [1]`). The ready task is
 * the first the module offers. Each event is hashed as it happens, as
 * measure.py and coroutines.rs hash it. A separate run, outside the timer and
 * after a first run, counts the allocations of one run, as in driver_sets.c.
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

enum { EMIT_DONE = 1, TICK_TICKED = 2, PAUSE_RESUMED = 3 };

static unsigned schedule, picks, ticks, pauses, withdrawals;
static int tick_token, pause_token;
static const uint64_t choices[2][2] = {{0, 0}, {1}};
static const unsigned choice_count[2] = {2, 1};
static const char result[] = "one!";
static const char message[] = "sibling failed";

void vn2_builtin_emit(const struct vn2_string *text) {
    events += 1;
    mix(EMIT_DONE);
    mix(text_word(text->data, text->len));
}

uint64_t vn2_pick_turn(uint64_t ready_count) {
    require(ready_count > 0, "no ready task");
    return 0;
}

uint64_t vn2_pick_waiting(void *const *states, uint64_t count) {
    require(picks < choice_count[schedule], "a choice the schedule does not make");
    uint64_t index = choices[schedule][picks];
    require(index < count, "a choice out of range");
    /* In the order the operations started: the tick of `step`, spawned
     * first, and then the pause of `failing`. */
    require(states[0] == (tick_token ? (void *)&tick_token : (void *)&pause_token),
            "the operations out of order");
    picks += 1;
    return index;
}

static void check_label(const struct vn2_string *label) {
    require(label->len == 3 && memcmp(label->data, "one", 3) == 0, "a label");
}

void vn2_start_tick(struct vn2_wait_tick *request) {
    check_label(request->in_label);
    require(request->host_state == NULL && !tick_token, "a request started twice");
    tick_token = 1;
    request->host_state = &tick_token;
}

void vn2_withdraw_tick(struct vn2_wait_tick *request) {
    check_label(request->in_label);
    require(request->host_state == &tick_token, "a withdrawal of no request");
    tick_token = 0;
    withdrawals += 1;
}

int32_t vn2_complete_tick(struct vn2_wait_tick *request) {
    const struct vn2_string *label = request->in_label;
    check_label(label);
    require(request->host_state == &tick_token, "a completion of no request");
    tick_token = 0;
    ticks += 1;
    events += 1;
    mix(TICK_TICKED);
    mix(text_word(label->data, label->len));
    mix(text_word(result, 4));
    if (label->cap != 0) {
        free((void *)label->data);
    }
    *request->out_0_ticked_0 = (vn2_string){.data = result, .len = 4, .cap = 0};
    return VN2_TICK_TICKED;
}

void vn2_start_pause(struct vn2_wait_pause *request) {
    require(request->host_state == NULL && !pause_token, "a request started twice");
    pause_token = 1;
    request->host_state = &pause_token;
}

void vn2_withdraw_pause(struct vn2_wait_pause *request) {
    (void)request;
    require(0, "a withdrawal of the pause, which no schedule stops");
}

int32_t vn2_complete_pause(struct vn2_wait_pause *request) {
    require(request->host_state == &pause_token, "a completion of no request");
    pause_token = 0;
    pauses += 1;
    events += 1;
    mix(PAUSE_RESUMED);
    return VN2_PAUSE_RESUMED;
}

static int32_t run_once(int32_t (*root)(vn2_string *)) {
    digest = 14695981039346656037ull;
    events = 0;
    picks = ticks = pauses = withdrawals = 0;
    vn2_string fault;
    int32_t tag = root(&fault);
    require(picks == choice_count[schedule] && pauses == 1 && ticks == 1 - schedule &&
                withdrawals == schedule,
            "the schedule was not followed");
    require(!tick_token && !pause_token, "a request left pending");
    require(tag == VN2_FAULT && fault.len == sizeof message - 1 &&
                memcmp(fault.data, message, fault.len) == 0,
            "another fault");
    if (fault.cap != 0) {
        free((void *)fault.data);
    }
    return tag;
}

int main(int argc, char **argv) {
    require(argc == 3, "usage: driver SCHEDULE REPETITIONS");
    schedule = (unsigned)strtoul(argv[1], NULL, 10);
    uint64_t repetitions = strtoull(argv[2], NULL, 10);
    require(schedule < 2 && repetitions > 0, "usage: driver SCHEDULE REPETITIONS");
    int32_t (*volatile root)(vn2_string *) = vn2_call_startup;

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
