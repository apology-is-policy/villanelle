#ifndef _GNU_SOURCE
#define _GNU_SOURCE
#endif
#include "connection.h"
#include "expect.h"
#include "module.h"

#include <errno.h>
#include <fcntl.h>
#include <signal.h>
#include <string.h>
#include <sys/socket.h>
#include <unistd.h>

/* Count calls around the real hosts. The scheduler still chooses
 * the winner from the descriptors and the wall clock. */
#define vn2_start_queue_hangup start_watch
#define vn2_withdraw_queue_hangup stop_watch
#define vn2_complete_queue_hangup finish_watch
#define vn2_start_queue_until start_timer
#define vn2_withdraw_queue_until stop_timer
#define vn2_complete_queue_until finish_timer
#define vn2_pick_waiting choose
#include "hangup.c"
#include "alarm.c"
#include "wait.c"
#undef vn2_start_queue_hangup
#undef vn2_withdraw_queue_hangup
#undef vn2_complete_queue_hangup
#undef vn2_start_queue_until
#undef vn2_withdraw_queue_until
#undef vn2_complete_queue_until
#undef vn2_pick_waiting

static int peer, stream, signal_stop, starts, completions, withdrawals, picks;
static int64_t deadline;

uint8_t vn2_should_cancel_root(uint64_t turn) {
    (void)turn;
    return 0;
}

uint64_t vn2_pick_turn(uint64_t count) {
    CHECK(count == 1);
    return 0;
}

void vn2_start_queue_hangup(struct vn2_wait_queue_hangup *r) {
    CHECK(!starts && queue_fd(*r->in_connection) == stream);
    starts = 1;
    start_watch(r);
    CHECK(r->host_state);
}

void vn2_start_queue_until(struct vn2_wait_queue_until *r) {
    CHECK(starts == 1 && deadline && r->in_deadline == deadline);
    starts = 3;
    start_timer(r);
    CHECK(r->host_state);
}

int32_t vn2_complete_queue_hangup(struct vn2_wait_queue_hangup *r) {
    CHECK(!completions && !withdrawals);
    completions = 1;
    int32_t result = finish_watch(r);
    CHECK(!r->host_state);
    return result;
}

int32_t vn2_complete_queue_until(struct vn2_wait_queue_until *r) {
    CHECK(!completions && !withdrawals);
    completions = 2;
    int32_t result = finish_timer(r);
    CHECK(!r->host_state);
    return result;
}

void vn2_withdraw_queue_hangup(struct vn2_wait_queue_hangup *r) {
    CHECK(!withdrawals && completions == 2);
    withdrawals = 1;
    stop_watch(r);
    CHECK(!r->host_state);
}

void vn2_withdraw_queue_until(struct vn2_wait_queue_until *r) {
    CHECK(!withdrawals && completions == 1);
    withdrawals = 2;
    stop_timer(r);
    CHECK(!r->host_state);
}

uint64_t vn2_pick_waiting(void *const *states, uint64_t count) {
    CHECK(++picks == 1 && count == (deadline ? 2 : 1));
    const struct queue_event *watch = states[0];
    CHECK(watch->socket && watch->socket->fd == stream);
    if (deadline)
        CHECK(((struct queue_alarm *)states[1])->deadline == deadline);
    /* Unread input alone cannot complete the wait. */
    CHECK(queue_collect(0) == 0 && !queue_ready(NULL));
    if (signal_stop)
        CHECK(raise(SIGTERM) == 0);
    else if (!deadline || deadline == INT64_MAX)
        CHECK(shutdown(peer, SHUT_WR) == 0);
    uint64_t selected = choose(states, count);
    char bytes[4];
    CHECK(recv(stream, bytes, 4, MSG_PEEK) == 4 && !memcmp(bytes, "next", 4));
    return selected;
}

static void trial(uint8_t timer, uint8_t mode, int stop, uint8_t expected) {
    int pair[2];
    CHECK(socketpair(AF_UNIX, SOCK_STREAM, 0, pair) == 0);
    stream = pair[0];
    peer = pair[1];
    void *link = queue_adopt(stream);
    CHECK(link && write(peer, "next", 4) == 4);
    signal_stop = stop;
    if (stop)
        CHECK(loopback_signals_install() == 0);
    static const int64_t deadlines[] = {0, 71, 33, 33, INT64_MAX};
    deadline = deadlines[timer];
    starts = completions = withdrawals = picks = 0;
    uint8_t code = 99;
    vn2_vec data = {0};
    CHECK(vn2_call_observe(link, timer, mode, &code, &data) == VN2_OBSERVE_CLOSED);
    CHECK(code == expected);
    if (mode == 2) {
        CHECK(!data.len);
    } else {
        unsigned char want[] = {mode ? 17 : 29, 0, 255};
        CHECK(data.len == 3 && !memcmp(data.data, want, 3));
    }
    free(vn2_vec_storage(&data, 1));
    if (mode) {
        CHECK(!starts && !picks && !completions && !withdrawals);
    } else {
        CHECK(picks == 1 && starts == (timer ? 3 : 1));
        CHECK(completions == (expected == 2 || stop ? 1 : 2));
        CHECK(withdrawals == (starts ^ completions));
    }
    CHECK(fcntl(stream, F_GETFD) < 0 && errno == EBADF);
    if (stop)
        CHECK(loopback_signals_restore() == 0);
    CHECK(close(peer) == 0);
}

int main(void) {
    alarm(10);
    const uint8_t result[] = {2, 4, 3, 4, 2};
    for (uint8_t timer = 0; timer < 5; ++timer) {
        trial(timer, 1, 0, 0);
        trial(timer, 2, 0, 1);
        trial(timer, 0, 0, result[timer]);
        trial(timer, 0, 1, 6);
    }
    puts("ten ready links, two half closes, three timers and five stops");
    return 0;
}
