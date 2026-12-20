#ifndef _GNU_SOURCE
#define _GNU_SOURCE
#endif
#include "../../settings/host/loopback/signals.h"
#include "connection.h"
#include "module.h"

#include <errno.h>
#include <poll.h>
#include <stdlib.h>
#include <unistd.h>

#ifndef POLLRDHUP
#include <fcntl.h>
#include <sys/event.h>
#include <sys/time.h>
#endif

/* A read would wake on the next pipelined command. Watch only for
 * the end of the peer's writes, even when there are unread bytes. */
static int arm(struct pollfd *p, int fd) {
#ifdef POLLRDHUP
    *p = (struct pollfd){fd, POLLRDHUP, 0};
#else
    /* Like the original server on Darwin, set the low water mark on
     * the filter. Changing SO_RCVLOWAT would also affect later reads. */
    int k = kqueue();
    if (k < 0)
        return -1;
    struct kevent ev;
    EV_SET(&ev, fd, EVFILT_READ, EV_ADD, NOTE_LOWAT, 1 << 30, NULL);
    if (fcntl(k, F_SETFD, FD_CLOEXEC) < 0 || kevent(k, &ev, 1, NULL, 0, NULL) < 0) {
        close(k);
        return -1;
    }
    *p = (struct pollfd){k, POLLIN, 0};
#endif
    return 0;
}

/* The scheduler polls a copy. Check again without blocking in case it
 * selected us after a poll error or an allocation failure. */
static int ended(struct pollfd *p) {
    int n;
#ifdef POLLRDHUP
    do {
        n = poll(p, 1, 0);
    } while (n < 0 && errno == EINTR && !loopback_signals_cancelled());
    return n == 1 && (p->revents & (POLLRDHUP | POLLHUP));
#else
    struct kevent ev;
    struct timespec zero = {0};
    do {
        n = kevent(p->fd, NULL, 0, &ev, 1, &zero);
    } while (n < 0 && errno == EINTR && !loopback_signals_cancelled());
    return n == 1 && (ev.flags & EV_EOF);
#endif
}

void vn2_start_queue_hangup(struct vn2_wait_queue_hangup *r) {
    struct pollfd *p = malloc(sizeof *p);
    if (p && arm(p, queue_fd(*r->in_connection)) < 0) {
        free(p);
        p = NULL;
    }
    r->host_state = p;
}

void vn2_withdraw_queue_hangup(struct vn2_wait_queue_hangup *r) {
    struct pollfd *p = r->host_state;
    r->host_state = NULL;
    if (!p)
        return;
#ifndef POLLRDHUP
    close(p->fd);
#endif
    free(p);
}

int32_t vn2_complete_queue_hangup(struct vn2_wait_queue_hangup *r) {
    int closed = r->host_state && ended(r->host_state);
    vn2_withdraw_queue_hangup(r);
    if (loopback_signals_cancelled())
        return VN2_QUEUE_HANGUP_CANCELLED;
    return closed ? VN2_QUEUE_HANGUP_CLOSED : VN2_QUEUE_HANGUP_FAILED;
}
