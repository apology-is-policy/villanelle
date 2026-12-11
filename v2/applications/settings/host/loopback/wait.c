/* Each state belongs to one parked request. Only the ready choice accepts a peer. */
#include "loopback.h"
#include "signals.h"
#include <errno.h>
#include <limits.h>
#include <poll.h>
#include <stdbool.h>
#include <stdlib.h>

extern void *settings_accept_start(const void *, uint32_t);
extern bool settings_pending_ready(void *, int *, bool *, int *);
extern bool settings_pending_cancel(void *);
extern void settings_pending_poll_error(void *, int);
extern void settings_pending_withdraw(void *);
typedef struct { int32_t accepted, idle, failed, cancelled; } accept_tags;
extern int32_t settings_accept_complete(void *, const void *, uint32_t, void **, void *, accept_tags);
extern bool settings_http_close(void *, void *);
extern void settings_http_drop_connection(void *);

void vn2_start_http_accept(struct vn2_wait_http_accept *r) {
    r->host_state = settings_accept_start(*r->in_listener, r->in_idle_ms);
}

void vn2_withdraw_http_accept(struct vn2_wait_http_accept *r) {
    settings_pending_withdraw(r->host_state);
    r->host_state = NULL;
}

int32_t vn2_complete_http_accept(struct vn2_wait_http_accept *r) {
    const accept_tags tags = {VN2_HTTP_ACCEPT_ACCEPTED, VN2_HTTP_ACCEPT_IDLE,
        VN2_HTTP_ACCEPT_FAILED, VN2_HTTP_ACCEPT_CANCELLED};
    int32_t tag = settings_accept_complete(r->host_state, *r->in_listener, r->in_idle_ms,
        r->out_0_accepted_0, r->out_2_failed_0, tags);
    r->host_state = NULL;
    return tag;
}

uint64_t vn2_pick_waiting(void *const *states, uint64_t count) {
    if (!count || count >= SIZE_MAX / sizeof(struct pollfd) ||
        (uint64_t)(nfds_t)(count + 1) != count + 1) abort();
    struct pollfd *fds = calloc((size_t)count + 1, sizeof *fds);
    if (!fds) abort();
    for (;;) {
        int soonest = INT_MAX;
        nfds_t polling = (nfds_t)count;
        if (loopback_signals_cancelled()) {
            for (uint64_t i = 0; i < count; ++i) {
                if (settings_pending_cancel(states[i])) {
                    free(fds);
                    return i;
                }
            }
        } else if (loopback_signals_fd() >= 0) {
            fds[polling++] = (struct pollfd){.fd = loopback_signals_fd(), .events = POLLIN};
        }
        for (uint64_t i = 0; i < count; ++i) {
            int wait_ms;
            bool writable;
            if (settings_pending_ready(states[i], &fds[i].fd, &writable, &wait_ms)) {
                free(fds);
                return i;
            }
            fds[i].events = writable ? POLLOUT : POLLIN;
            if (wait_ms < soonest) soonest = wait_ms;
        }
        // Re-poll the operations after a readiness or timeout wakeup: another
        // outstanding accept can borrow the same listener.
        if (poll(fds, polling, soonest) < 0 && errno != EINTR) {
            settings_pending_poll_error(states[0], errno);
            free(fds);
            return 0;
        }
    }
}

int32_t vn2_ext_http_close(void *connection, vn2_string *failure) {
    return settings_http_close(connection, failure) ? VN2_HTTP_CLOSE_CLOSED : VN2_HTTP_CLOSE_FAILED;
}

void vn2_release_http_connection(void *connection) {
    settings_http_drop_connection(connection);
}
