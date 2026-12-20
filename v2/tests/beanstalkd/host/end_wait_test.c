#ifndef _GNU_SOURCE
#define _GNU_SOURCE
#endif
#include "connection.h"
#include "expect.h"
#include "module.h"
#include "../../settings/host/loopback/signals.h"

#include <errno.h>
#include <fcntl.h>
#include <poll.h>
#include <signal.h>
#include <string.h>
#include <sys/socket.h>
#include <unistd.h>

uint8_t vn2_should_cancel_root(uint64_t turn) {
    (void)turn;
    return 0;
}

uint64_t vn2_pick_turn(uint64_t ready_count) {
    CHECK(ready_count == 1);
    return 0;
}

static int live, refuse;

static void *storage(size_t n) {
    if (refuse)
        return NULL;
    void *p = malloc(n);
    CHECK(p);
    live++;
    return p;
}

static void discard(void *p) {
    CHECK(p && live > 0);
    live--;
    free(p);
}

#ifndef POLLRDHUP
#include <sys/event.h>
static int descriptors, deny;
static int create_queue(void) {
    if (deny == 1)
        return -1;
    int k = kqueue();
    CHECK(k >= 0);
    descriptors++;
    return k;
}

static int release_queue(int k) {
    CHECK(k >= 0 && descriptors > 0);
    descriptors--;
    return close(k);
}

static int set_flags(int k, int op, int flags) {
    CHECK(op == F_SETFD && flags == FD_CLOEXEC);
    if (deny == 2)
        return -1;
    return fcntl(k, op, flags);
}

static int event(int k, const struct kevent *changes, int n, struct kevent *events,
                 int count, const struct timespec *timeout) {
    if (deny == 3 && n) {
        errno = EINVAL;
        return -1;
    }
    if (deny == 4 && !n) {
        deny = 0;
        errno = EINTR;
        return -1;
    }
    return kevent(k, changes, n, events, count, timeout);
}
#define kqueue create_queue
#define close release_queue
#define fcntl set_flags
#define kevent(...) event(__VA_ARGS__)
#endif

#define malloc storage
#define free discard
#include "hangup.c"
#undef malloc
#undef free
#ifndef POLLRDHUP
#undef kqueue
#undef close
#undef fcntl
#undef kevent
#endif

static void retired(struct vn2_wait_queue_hangup *r) {
    CHECK(!r->host_state && !live);
#ifndef POLLRDHUP
    CHECK(!descriptors);
#endif
}

static void start(struct vn2_wait_queue_hangup *r, int ready) {
    vn2_start_queue_hangup(r);
    CHECK(r->host_state && live == 1);
    struct pollfd p = *(struct pollfd *)r->host_state;
#ifdef POLLRDHUP
    CHECK(p.fd == queue_fd(*r->in_connection) && p.events == POLLRDHUP);
#else
    CHECK(p.fd != queue_fd(*r->in_connection) && p.events == POLLIN);
    CHECK(descriptors == 1 && (fcntl(p.fd, F_GETFD) & FD_CLOEXEC));
#endif
    CHECK(p.revents == 0);
    CHECK(poll(&p, 1, ready ? 1000 : 0) == ready);
}

static void watch(int queued) {
    int pair[2];
    CHECK(socketpair(AF_UNIX, SOCK_STREAM, 0, pair) == 0);
    void *link = queue_adopt(pair[0]);
    CHECK(link);
    const void *borrow = link;
    struct vn2_wait_queue_hangup r = {NULL, &borrow};
    const char command[] = "list-tube-used\r\n";
    if (queued)
        CHECK(write(pair[1], command, sizeof command) == (ssize_t)sizeof command);
    start(&r, 0);
    vn2_withdraw_queue_hangup(&r);
    retired(&r);

    start(&r, 0);
    CHECK(vn2_complete_queue_hangup(&r) == VN2_QUEUE_HANGUP_FAILED);
    retired(&r);
    refuse = 1;
    vn2_start_queue_hangup(&r);
    CHECK(vn2_complete_queue_hangup(&r) == VN2_QUEUE_HANGUP_FAILED);
    retired(&r);
    refuse = 0;
#ifndef POLLRDHUP
    for (deny = 1; deny <= 3; deny++) {
        vn2_start_queue_hangup(&r);
        CHECK(!r.host_state);
        CHECK(vn2_complete_queue_hangup(&r) == VN2_QUEUE_HANGUP_FAILED);
        retired(&r);
    }
    deny = 0;
#endif

    start(&r, 0);
    CHECK(shutdown(pair[1], SHUT_WR) == 0);
    struct pollfd p = *(struct pollfd *)r.host_state;
    CHECK(poll(&p, 1, 1000) == 1);
    vn2_withdraw_queue_hangup(&r);
    retired(&r);
    start(&r, 1);
#ifndef POLLRDHUP
    deny = 4;
#endif
    CHECK(vn2_complete_queue_hangup(&r) == VN2_QUEUE_HANGUP_CLOSED);
    retired(&r);
    char bytes[sizeof command];
    if (queued) {
        CHECK(read(pair[0], bytes, sizeof bytes) == (ssize_t)sizeof bytes);
        CHECK(!memcmp(bytes, command, sizeof bytes));
    }
    CHECK(read(pair[0], bytes, sizeof bytes) == 0);
    CHECK(write(pair[0], "ok", 2) == 2);
    CHECK(read(pair[1], bytes, 2) == 2 && !memcmp(bytes, "ok", 2));

    CHECK(loopback_signals_install() == 0);
    start(&r, 1);
    CHECK(raise(SIGTERM) == 0);
    CHECK(vn2_complete_queue_hangup(&r) == VN2_QUEUE_HANGUP_CANCELLED);
    retired(&r);
    CHECK(loopback_signals_restore() == 0);
    CHECK(vn2_ext_queue_close(link) == VN2_QUEUE_CLOSE_CLOSED);
    CHECK(close(pair[1]) == 0);
}

int main(void) {
    alarm(10);
    watch(0);
    watch(1);
    int pair[2];
    CHECK(socketpair(AF_UNIX, SOCK_STREAM, 0, pair) == 0);
    void *link = queue_adopt(pair[0]);
    CHECK(link && close(pair[1]) == 0);
    uint8_t code = 9;
    CHECK(vn2_call_observe(link, &code) == VN2_OBSERVE_CLOSED && code == 0);
    CHECK(!live);
    puts("two half closes, retained input and one complete close");
    return 0;
}
