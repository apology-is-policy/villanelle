#ifndef SETTINGS_PICK_WAITING_H
#define SETTINGS_PICK_WAITING_H
#include "signals.h"
#include <errno.h>
#include <limits.h>
#include <poll.h>
#include <stdbool.h>
#include <stdlib.h>

#include <stdint.h>

extern bool settings_pending_ready(void *, int *, bool *, int *);
extern bool settings_pending_cancel(void *);
extern void settings_pending_poll_error(void *, int);
extern void settings_pending_withdraw(void *);
static inline uint64_t settings_pick_waiting(void *const *states, uint64_t count) {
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

#endif
