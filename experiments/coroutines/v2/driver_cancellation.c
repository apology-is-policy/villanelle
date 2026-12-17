/* The host of the compiled Villanelle v2 specimen cancellation.rails: it
 * times REPETITIONS runs of the root `main`, each a call through a pointer
 * the compiler cannot see through, with one schedule of the host.
 *
 * Usage: driver SCHEDULE REPETITIONS
 * SCHEDULE is the index of a directive of cancellation.rails, whose host
 * this one plays: `scripts` below holds, for each, the answers of `open`,
 * `receive`, `close` and `decode_utf8` in the order they are asked for, and
 * the host's choices of the operation that completes. A handle is the number
 * of its `open`; the bytes and the text the host gives are static, so
 * nothing frees them. The ready task is the first the module offers. Each
 * event is hashed as it happens, as measure.py and coroutines.rs hash it. A
 * separate run, outside the timer and after a first run, counts the
 * allocations of one run, as in
 * driver_sets.c.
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

enum {
    OPEN_OPENED = 1,
    OPEN_NOT_FOUND = 2,
    OPEN_DENIED = 3,
    RECEIVE_DATA = 4,
    RECEIVE_CLOSED = 5,
    RECEIVE_FAILED = 6,
    CLOSE_CLOSED = 7,
    CLOSE_FAILED = 8,
    EMIT_DONE = 9,
    HANDLE_RELEASE = 10
};

/* An answer of the host: its alternative, a number (a handle, an error) and
 * bytes (data, text). */
typedef struct {
    int32_t tag;
    uint32_t value;
    const char *bytes;
    uint64_t len;
} answer;

typedef struct {
    answer open[2], receive[2], close[2], decode;
    unsigned opens, receives, closes, decodes;
    uint64_t waiting[2];
    unsigned waits;
} script;

#define OPENED(n) {VN2_OPEN_OPENED, n, NULL, 0}
#define DATA(s) {VN2_RECEIVE_DATA, 0, s, sizeof s - 1}
#define CLOSED {VN2_CLOSE_CLOSED, 0, NULL, 0}
#define TEXT(s) {VN2_DECODE_UTF8_TEXT, 0, s, sizeof s - 1}
#define BOTH_OPEN {OPENED(1), OPENED(2)}
#define BOTH_CLOSED {CLOSED, CLOSED}

/* The directives of cancellation.rails, in order. */
static const script scripts[] = {
    {BOTH_OPEN, {DATA("hi")}, BOTH_CLOSED, TEXT("hi"), 2, 1, 2, 1, {0}, 1},
    {BOTH_OPEN, {DATA("b"), DATA("hi")}, BOTH_CLOSED, TEXT("hi"), 2, 2, 2, 1, {1, 0}, 2},
    {BOTH_OPEN, {{VN2_RECEIVE_CLOSED, 0, NULL, 0}, DATA("b")}, BOTH_CLOSED, TEXT("b"), 2, 2, 2, 1,
     {0, 0}, 2},
    {BOTH_OPEN, {{VN2_RECEIVE_FAILED, 5, NULL, 0}, {VN2_RECEIVE_CLOSED, 0, NULL, 0}},
     BOTH_CLOSED, {0, 0, NULL, 0}, 2, 2, 2, 0, {0, 0}, 2},
    {BOTH_OPEN, {DATA("\xff")}, BOTH_CLOSED, {VN2_DECODE_UTF8_INVALID, 0, NULL, 0}, 2, 1, 2, 1,
     {0}, 1},
    {BOTH_OPEN, {DATA("hi")}, {{VN2_CLOSE_FAILED, 9, NULL, 0}, CLOSED}, {0, 0, NULL, 0}, 2, 1, 2,
     0, {0}, 1},
    {BOTH_OPEN, {DATA("hi")}, {CLOSED, {VN2_CLOSE_FAILED, 9, NULL, 0}}, {0, 0, NULL, 0}, 2, 1, 2,
     0, {0}, 1},
    {BOTH_OPEN, {DATA("hi")}, {{VN2_CLOSE_FAILED, 8, NULL, 0}, {VN2_CLOSE_FAILED, 9, NULL, 0}},
     {0, 0, NULL, 0}, 2, 1, 2, 0, {0}, 1},
    {{OPENED(1), {VN2_OPEN_NOT_FOUND, 0, NULL, 0}}, {{0}}, {CLOSED}, {0, 0, NULL, 0}, 2, 0, 1, 0,
     {0}, 0},
    {{OPENED(1), {VN2_OPEN_DENIED, 0, NULL, 0}}, {{0}}, {{VN2_CLOSE_FAILED, 7, NULL, 0}},
     {0, 0, NULL, 0}, 2, 0, 1, 0, {0}, 0},
    {{{VN2_OPEN_DENIED, 0, NULL, 0}}, {{0}}, {{0}}, {0, 0, NULL, 0}, 1, 0, 0, 0, {0}, 0},
};
enum { SCRIPTS = sizeof scripts / sizeof scripts[0] };

static const script *now;
static unsigned opens, receives, closes, decodes, waits, open_handles;
static struct vn2_wait_receive *pending[3];

void vn2_builtin_emit(const struct vn2_string *text) {
    events += 1;
    mix(EMIT_DONE);
    mix(text_word(text->data, text->len));
}

void vn2_release_handle(void *handle) {
    uintptr_t h = (uintptr_t)handle;
    require(h >= 1 && h <= 2 && (open_handles & (1u << h)), "a release of no open handle");
    open_handles &= ~(1u << h);
    events += 1;
    mix(HANDLE_RELEASE);
    mix(h);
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
    require(waits < now->waits, "a choice the schedule does not make");
    uint64_t index = now->waiting[waits++];
    require(index < count, "a choice out of range");
    /* The readers in spawn order: the reader of the primary handle first. */
    for (uint64_t i = 1; i < count; i++) {
        require((uintptr_t)states[i - 1] < (uintptr_t)states[i], "the operations out of order");
    }
    return index;
}

int32_t vn2_ext_open(const struct vn2_string *name, void **out_0_opened_0) {
    require(opens < now->opens, "an open the schedule does not answer");
    answer a = now->open[opens++];
    events += 1;
    if (a.tag == VN2_OPEN_OPENED) {
        mix(OPEN_OPENED);
        mix(text_word(name->data, name->len));
        mix(a.value);
        open_handles |= 1u << a.value;
        *out_0_opened_0 = (void *)(uintptr_t)a.value;
    } else {
        mix(a.tag == VN2_OPEN_NOT_FOUND ? OPEN_NOT_FOUND : OPEN_DENIED);
        mix(text_word(name->data, name->len));
    }
    if (name->cap != 0) {
        free((void *)name->data);
    }
    return a.tag;
}

int32_t vn2_ext_close(void *h, uint32_t *out_1_failed_0) {
    uintptr_t handle = (uintptr_t)h;
    require(handle >= 1 && handle <= 2 && (open_handles & (1u << handle)), "a close of no handle");
    require(closes < now->closes, "a close the schedule does not answer");
    answer a = now->close[closes++];
    open_handles &= ~(1u << handle);
    events += 1;
    if (a.tag == VN2_CLOSE_CLOSED) {
        mix(CLOSE_CLOSED);
        mix(handle);
    } else {
        mix(CLOSE_FAILED);
        mix(handle);
        mix(a.value);
        *out_1_failed_0 = a.value;
    }
    return a.tag;
}

int32_t vn2_ext_decode_utf8(const struct vn2_vec *data, struct vn2_string *out_0_text_0) {
    require(decodes < now->decodes, "a decode the schedule does not answer");
    answer a = now->decode;
    decodes += 1;
    if (data->cap != 0) {
        free(data->data);
    }
    if (a.tag == VN2_DECODE_UTF8_TEXT) {
        *out_0_text_0 = (vn2_string){.data = a.bytes, .len = a.len, .cap = 0};
    }
    return a.tag;
}

static uintptr_t handle_of(struct vn2_wait_receive *request) {
    uintptr_t h = (uintptr_t)*request->in_input;
    require(h >= 1 && h <= 2 && (open_handles & (1u << h)), "a receive from no open handle");
    return h;
}

void vn2_start_receive(struct vn2_wait_receive *request) {
    uintptr_t h = handle_of(request);
    require(request->host_state == NULL && pending[h] == NULL, "a request started twice");
    pending[h] = request;
    /* The handle orders the readers' requests in vn2_pick_waiting. */
    request->host_state = (void *)h;
}

void vn2_withdraw_receive(struct vn2_wait_receive *request) {
    uintptr_t h = handle_of(request);
    require(pending[h] == request, "a withdrawal of no request");
    pending[h] = NULL;
}

int32_t vn2_complete_receive(struct vn2_wait_receive *request) {
    uintptr_t h = handle_of(request);
    require(pending[h] == request, "a completion of no request");
    require(receives < now->receives, "a receive the schedule does not answer");
    pending[h] = NULL;
    answer a = now->receive[receives++];
    events += 1;
    if (a.tag == VN2_RECEIVE_DATA) {
        mix(RECEIVE_DATA);
        mix(h);
        mix(text_word(a.bytes, a.len));
        *request->out_0_data_0 = (vn2_vec){.data = (void *)a.bytes, .len = a.len, .cap = 0};
    } else if (a.tag == VN2_RECEIVE_CLOSED) {
        mix(RECEIVE_CLOSED);
        mix(h);
    } else {
        mix(RECEIVE_FAILED);
        mix(h);
        mix(a.value);
        *request->out_2_failed_0 = a.value;
    }
    return a.tag;
}

static int32_t run_once(int32_t (*root)(void)) {
    digest = 14695981039346656037ull;
    events = 0;
    opens = receives = closes = decodes = waits = 0;
    int32_t tag = root();
    require(opens == now->opens && receives == now->receives && closes == now->closes &&
                decodes == now->decodes && waits == now->waits,
            "the schedule was not followed");
    require(open_handles == 0 && !pending[1] && !pending[2], "a handle or a request left open");
    return tag;
}

int main(int argc, char **argv) {
    require(argc == 3, "usage: driver SCHEDULE REPETITIONS");
    unsigned schedule = (unsigned)strtoul(argv[1], NULL, 10);
    uint64_t repetitions = strtoull(argv[2], NULL, 10);
    require(schedule < SCRIPTS && repetitions > 0, "usage: driver SCHEDULE REPETITIONS");
    now = &scripts[schedule];
    int32_t (*volatile root)(void) = vn2_call_main;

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
