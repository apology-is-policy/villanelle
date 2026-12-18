#include "expect.h"
#include "module.h"

#include <errno.h>
#include <poll.h>
#include <sys/time.h>
#include <unistd.h>

/* Clock readings are in microseconds. The delays expected by poll
 * are in milliseconds. -1 denotes a failed reading. */
struct step {
    int64_t micros;
    int delay;
    int error;
};
static struct step script[8];
static int samples, polls, live, refuse;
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

static int choose(struct pollfd *fds, nfds_t n, int delay) {
    CHECK(n > 0 && polls < 8);
    struct step step = script[polls++];
    CHECK(samples == polls && delay == step.delay);
    if (step.error) {
        errno = step.error;
        return -1;
    }
    for (nfds_t i = 0; i < n; i++) {
        CHECK(!fds[i].revents);
        if (fds[i].fd == 42) {
            CHECK(fds[i].events == POLLIN);
            fds[i].revents = POLLIN;
            return 1;
        }
        CHECK(fds[i].fd == -1 && !fds[i].events);
    }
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
#define poll choose
#define malloc allocate
#define free discard
#include "alarm.c"
#include "wait.c"
#undef free
#undef malloc
#undef poll
#undef gettimeofday

static void begin(struct vn2_wait_queue_until *r, int64_t deadline, int64_t *out) {
    *r = (struct vn2_wait_queue_until){NULL, deadline, out};
    int before = live;
    vn2_start_queue_until(r);
    CHECK(live == before + !refuse && !!r->host_state == !refuse);
    CHECK(!samples && !polls && *out == -5);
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

static void reset(int reads, int waits) {
    CHECK(!live && samples == reads && polls == waits);
    samples = polls = refuse = 0;
}

static void single(int64_t at, int64_t expected, int reads, int waits) {
    int64_t out = -5;
    struct vn2_wait_queue_until r;
    begin(&r, at, &out);
    void *states[] = {r.host_state};
    CHECK(vn2_pick_waiting(states, 1) == 0);
    end(&r, expected);
    reset(reads, waits);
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
    script[0] = (struct step){0, 1, EINVAL};
    single(1, -5, 1, 1);

    /* A signal, an early return, then a clock adjustment backwards. */
    script[0] = (struct step){1000, 2, EINTR};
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

    struct pollfd input = {42, POLLIN, 0};
    begin(&a, 9000000, &x);
    void *both[] = {a.host_state, &input};
    script[0] = (struct step){1, 9, 0};
    CHECK(vn2_pick_waiting(both, 2) == 1 && !input.revents);
    drop(&a);
    reset(1, 1);
    begin(&a, 3000000, &x);
    void *again[] = {&input, a.host_state};
    script[0] = (struct step){3000, 0, 0};
    CHECK(vn2_pick_waiting(again, 2) == 1 && !input.revents);
    end(&a, 3000000);
    reset(1, 0);

    refuse = 1;
    begin(&b, 10, &z);
    void *nil[] = {&input, b.host_state};
    CHECK(vn2_pick_waiting(nil, 2) == 1);
    end(&b, -5);
    reset(0, 0);
    refuse = 1;
    begin(&b, 10, &z);
    refuse = 0;
    void *failed[] = {&input, b.host_state};
    CHECK(vn2_pick_waiting(failed, 2) == 1);
    end(&b, -5);
    reset(0, 0);
    begin(&c, 100, &z);
    void *shortage[] = {c.host_state, &input};
    refuse = 1;
    CHECK(vn2_pick_waiting(shortage, 2) == 0);
    end(&c, -5);
    reset(0, 0);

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
