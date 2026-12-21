#include "../../settings/host/loopback/signals.h"
#include "alarm.h"
#include "module.h"
#include "queue_clock.h"

#include <errno.h>
#include <poll.h>
#include <stdlib.h>

/* The deadline is strictly in the future. Round up a fraction of a
 * millisecond and revisit even distant deadlines at least once an
 * hour, the cap used by the original server. */
static int timeout_ms(int64_t remaining) {
    if (remaining >= INT64_C(3600000000000))
        return 3600000;
    return (int)((remaining + 999999) / 1000000);
}

/* Where the search for a ready descriptor begins: after the entry
 * that the last one selected, so that a peer that is always ready
 * cannot keep the others waiting. The array keeps the order of its
 * members between calls. One that comes or goes shifts those after
 * it, and an operation can then miss a turn, not every turn. */
static uint64_t turn;

/* The scheduler offers a nonempty array. A null state is already
 * finished with an error. Prefer it even if the poll array cannot
 * be allocated. Otherwise fall back to a nonblocking completion. */
uint64_t vn2_pick_waiting(void *const *states, uint64_t count) {
    int wake = loopback_signals_fd();
    uint64_t total = count + (wake >= 0);
    if (!count || total < count || total > SIZE_MAX / sizeof(struct pollfd) ||
        (nfds_t)total != total)
        return 0;
    struct pollfd local[2];
    struct pollfd *fds = count == 1 ? local : malloc(total * sizeof *fds);
    if (!fds) {
        for (uint64_t i = 0; i < count; i++)
            if (!states[i])
                return i;
        return 0;
    }
    uint64_t selected = 0, earliest = 0;
    nfds_t open = 0;
    struct queue_alarm *timer = NULL;
    for (uint64_t i = 0; i < count; i++) {
        const struct pollfd *interest = states[i];
        if (!interest) {
            selected = i;
            goto finished;
        }
        if (interest->fd < 0) {
            struct queue_alarm *next = states[i];
            if (!timer || next->deadline < timer->deadline) {
                earliest = i;
                timer = next;
            }
            continue;
        }
        fds[open++] = *interest;
    }
    /* poll refuses more entries than the process may have descriptors,
     * and a waiting client is a descriptor and a timer. Offer only the
     * descriptors: one pending operation each keeps them within the
     * limit. Put the pipe after them. A signal between the latch check
     * and poll leaves a byte in the pipe. On a stop, complete the first
     * wait as cancelled. */
    nfds_t pipe = open;
    if (wake >= 0)
        fds[open++] = (struct pollfd){wake, POLLIN, 0};
    while (!loopback_signals_cancelled()) {
        int timeout = -1;
        if (timer) {
            int64_t now = queue_wall_time();
            if (now < 0 || now >= timer->deadline) {
                selected = earliest;
                timer->observed = now;
                break;
            }
            timeout = timeout_ms(timer->deadline - now);
        }
        int ready = poll(fds, open, timeout);
        /* A timeout is a reason to check the clock. The wall time
         * can move backwards. Recompute after interruptions too. */
        if ((ready < 0 && errno == EINTR) || (!ready && timer))
            continue;
        if (ready > 0) {
            if (wake >= 0 && fds[pipe].revents)
                break;
            /* Include hangups and errors. The operation itself observes
             * remaining input or the socket error when it completes. */
            nfds_t at = 0;
            int found = 0;
            for (uint64_t i = 0; i < count; i++) {
                const struct pollfd *interest = states[i];
                if (interest->fd < 0 || !fds[at++].revents)
                    continue;
                if (!found || i >= turn) {
                    selected = i;
                    found = 1;
                }
                if (i >= turn)
                    break;
            }
            turn = selected + 1;
        }
        break;
    }
finished:
    if (fds != local)
        free(fds);
    return selected;
}
