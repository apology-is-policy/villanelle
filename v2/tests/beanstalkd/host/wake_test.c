#include "../../settings/host/loopback/signals.h"
#include "alarm.h"
#include "connection.h"
#include "expect.h"
#include "module.h"

#include <errno.h>
#include <signal.h>
#include <sys/socket.h>
#include <unistd.h>

static int signum, peer, timed, calls;
static enum { LATCHED, BEFORE, INTERRUPTED, WITH_INPUT, ORDINARY } when;

uint8_t vn2_should_cancel_root(uint64_t turn) {
    (void)turn;
    return loopback_signals_cancelled();
}

uint64_t vn2_pick_turn(uint64_t count) {
    CHECK(count > 0);
    return 0;
}

static int choose(struct pollfd *fds, nfds_t n, int delay) {
    CHECK(++calls == 1 && when != LATCHED);
    int pipe_fd = loopback_signals_fd();
    CHECK(n == (nfds_t)(1 + timed + (pipe_fd >= 0)));
    CHECK(fds[timed].events == POLLIN && fds[timed].fd >= 0);
    CHECK(delay == (timed ? 3600000 : -1));
    if (timed)
        CHECK(fds[0].fd == -1);
    if (when != ORDINARY) {
        CHECK(pipe_fd >= 0 && fds[n - 1].fd == pipe_fd);
        CHECK(fds[n - 1].events == POLLIN && !fds[n - 1].revents);
        CHECK(!loopback_signals_cancelled() && raise(signum) == 0);
        if (when == INTERRUPTED) {
            errno = EINTR;
            return -1;
        }
    }
    if (when == WITH_INPUT || when == ORDINARY)
        CHECK(write(peer, "s", 1) == 1);
    /* Observe the readiness that a blocking poll would see without
     * hanging a regression test if the wakeup is lost. */
    int result = poll(fds, n, 0);
    CHECK(result == (when == WITH_INPUT ? 2 : 1));
    if (when != ORDINARY)
        CHECK(fds[n - 1].revents & POLLIN);
    return result;
}

#define poll choose
#include "wait.c"
#undef poll

static void run(void) {
    int pair[2];
    CHECK(socketpair(AF_UNIX, SOCK_STREAM, 0, pair) == 0);
    peer = pair[1];
    void *connection = queue_adopt(pair[0]);
    CHECK(connection);
    const void *borrow = connection;
    vn2_vec input = {0};
    struct vn2_wait_queue_read req = {NULL, &borrow, 1, &input};
    int64_t stamp = -1;
    struct vn2_wait_queue_until timer = {NULL, INT64_MAX, &stamp};
    vn2_start_queue_read(&req);
    if (timed)
        vn2_start_queue_until(&timer);
    void *states[] = {timer.host_state, req.host_state};
    CHECK(loopback_signals_install() == 0);
    if (when == LATCHED)
        CHECK(raise(signum) == 0);
    calls = 0;
    void **first = states + (1 - timed);
    CHECK(vn2_pick_waiting(first, 1 + timed) == 0);
    CHECK(calls == (when != LATCHED));
    CHECK(states[0] == timer.host_state && states[1] == req.host_state);
    if (timed) {
        CHECK(((struct queue_alarm *)timer.host_state)->observed == -1);
        CHECK(vn2_complete_queue_until(&timer) == VN2_QUEUE_UNTIL_CANCELLED && stamp == -1);
        vn2_withdraw_queue_read(&req);
    } else {
        CHECK(vn2_complete_queue_read(&req) == VN2_QUEUE_READ_CANCELLED);
    }
    CHECK(!req.host_state && !timer.host_state && !input.data);
    CHECK(loopback_signals_restore() == 0 && loopback_signals_fd() == -1);
    if (when == WITH_INPUT) {
        char c;
        CHECK(read(pair[0], &c, 1) == 1 && c == 's');
    }
    /* Exercise the same wait after uninstalling the handlers. */
    when = ORDINARY;
    calls = 0;
    vn2_start_queue_read(&req);
    if (timed)
        vn2_start_queue_until(&timer);
    states[0] = timer.host_state;
    states[1] = req.host_state;
    CHECK(vn2_pick_waiting(first, 1 + timed) == (uint64_t)timed && calls == 1);
    CHECK(vn2_complete_queue_read(&req) == VN2_QUEUE_READ_RECEIVED);
    CHECK(input.len == 1 && *(char *)input.data == 's');
    free(input.data);
    if (timed)
        vn2_withdraw_queue_until(&timer);
    vn2_release_queue_connection(connection);
    CHECK(close(peer) == 0);
}

int main(void) {
    alarm(10);
    int signals[] = {SIGINT, SIGTERM};
    for (int i = 0; i < 2; i++) {
        signum = signals[i];
        for (timed = 0; timed < 2; timed++)
            for (int point = LATCHED; point < ORDINARY; point++) {
                when = point;
                run();
            }
    }
    puts("two stop signals at four poll boundaries with and without a timer");
}
