#include "events.h"
#include "expect.h"
#include "module.h"

#include <sys/socket.h>
#include <sys/time.h>
#include <unistd.h>

/* Clock readings are in microseconds. The delays expected by a wait
 * are in milliseconds. -1 denotes a failed reading. */
struct step {
    int64_t micros;
    int delay;
    int fails;
};
static struct step script[8];
static int samples, waits, live, refuse, socket_waits;
static uint64_t cancellation;

uint8_t vn2_should_cancel_root(uint64_t turn) {
    return cancellation && turn == cancellation;
}

uint64_t vn2_pick_turn(uint64_t ready_count) {
    CHECK(ready_count == 1);
    return 0;
}

static int sample(struct timeval *t, void *zone) {
    CHECK(!zone && samples < 8);
    int64_t us = script[samples++].micros;
    if (us < 0)
        return -1;
    t->tv_sec = us / 1000000;
    t->tv_usec = us % 1000000;
    return 0;
}

/* A wait for timers alone ends without a report. */
static int choose(int delay) {
    CHECK(waits < 8);
    struct step step = script[waits++];
    CHECK(samples == waits && delay == step.delay);
    if (step.fails)
        return -1;
    CHECK(queue_collect(socket_waits ? 1000 : 0) == 0);
    CHECK(!!queue_ready(NULL) == socket_waits);
    return 0;
}

static void *allocate(size_t bytes) {
    if (refuse)
        return NULL;
    void *p = malloc(bytes);
    CHECK(p);
    live++;
    return p;
}

static void discard(void *p) {
    if (p) {
        CHECK(live > 0);
        live--;
        free(p);
    }
}

#define gettimeofday sample
#define queue_collect choose
#define malloc allocate
#define free discard
#include "alarm.c"
#include "wait.c"
#undef free
#undef malloc
#undef queue_collect
#undef gettimeofday

static void begin(struct vn2_wait_queue_until *r, int64_t deadline, int64_t *out) {
    *r = (struct vn2_wait_queue_until){NULL, deadline, out};
    int before = live;
    vn2_start_queue_until(r);
    CHECK(live == before + !refuse && !!r->host_state == !refuse);
    CHECK(!samples && !waits && *out == -5);
}

static void end(struct vn2_wait_queue_until *r, int64_t expected) {
    int32_t result = vn2_complete_queue_until(r);
    CHECK(!r->host_state);
    CHECK(result == (expected < 0 ? VN2_QUEUE_UNTIL_FAILED : VN2_QUEUE_UNTIL_ELAPSED));
    CHECK(*r->out_0_elapsed_0 == expected);
}

static void drop(struct vn2_wait_queue_until *r) {
    vn2_withdraw_queue_until(r);
    CHECK(!r->host_state && *r->out_0_elapsed_0 == -5);
}

static void reset(int reads, int waited) {
    CHECK(!live && samples == reads && waits == waited && !queue_alarm_first());
    samples = waits = refuse = 0;
}

static void single(int64_t at, int64_t expected, int reads, int waited) {
    int64_t out = -5;
    struct vn2_wait_queue_until r;
    begin(&r, at, &out);
    void *states[] = {r.host_state};
    CHECK(vn2_pick_waiting(states, 1) == 0);
    end(&r, expected);
    reset(reads, waited);
}

int main(void) {
    alarm(15);
    script[0] = (struct step){0, 0, 0};
    single(0, 0, 1, 0);
    single(INT64_MIN, 0, 1, 0);
    script[0] = (struct step){-1, 0, 0};
    single(10, -5, 1, 0);
    script[0] = (struct step){0, 3600000, 0};
    script[1] = (struct step){-1, 0, 0};
    single(INT64_MAX, -5, 2, 1);
    script[0] = (struct step){0, 1, 1};
    single(1, -5, 1, 1);

    /* Two early returns, as after a signal, then a clock adjustment
     * backwards. */
    script[0] = (struct step){1000, 2, 0};
    script[1] = (struct step){1001, 1, 0};
    script[2] = (struct step){2000, 1, 0};
    script[3] = (struct step){0, 3, 0};
    script[4] = (struct step){2001, 0, 0};
    single(2000001, 2001000, 5, 4);

    struct vn2_wait_queue_until a, b, c;
    int64_t x = -5, y = -5, z = -5;
    begin(&a, 5000000, &x);
    begin(&b, 1000000, &y);
    begin(&c, 1000000, &z);
    void *three[] = {a.host_state, b.host_state, c.host_state};
    script[0] = (struct step){0, 1, 0};
    script[1] = (struct step){1000, 0, 0};
    CHECK(vn2_pick_waiting(three, 3) == 1);
    CHECK(live == 3 && x == -5 && y == -5 && z == -5);
    end(&b, 1000000);
    drop(&c);
    drop(&a);
    reset(2, 1);

    int pair[2];
    CHECK(socketpair(AF_UNIX, SOCK_STREAM, 0, pair) == 0 && write(pair[1], "x", 1) == 1);
    struct queue_socket input;
    queue_socket_open(&input, pair[0]);
    void *socket_state = queue_expect_bytes(&input);
    CHECK(socket_state == &input.bytes);
    socket_waits = 1;
    begin(&a, 9000000, &x);
    void *both[] = {a.host_state, socket_state};
    script[0] = (struct step){1, 9, 0};
    script[1] = (struct step){8999, 0, 0};
    CHECK(vn2_pick_waiting(both, 2) == 1 && !queue_ready(NULL));
    drop(&a);
    reset(2, 1);
    /* A timer that is due goes before a socket with an answer. */
    CHECK(queue_collect(1000) == 0 && queue_ready(NULL) == socket_state);
    begin(&a, 3000000, &x);
    void *again[] = {socket_state, a.host_state};
    script[0] = (struct step){3000, 0, 0};
    CHECK(vn2_pick_waiting(again, 2) == 1 && queue_ready(NULL) == socket_state);
    end(&a, 3000000);
    reset(1, 0);

    refuse = 1;
    begin(&b, 10, &z);
    void *nil[] = {socket_state, b.host_state};
    CHECK(vn2_pick_waiting(nil, 2) == 1);
    end(&b, -5);
    reset(0, 0);
    refuse = 1;
    begin(&b, 10, &z);
    refuse = 0;
    void *failed[] = {socket_state, b.host_state};
    CHECK(vn2_pick_waiting(failed, 2) == 1);
    end(&b, -5);
    reset(0, 0);
    /* A wait that the system fails completes the first operation. */
    queue_settle(&input.bytes);
    begin(&c, 100, &z);
    void *shortage[] = {c.host_state, socket_state};
    script[0] = (struct step){0, 1, 1};
    CHECK(vn2_pick_waiting(shortage, 2) == 0);
    end(&c, -5);
    reset(1, 1);
    CHECK(close(pair[0]) == 0 && close(pair[1]) == 0);
    socket_waits = 0;

    void *listener;
    uint16_t port;
    CHECK(vn2_ext_queue_listen(0, &listener, &port) == VN2_QUEUE_LISTEN_LISTENING);
    const void *socket = listener;
    script[0] = (struct step){60, 0, 0};
    CHECK(vn2_call_wait(&socket, 50000, &z) == VN2_WAIT_ELAPSED && z == 60000);
    reset(1, 0);
    cancellation = 2;
    CHECK(vn2_call_wait(&socket, 70000, &z) == VN2_WAIT_CANCELLED && z == 60000);
    reset(0, 0);
    CHECK(vn2_ext_queue_unlisten(listener) == VN2_QUEUE_UNLISTEN_CLOSED);
    puts("six single waits, six groups and two listener races");
    return 0;
}
